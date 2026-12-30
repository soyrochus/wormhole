mod isolation;
mod ownership;
mod package;
mod paragraphs;
mod render;
mod sheets;
mod slot;
mod splice;
use slot::{Role, Slot};

use crate::{Interaction, association::associate};
use anyhow::{Context, Result, ensure};
pub(crate) use package::Package;
use roxmltree::{Document, Node};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Default, Debug)]
pub struct Coverage {
    pub eligible_locations: usize,
    pub protected: Vec<String>,
    pub unsupported: Vec<String>,
    pub warnings: Vec<String>,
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
    units: Vec<Unit>,
    snapshot: Arc<()>,
    accepted: Vec<Option<Replacement>>,
    pub coverage: Coverage,
    strings: Option<sheets::Shared>,
}
pub fn extract(package: &Package, format: &str, io: &dyn Interaction) -> Result<Plan> {
    let mut plan = Plan {
        snapshot: package.snapshot.clone(),
        ..Plan::default()
    };
    match format {
        "docx" => paragraphs::word(package, &mut plan, io)?,
        "pptx" => paragraphs::slides(package, &mut plan, io)?,
        _ => sheets::workbook(package, &mut plan, io)?,
    }
    plan.validate(package, io)?;
    plan.accepted.resize_with(plan.units.len(), || None);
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
    let mut replies = Vec::new();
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
        replies.push((id.to_owned(), child.text().unwrap_or_default().to_owned()));
    }
    associate(runs.iter().map(|(id, _)| id.as_str()), replies)?
        .into_iter()
        .map(|value| value.context("missing run ID"))
        .collect()
}

enum Replacement {
    Identity,
    Runs(Vec<String>),
    Cells(String),
}

// Only the consuming Plan::finish constructs a publication plan. There is no
// operation accepting a provider-supplied interval or a fragment of raw XML.
pub(crate) struct Changes {
    snapshot: Arc<()>,
    parts: HashMap<usize, Edits>,
}
#[derive(Default)]
struct Edits {
    text: Vec<(Slot, String)>,
    additions: Option<sheets::Additions>,
}

impl Changes {
    fn replace(&mut self, slot: Slot, value: String) {
        self.parts
            .entry(slot.part())
            .or_default()
            .text
            .push((slot, value));
    }
}

impl Plan {
    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    fn validate(&self, pkg: &Package, io: &dyn Interaction) -> Result<()> {
        ensure!(
            Arc::ptr_eq(&self.snapshot, &pkg.snapshot),
            "Stale document plan"
        );
        let mut ids = HashSet::new();
        let mut by_part: HashMap<usize, Vec<(usize, usize, usize)>> = HashMap::new();
        let mut claim = |slot: &Slot, role, owner| -> Result<()> {
            let xml = pkg.original(slot.part())?;
            let range = slot.checked_range(xml, role)?;
            by_part
                .entry(slot.part())
                .or_default()
                .push((range.start, range.end, owner));
            Ok(())
        };
        let mut locations = 0usize;
        for (owner, unit) in self.units.iter().enumerate() {
            io.check()?;
            ensure!(
                !unit.id.is_empty()
                    && !unit.id.contains('#')
                    && ids.insert(&unit.id)
                    && !unit.text.is_empty(),
                "Invalid or duplicate document unit"
            );
            match &unit.targets {
                Targets::Runs(runs) => {
                    let mut keys = HashSet::new();
                    ensure!(!runs.is_empty(), "Missing run targets");
                    for (id, slot) in runs {
                        ensure!(
                            !id.is_empty() && keys.insert(id),
                            "Invalid or duplicate run ID"
                        );
                        claim(slot, Role::Run, owner)?;
                    }
                    locations += 1;
                }
                Targets::Cells(cells) => {
                    ensure!(!cells.is_empty(), "Missing cell targets");
                    for cell in cells {
                        let (slot, role) = cell.target(self.strings.as_ref(), &unit.text)?;
                        claim(slot, role, owner)?;
                    }
                    locations += cells.len();
                }
            }
        }
        ensure!(
            locations == self.coverage.eligible_locations,
            "Inconsistent coverage"
        );
        for (part, mut intervals) in by_part {
            io.check()?;
            let xml = pkg.original(part)?;
            intervals.sort_unstable();
            ensure!(
                ownership::disjoint(&intervals, xml.len(), self.units.len()),
                "Conflicting document targets"
            );
        }
        if let Some(table) = &self.strings {
            table.validate()?;
        }
        Ok(())
    }

    pub fn insert(&mut self, idx: usize, text: &str) -> Result<()> {
        let unit = self.units.get(idx).context("Unknown unit")?;
        ensure!(self.accepted[idx].is_none(), "Repeated unit");
        ensure!(valid(text), "Unsupported XML character");
        if matches!(unit.targets, Targets::Cells(_)) {
            ensure!(
                text.encode_utf16().count() <= 32767,
                "Excel cell exceeds its text limit"
            );
        }
        let replacement = if unit.text == text {
            Replacement::Identity
        } else {
            match &unit.targets {
                Targets::Runs(runs) => Replacement::Runs(unpack(text, runs)?),
                Targets::Cells(_) => Replacement::Cells(text.into()),
            }
        };
        // One assignment, after all fallible decoding and validation.
        self.accepted[idx] = Some(replacement);
        Ok(())
    }

    pub fn finish(mut self, io: &dyn Interaction) -> Result<(Changes, Vec<bool>, Coverage)> {
        let mut changes = Changes {
            snapshot: self.snapshot,
            parts: HashMap::new(),
        };
        ensure!(
            self.accepted.len() == self.units.len(),
            "Incomplete decision record"
        );
        let mut states = Vec::with_capacity(self.units.len());
        for (unit, replacement) in self.units.into_iter().zip(self.accepted) {
            io.check()?;
            states.push(replacement.is_some());
            match (unit.targets, replacement) {
                (_, None | Some(Replacement::Identity)) => {}
                (Targets::Runs(runs), Some(Replacement::Runs(values))) => {
                    ensure!(runs.len() == values.len(), "Run count mismatch");
                    for ((_, slot), value) in runs.into_iter().zip(values) {
                        changes.replace(slot, value);
                    }
                }
                (Targets::Cells(cells), Some(Replacement::Cells(value))) => {
                    sheets::insert(cells, &mut self.strings, &value, &mut changes)?;
                }
                _ => anyhow::bail!("Replacement type mismatch"),
            }
        }
        if let Some(shared) = self.strings {
            shared.finish(&mut changes)?;
        }
        Ok((changes, states, self.coverage))
    }
}

fn children<'a, 'b>(node: Node<'a, 'b>, name: &'static str) -> impl Iterator<Item = Node<'a, 'b>> {
    node.children().filter(move |n| {
        n.has_tag_name(name) && n.tag_name().namespace() == node.tag_name().namespace()
    })
}

#[cfg(test)]
mod tests;
