mod package;
mod paragraphs;
mod sheets;
use crate::Interaction;
use anyhow::{Context, Result, ensure};
pub(crate) use package::Package;
use roxmltree::{Document, Node};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

#[derive(Default, Debug)]
pub struct Coverage {
    pub eligible_locations: usize,
    pub protected: Vec<String>,
    pub unsupported: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
struct Slot {
    part: usize,
    range: Range<usize>,
}
impl Slot {
    fn new(part: usize, node: Node<'_, '_>) -> Self {
        Self {
            part,
            range: node.range(),
        }
    }
}
#[derive(Debug)]
enum Targets {
    Runs(Vec<(String, Slot)>),
    Cells(Vec<sheets::Cell>),
}
#[derive(Debug)]
pub struct Unit {
    pub id: String,
    pub text: String,
    pub location: String,
    targets: Targets,
}
impl Unit {
    pub fn atomic(&self) -> bool {
        matches!(&self.targets,Targets::Runs(r) if r.len()>1)
    }
}
#[derive(Default)]
pub struct Plan {
    pub units: Vec<Unit>,
    pub coverage: Coverage,
    strings: Option<sheets::Shared>,
}
pub fn extract(package: &Package, format: &str, io: &dyn Interaction) -> Result<Plan> {
    let mut plan = Plan::default();
    match format {
        "docx" => paragraphs::word(package, &mut plan, io)?,
        "pptx" => paragraphs::slides(package, &mut plan, io)?,
        _ => sheets::workbook(package, &mut plan, io)?,
    }
    let mut ids = HashSet::new();
    ensure!(
        plan.units.iter().all(|u| ids.insert(&u.id)),
        "Duplicate document unit IDs"
    );
    Ok(plan)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "&#13;")
}
fn valid(text: &str) -> bool {
    text.chars().all(|c| matches!(c,'\t'|'\n'|'\r'|'\u{20}'..='\u{d7ff}'|'\u{e000}'..='\u{fffd}'|'\u{10000}'..='\u{10ffff}'))
}
fn unpack(text: &str, runs: &[(String, Slot)]) -> Result<Vec<String>> {
    if runs.len() == 1 {
        return Ok(vec![text.to_owned()]);
    }
    let wrapped = format!("<root>{text}</root>");
    let doc = Document::parse(&wrapped).map_err(|_| anyhow::anyhow!("invalid run markup"))?;
    let mut map = HashMap::new();
    for child in doc.root_element().children() {
        if child.is_text() && child.text().unwrap_or("").trim().is_empty() {
            continue;
        }
        ensure!(
            child.has_tag_name("run")
                && child.tag_name().namespace().is_none()
                && child.attributes().len() == 1
                && child.children().all(|n| n.is_text()),
            "unexpected run content"
        );
        let id = child.attribute("id").context("missing run ID")?;
        ensure!(
            map.insert(id, child.text().unwrap_or_default().to_owned())
                .is_none(),
            "duplicate run ID"
        );
    }
    ensure!(map.len() == runs.len(), "missing or extra run IDs");
    runs.iter()
        .map(|(id, _)| map.remove(id.as_str()).context("unknown run ID"))
        .collect()
}

pub(crate) enum Edit {
    Text(String),
    Raw(String),
}
type Edits = Vec<(Range<usize>, Edit)>;
pub(crate) type Changes = HashMap<usize, Edits>;
fn replace(changes: &mut Changes, slot: &Slot, text: String) {
    changes
        .entry(slot.part)
        .or_default()
        .push((slot.range.clone(), Edit::Text(text)));
}

impl Plan {
    pub fn insert(&mut self, idx: usize, text: &str, changes: &mut Changes) -> Result<()> {
        let unit = &self.units[idx];
        if unit.text == text {
            return Ok(());
        }
        ensure!(valid(text), "unsupported XML character");
        match &unit.targets {
            Targets::Runs(runs) => {
                // Validate every ID before recording the first change.
                let decoded = unpack(text, runs)?;
                for ((_, slot), value) in runs.iter().zip(decoded) {
                    replace(changes, slot, value)
                }
            }
            Targets::Cells(cells) => sheets::insert(cells, &mut self.strings, text, changes)?,
        }
        Ok(())
    }
    pub fn finish(&mut self, changes: &mut Changes) {
        if let Some(shared) = self.strings.take() {
            shared.finish(changes)
        }
    }
}

/// Apply byte ranges against the original part. Keep namespaces, run properties,
/// unknown elements and relationship attributes byte-for-byte outside text nodes.
fn apply(xml: &str, mut edits: Edits, io: &dyn Interaction) -> Result<String> {
    edits.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(xml.len());
    let mut pos = 0;
    for (range, edit) in edits {
        io.check()?;
        ensure!(pos <= range.start, "Overlapping Office edits");
        out.push_str(&xml[pos..range.start]);
        let old = &xml[range.clone()];
        match edit {
            Edit::Raw(s) => out.push_str(&s),
            Edit::Text(s) => {
                let open = old.find('>').context("Invalid text element")?;
                let close = old.rfind("</").context("Invalid closing tag")?;
                let head = &old[..open];
                if s.starts_with(char::is_whitespace) || s.ends_with(char::is_whitespace) {
                    if head.contains("xml:space") {
                        out.push_str(
                            &head
                                .replace("\"default\"", "\"preserve\"")
                                .replace("'default'", "'preserve'"),
                        );
                    } else {
                        out.push_str(head);
                        out.push_str(" xml:space=\"preserve\"");
                    }
                } else {
                    out.push_str(head);
                }
                out.push('>');
                out.push_str(&escape(&s));
                out.push_str(&old[close..]);
            }
        }
        pos = range.end;
    }
    out.push_str(&xml[pos..]);
    Ok(out)
}

fn children<'a, 'b>(node: Node<'a, 'b>, name: &'static str) -> impl Iterator<Item = Node<'a, 'b>> {
    node.children().filter(move |n| {
        n.has_tag_name(name) && n.tag_name().namespace() == node.tag_name().namespace()
    })
}
