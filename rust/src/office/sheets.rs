use super::{
    Changes, Plan, Role, Slot, Targets, Unit, children,
    isolation::{self, Reference},
    package::{Package, rid},
};
use crate::Interaction;
use anyhow::{Context, Result, ensure};
use regex::Regex;
use roxmltree::Node;
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

#[derive(Debug)]
pub(super) enum Cell {
    Inline(Slot),
    Stored(Slot),
    Shared(usize, Slot),
}

struct Label {
    text: String,
    simple: bool,
}

fn label(n: Node<'_, '_>) -> Label {
    let nodes = children(n, "t").collect::<Vec<_>>();
    if nodes.len() == 1 && children(n, "r").next().is_none() {
        return Label {
            text: nodes[0].text().unwrap_or("").into(),
            simple: nodes[0].children().all(|n| n.is_text()),
        };
    }
    let text = children(n, "r")
        .flat_map(|run| children(run, "t"))
        .filter_map(|t| t.text())
        .collect();
    Label {
        text,
        simple: false,
    }
}

pub(super) struct Additions {
    pub base: usize,
    pub total: usize,
    pub values: Vec<String>,
}

pub(super) struct Shared {
    part: usize,
    labels: Vec<Label>,
    refs: Vec<Reference>,
    destinations: Vec<(usize, Slot)>,
    added: HashMap<String, usize>,
    values: Vec<String>,
}

impl Cell {
    pub(super) fn target<'a>(
        &'a self,
        table: Option<&Shared>,
        text: &str,
    ) -> Result<(&'a Slot, Role)> {
        Ok(match self {
            Self::Inline(slot) => (slot, Role::Inline),
            Self::Stored(slot) => (slot, Role::Stored),
            Self::Shared(key, slot) => {
                let table = table.context("Missing shared string table")?;
                let r = table.refs.get(*key).context("Unknown shared reference")?;
                let label = table
                    .labels
                    .get(r.original)
                    .context("Unknown shared label")?;
                ensure!(
                    !r.protected && label.simple && label.text == text,
                    "Ineligible shared reference"
                );
                (slot, Role::Shared)
            }
        })
    }
}

impl Shared {
    fn read(pkg: &Package, path: &str) -> Result<Self> {
        let (part, xml) = pkg.part(path)?;
        let root = xml.root_element();
        ensure!(root.has_tag_name("sst"), "Invalid shared string table");
        let labels: Vec<_> = children(root, "si").map(label).collect();
        if let Some(count) = root.attribute_node("uniqueCount") {
            ensure!(
                xml.input_text().get(count.range_value()) == Some(count.value())
                    && count.value().parse::<usize>()? == labels.len(),
                "Inconsistent shared string count"
            );
        }
        Ok(Self {
            part,
            labels,
            refs: Vec::new(),
            destinations: Vec::new(),
            added: HashMap::new(),
            values: Vec::new(),
        })
    }

    pub(super) fn validate(&self) -> Result<()> {
        isolation::project(self.labels.len(), 0, &self.refs)
            .context("Invalid original references")?;
        Ok(())
    }

    fn redirect(&mut self, key: usize, slot: Slot, value: &str) -> Result<()> {
        let r = self.refs.get_mut(key).context("Unknown shared reference")?;
        ensure!(
            !r.protected && r.replacement.is_none(),
            "Conflicting shared reference"
        );
        let offset = *self.added.entry(value.to_owned()).or_insert_with(|| {
            let index = self.values.len();
            self.values.push(value.to_owned());
            index
        });
        r.replacement = Some(offset);
        self.destinations.push((key, slot));
        Ok(())
    }

    pub(super) fn finish(self, changes: &mut Changes) -> Result<()> {
        if self.values.is_empty() {
            return Ok(());
        }
        let base = self.labels.len();
        let (total, indices) = isolation::project(base, self.values.len(), &self.refs)
            .context("Invalid shared string updates")?;
        for (key, slot) in self.destinations {
            changes.replace(slot, indices[key].to_string());
        }
        let part = changes.parts.entry(self.part).or_default();
        ensure!(
            part.text.is_empty() && part.additions.is_none(),
            "Conflicting table updates"
        );
        part.additions = Some(Additions {
            base,
            total,
            values: self.values,
        });
        Ok(())
    }
}

pub(super) fn insert(
    cells: Vec<Cell>,
    table: &mut Option<Shared>,
    text: &str,
    changes: &mut Changes,
) -> Result<()> {
    for cell in cells {
        match cell {
            Cell::Inline(slot) | Cell::Stored(slot) => changes.replace(slot, text.into()),
            Cell::Shared(key, slot) => table
                .as_mut()
                .context("Missing shared strings")?
                .redirect(key, slot, text)?,
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
struct Address(u32, u32);
impl Address {
    fn parse(name: &str) -> Option<Self> {
        let s = name.replace('$', "");
        let k = s.find(|c: char| c.is_ascii_digit())?;
        if !(1..=3).contains(&k) || !s[..k].bytes().all(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        let col = s[..k].bytes().fold(0u32, |a, b| {
            26 * a + u32::from(b.to_ascii_uppercase() - b'A' + 1)
        });
        let row = s[k..].parse().ok()?;
        (col <= 16384 && (1..=1_048_576).contains(&row)).then_some(Self(row, col))
    }
    fn name(self) -> String {
        let mut col = self.1;
        let mut s = String::new();
        while col > 0 {
            col -= 1;
            s.insert(0, (b'A' + (col % 26) as u8) as char);
            col /= 26
        }
        format!("{s}{}", self.0)
    }
}
#[derive(Default)]
struct Guard {
    comparisons: HashSet<(String, Address)>,
    lists: HashMap<String, Vec<(Address, Address)>>,
}
impl Guard {
    fn reason(&self, sheet: &str, a: Address) -> Option<&'static str> {
        if self.comparisons.contains(&(sheet.to_string(), a)) {
            return Some("formula compares this cell to literal text");
        }
        if self.lists.get(sheet).is_some_and(|ranges| {
            ranges.iter().any(|(start, end)| {
                (start.0..=end.0).contains(&a.0) && (start.1..=end.1).contains(&a.1)
            })
        }) {
            return Some("literal data validation list");
        }
        None
    }
}

const REFERENCE: &str =
    r"(?:(?:'((?:[^']|'')+)'|([\pL_][\pL\pN_.]*))!)?(\$?[A-Za-z]{1,3}\$?[0-9]+)";
static DIRECT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r#"(?:^|[^\w.!$]){REFERENCE}\s*(?:<>|=)\s*""#)).unwrap());
static REVERSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r#""\s*(?:<>|=)\s*{REFERENCE}\b"#)).unwrap());
static COMPLEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)LOOKUP\s*\(|INDIRECT\s*\(|MATCH\s*\(|OFFSET\s*\(|COUNTIFS?\s*\(|SUMIFS?\s*\(|\[|https?://").unwrap()
});

fn inspect_rules(root: Node<'_, '_>, idx: usize, sheet: &str, guard: &mut Guard, plan: &mut Plan) {
    let mut uncertain = false;
    for f in root.descendants().filter(|n| n.has_tag_name("f")) {
        let formula = f.text().unwrap_or("");
        if COMPLEX.is_match(formula) {
            uncertain = true;
        }
        for pattern in [&*DIRECT, &*REVERSE] {
            for m in pattern.captures_iter(formula) {
                let Some(addr) = Address::parse(&m[3]) else {
                    continue;
                };
                let key = m
                    .get(1)
                    .or_else(|| m.get(2))
                    .map(|s| s.as_str().replace("''", "'").to_lowercase())
                    .unwrap_or_else(|| sheet.into());
                guard.comparisons.insert((key, addr));
            }
        }
    }
    for rule in root
        .descendants()
        .filter(|n| n.has_tag_name("dataValidation"))
    {
        let literal = rule.attribute("type") == Some("list")
            && children(rule, "formula1")
                .next()
                .and_then(|f| f.text())
                .is_some_and(|s| s.trim().starts_with('"') && s.trim().ends_with('"'));
        if !literal {
            uncertain = true;
            continue;
        }
        let Some(refs) = rule.attribute("sqref") else {
            uncertain = true;
            continue;
        };
        for token in refs.split_whitespace() {
            let (a, b) = token.split_once(':').unwrap_or((token, token));
            match (Address::parse(a), Address::parse(b)) {
                (Some(a), Some(b)) => guard
                    .lists
                    .entry(sheet.to_owned())
                    .or_default()
                    .push((a, b)),
                _ => uncertain = true,
            }
        }
    }
    if uncertain {
        plan.coverage.warnings.push(format!("sheet{idx}: complex formula, external reference or validation dependency. Check recalculated values."));
    }
}

fn accept(
    plan: &mut Plan,
    groups: &mut HashMap<String, usize>,
    id: String,
    text: String,
    cell: Cell,
) {
    plan.coverage.eligible_locations += 1;
    if let Some(idx) = groups.get(&text) {
        if let Targets::Cells(cells) = &mut plan.units[*idx].targets {
            cells.push(cell);
        }
    } else {
        groups.insert(text.clone(), plan.units.len());
        plan.units.push(Unit {
            id: id.clone(),
            location: id,
            text,
            targets: Targets::Cells(vec![cell]),
        })
    }
}

pub(super) fn workbook(pkg: &Package, plan: &mut Plan, io: &dyn Interaction) -> Result<()> {
    let (_, book) = pkg.part(&pkg.main)?;
    let root = book.root_element();
    ensure!(root.has_tag_name("workbook"), "Invalid workbook main part");
    let links = pkg.links(&pkg.main)?;
    let mut shared = None;
    for (kind, path) in links.values() {
        if kind == "sharedStrings" {
            ensure!(shared.is_none(), "Duplicate shared string table");
            shared = Some(Shared::read(pkg, path)?);
        }
    }
    for (prefix, kind) in [
        ("xl/charts/", "charts"),
        ("xl/drawings/", "drawings"),
        ("xl/media/", "images"),
        ("xl/pivotTables/", "pivot tables"),
        ("xl/externalLinks/", "external links"),
    ] {
        if pkg.names.keys().any(|s| s.starts_with(prefix)) {
            plan.coverage.unsupported.push(format!(
                "Workbook {kind} retained without translation. Check linked data."
            ));
        }
    }
    let mut guard = Guard::default();
    let mut sheets = vec![];
    let mut seen = HashSet::new();
    for sheet in children(root, "sheets").flat_map(|s| children(s, "sheet")) {
        io.check()?;
        let (kind, path) = links
            .get(rid(sheet)?)
            .context("Worksheet relationship missing")?;
        if kind != "worksheet" {
            plan.coverage.unsupported.push(format!("{kind} retained"));
            continue;
        }
        ensure!(seen.insert(path), "Ambiguous worksheet relationship");
        let name = sheet
            .attribute("name")
            .context("Missing worksheet name")?
            .to_lowercase();
        ensure!(
            !sheets.iter().any(|(s, _, _)| s == &name),
            "Duplicate worksheet name"
        );
        let (part, doc) = pkg.part(path)?;
        let root = doc.root_element();
        ensure!(root.has_tag_name("worksheet"), "Invalid worksheet");
        inspect_rules(root, sheets.len(), &name, &mut guard, plan);
        sheets.push((name, part, doc));
    }
    // Sort only stored cells, never the rectangle implied by a worksheet dimension.
    let mut groups = HashMap::new();
    for (idx, (sheet, part, doc)) in sheets.into_iter().enumerate() {
        let mut stored = vec![];
        let mut row_number = 0;
        for row in children(doc.root_element(), "sheetData").flat_map(|d| children(d, "row")) {
            io.check()?;
            row_number = row
                .attribute("r")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(row_number + 1);
            ensure!(
                (1..=1_048_576).contains(&row_number),
                "Invalid worksheet row"
            );
            let mut col = 0;
            for cell in children(row, "c") {
                let address = match cell.attribute("r") {
                    Some(s) => Address::parse(s).context("Invalid Excel cell address")?,
                    None => Address(row_number, col + 1),
                };
                ensure!(
                    address.0 == row_number && address.1 <= 16384,
                    "Inconsistent worksheet coordinates"
                );
                col = address.1;
                stored.push((address, cell));
            }
        }
        stored.sort_unstable_by_key(|(a, _)| *a);
        ensure!(
            stored.windows(2).all(|p| p[0].0 != p[1].0),
            "Duplicate worksheet address"
        );
        for (addr, cell) in stored {
            io.check()?;
            let ty = cell.attribute("t").unwrap_or("");
            let formula = children(cell, "f").next().is_some();
            if formula && ty != "s" {
                continue;
            }
            if matches!(ty, "inlineStr" | "str" | "s") {
                ensure!(
                    children(cell, "v")
                        .chain(children(cell, "is"))
                        .nth(1)
                        .is_none(),
                    "Ambiguous cell value"
                );
            }
            let (text, target, index) = match ty {
                "inlineStr" => {
                    let Some(v) = children(cell, "is").next() else {
                        continue;
                    };
                    let value = label(v);
                    let target = if value.simple {
                        Some(Cell::Inline(Slot::new(
                            part,
                            children(v, "t").next().context("Missing inline text")?,
                        )))
                    } else {
                        None
                    };
                    (value.text, target, None)
                }
                "s" => {
                    let v = children(cell, "v")
                        .next()
                        .context("Missing shared string index")?;
                    ensure!(
                        v.children().all(|n| n.is_text()),
                        "Invalid shared reference"
                    );
                    let original = v
                        .text()
                        .unwrap_or("")
                        .trim()
                        .parse::<usize>()
                        .context("Invalid shared string index")?;
                    let table = shared.as_mut().context("Missing shared string table")?;
                    let label = table
                        .labels
                        .get(original)
                        .context("Shared string index out of bounds")?;
                    let key = table.refs.len();
                    // Include skipped and formula cells. Only explicitly eligible
                    // occurrences are released after the workbook-wide guard.
                    table.refs.push(Reference {
                        original,
                        protected: true,
                        replacement: None,
                    });
                    if formula {
                        continue;
                    }
                    (
                        label.text.clone(),
                        label.simple.then(|| Cell::Shared(key, Slot::new(part, v))),
                        Some(key),
                    )
                }
                "str" => {
                    let Some(v) = children(cell, "v").next() else {
                        continue;
                    };
                    (
                        v.text().unwrap_or("").into(),
                        Some(Cell::Stored(Slot::new(part, v))),
                        None,
                    )
                }
                _ => continue,
            };
            if !text.chars().any(char::is_alphabetic) {
                continue;
            }
            let id = format!("sheet{idx}.{}", addr.name());
            let reason = if target.is_none() {
                Some("rich text retained")
            } else {
                guard.reason(&sheet, addr)
            };
            if let Some(reason) = reason {
                plan.coverage.protected.push(format!("{id}: {reason}"));
            } else if let Some(target) = target {
                if let (Some(i), Some(s)) = (index, &mut shared) {
                    s.refs[i].protected = false;
                }
                accept(plan, &mut groups, id, text, target);
            }
        }
    }
    plan.strings = shared;
    Ok(())
}
