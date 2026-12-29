use super::{
    Changes, Edit, Plan, Slot, Targets, Unit, children, escape,
    package::{Package, rid},
    replace,
};
use crate::Interaction;
use anyhow::{Context, Result, ensure};
use regex::Regex;
use roxmltree::Node;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::LazyLock,
};

#[derive(Debug)]
pub(super) enum Cell {
    Inline(Slot),
    Shared(usize, Slot),
}

struct Label {
    text: String,
    simple: Option<Slot>,
}

fn label(part: usize, n: Node<'_, '_>) -> Label {
    let nodes = children(n, "t").collect::<Vec<_>>();
    if nodes.len() == 1 && children(n, "r").next().is_none() {
        return Label {
            text: nodes[0].text().unwrap_or("").into(),
            simple: Some(Slot::new(part, nodes[0])),
        };
    }
    let text = children(n, "r")
        .flat_map(|run| children(run, "t"))
        .filter_map(|t| t.text())
        .collect();
    Label { text, simple: None }
}

pub(super) struct Shared {
    part: usize,
    labels: Vec<Label>,
    // Entries referenced by excluded cells must never be edited in place.
    protected: HashSet<usize>,
    edited: HashSet<usize>,
    added: HashMap<String, usize>,
    additions: String,
    prefix: String,
    end: usize,
    unique_count: Option<Range<usize>>,
}
impl Shared {
    fn read(pkg: &Package, path: &str) -> Result<Self> {
        let (part, xml) = pkg.part(path)?;
        let root = xml.root_element();
        ensure!(root.has_tag_name("sst"), "Invalid shared string table");
        let labels = children(root, "si")
            .map(|n| label(part, n))
            .collect::<Vec<_>>();
        let mut end = root.range().start;
        if let Some(last) = children(root, "si").last() {
            end = last.range().end
        }
        let prefix = root
            .tag_name()
            .namespace()
            .and_then(|ns| root.lookup_prefix(ns))
            .map(|p| format!("{p}:"))
            .unwrap_or_default();
        let unique_count = root.attribute_node("uniqueCount").map(|a| a.range_value());
        Ok(Self {
            part,
            labels,
            protected: HashSet::new(),
            edited: HashSet::new(),
            added: HashMap::new(),
            additions: String::new(),
            prefix,
            end,
            unique_count,
        })
    }
    fn add(&mut self, text: &str) -> usize {
        if let Some(i) = self.added.get(text) {
            return *i;
        }
        let index = self.labels.len() + self.added.len();
        self.added.insert(text.to_string(), index);
        let p = &self.prefix;
        self.additions.push_str(&format!(
            "<{p}si><{p}t xml:space=\"preserve\">{}</{p}t></{p}si>",
            escape(text)
        ));
        index
    }
    pub(super) fn finish(self, changes: &mut Changes) {
        if self.added.is_empty() {
            return;
        }
        let part = changes.entry(self.part).or_default();
        part.push((self.end..self.end, Edit::Raw(self.additions)));
        if let Some(count) = self.unique_count {
            part.push((
                count,
                Edit::Raw((self.labels.len() + self.added.len()).to_string()),
            ));
        }
    }
}

pub(super) fn insert(
    cells: &[Cell],
    table: &mut Option<Shared>,
    text: &str,
    changes: &mut Changes,
) -> Result<()> {
    ensure!(
        text.encode_utf16().count() <= 32767,
        "Excel cell exceeds its text limit"
    );
    for cell in cells {
        match cell {
            Cell::Inline(slot) => replace(changes, slot, text.into()),
            Cell::Shared(index, slot) => {
                // Targets were validated when collecting the cells.
                let strings = table.as_mut().expect("checked shared string table");
                if strings.protected.contains(index) {
                    let new = strings.add(text);
                    replace(changes, slot, new.to_string());
                } else if strings.edited.insert(*index) {
                    let target = strings.labels[*index]
                        .simple
                        .as_ref()
                        .expect("simple shared text");
                    replace(changes, target, text.into());
                }
            }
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
        if !seen.insert(path) {
            continue;
        }
        let name = sheet
            .attribute("name")
            .context("Missing worksheet name")?
            .to_lowercase();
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
            if children(cell, "f").next().is_some() {
                continue;
            }
            let (text, target, index) = match ty {
                "inlineStr" => {
                    let Some(v) = children(cell, "is").next() else {
                        continue;
                    };
                    let value = label(part, v);
                    (value.text, value.simple.map(Cell::Inline), None)
                }
                "s" => {
                    let Some(v) = children(cell, "v").next() else {
                        continue;
                    };
                    let i = v
                        .text()
                        .unwrap_or("")
                        .trim()
                        .parse::<usize>()
                        .context("Invalid shared string index")?;
                    let label = shared
                        .as_ref()
                        .and_then(|s| s.labels.get(i))
                        .context("Shared string index out of bounds")?;
                    (
                        label.text.clone(),
                        label
                            .simple
                            .as_ref()
                            .map(|_| Cell::Shared(i, Slot::new(part, v))),
                        Some(i),
                    )
                }
                "str" => {
                    let Some(v) = children(cell, "v").next() else {
                        continue;
                    };
                    (
                        v.text().unwrap_or("").into(),
                        Some(Cell::Inline(Slot::new(part, v))),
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
                if let (Some(i), Some(s)) = (index, &mut shared) {
                    s.protected.insert(i);
                }
                plan.coverage.protected.push(format!("{id}: {reason}"));
            } else if let Some(target) = target {
                accept(plan, &mut groups, id, text, target);
            }
        }
    }
    plan.strings = shared;
    Ok(())
}
