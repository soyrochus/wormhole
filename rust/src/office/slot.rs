//! Only this module can construct a physical target. Capture the XML role
//! while the parser still owns the original node, before provider requests.
use anyhow::{Context, Result, ensure};
use roxmltree::{Document, Node, NodeId};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Run,
    Inline,
    Stored,
    Shared,
}

fn role(node: Node<'_, '_>) -> Option<Role> {
    let parent = node.parent_element()?;
    if !node.is_element()
        || node.tag_name().namespace() != parent.tag_name().namespace()
        || !node.children().all(|n| n.is_text())
    {
        return None;
    }
    match (parent.tag_name().name(), node.tag_name().name()) {
        ("r", "t") => Some(Role::Run),
        ("is", "t") => Some(Role::Inline),
        ("c", "v") => match parent.attribute("t")? {
            "s" => Some(Role::Shared),
            "str" => Some(Role::Stored),
            _ => None,
        },
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub(super) struct Slot {
    part: usize,
    range: Range<usize>,
    node: NodeId,
    origin: usize,
    role: Option<Role>,
}

impl Slot {
    pub(super) fn new(part: usize, node: Node<'_, '_>) -> Self {
        Self {
            part,
            range: node.range(),
            node: node.id(),
            role: role(node),
            // Identity only. No dereference. The package owns this immutable
            // allocation through validation and until this part is rendered.
            origin: node.document().input_text().as_ptr() as usize,
        }
    }

    pub(super) fn part(&self) -> usize {
        self.part
    }

    pub(super) fn checked_range(&self, xml: &str, expected: Role) -> Result<Range<usize>> {
        ensure!(
            self.role == Some(expected)
                && self.origin == xml.as_ptr() as usize
                && xml.get(self.range.clone()).is_some(),
            "Stale or ambiguous XML target"
        );
        Ok(self.range.clone())
    }

    pub(super) fn resolve<'a, 'b>(
        &self,
        part: usize,
        doc: &'a Document<'b>,
    ) -> Result<Node<'a, 'b>> {
        let node = doc.get_node(self.node).context("Missing target node")?;
        let expected = role(node).context("Invalid XML target")?;
        ensure!(
            self.part == part && self.checked_range(doc.input_text(), expected)? == node.range(),
            "Invalid XML node interval"
        );
        Ok(node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Interaction,
        office::{Edits, render},
    };
    struct Quiet;
    impl Interaction for Quiet {}
    #[test]
    fn fv05_stale_wrong_part_and_invalid_utf8_offsets() {
        let xml = "<r><t>🐈</t></r>";
        let doc = Document::parse(xml).unwrap();
        let mut slot = Slot::new(0, doc.root_element().first_element_child().unwrap());
        assert!(slot.resolve(1, &doc).is_err());
        let other = xml.to_owned();
        assert!(slot.resolve(0, &Document::parse(&other).unwrap()).is_err());
        assert!(slot.checked_range(xml, Role::Inline).is_err());
        slot.range.start = xml.find('🐈').unwrap() + 1;
        let edits = Edits {
            text: vec![(slot, "ok".into())],
            additions: None,
        };
        assert!(render::apply(0, xml, edits, &Quiet).is_err());
    }
}
