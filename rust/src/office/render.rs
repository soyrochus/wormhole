//! Translate checked node identities to narrowly scoped byte patches.
use super::{
    Edits, children, escape,
    sheets::Additions,
    splice::{self, Patch},
    valid,
};
use crate::Interaction;
use anyhow::{Context, Result, ensure};
use roxmltree::{Document, NS_XML_URI, Node};

// Attribute values may themselves contain '>'. Preserve every opening-tag
// byte except xml:space, and only touch that attribute for edge whitespace.
fn text_patch(node: Node<'_, '_>, text: &str) -> Result<Patch> {
    ensure!(valid(text), "Invalid XML payload");
    let range = node.range();
    let xml = node.document().input_text();
    let old = xml
        .get(range.clone())
        .context("Invalid original interval")?;
    let mut quote = None;
    let open = old
        .bytes()
        .position(|b| {
            if quote == Some(b) {
                quote = None;
            } else if quote.is_none() {
                if b == b'>' {
                    return true;
                }
                if b == b'\'' || b == b'"' {
                    quote = Some(b);
                }
            }
            false
        })
        .context("Invalid opening tag")?;
    let close = old.rfind("</").context("Missing closing tag")?;
    ensure!(open < close, "Invalid XML text interval");
    let mut start = range.start + open + 1;
    let end = range.start + close;
    let mut value = String::new();
    if text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) {
        if let Some(attr) = node.attribute_node((NS_XML_URI, "space")) {
            let r = attr.range_value();
            ensure!(
                range.start < r.start && r.end < start && xml.get(r.clone()) == Some(attr.value()),
                "Invalid xml:space interval"
            );
            if attr.value() != "preserve" {
                value.push_str("preserve");
                value.push_str(
                    xml.get(r.end..start)
                        .context("Invalid attribute boundary")?,
                );
                start = r.start;
            }
        } else {
            start -= 1;
            value.push_str(" xml:space=\"preserve\">");
        }
    }
    value.push_str(&escape(text));
    ensure!(start < end, "Empty text target");
    Ok(Patch {
        start,
        end,
        bytes: value.into_bytes(),
    })
}

fn append(root: Node<'_, '_>, additions: &Additions, patches: &mut Vec<Patch>) -> Result<()> {
    ensure!(
        root.has_tag_name("sst")
            && !additions.values.is_empty()
            && children(root, "si").count() == additions.base
            && additions.base.checked_add(additions.values.len()) == Some(additions.total),
        "Invalid shared table update"
    );
    let end = children(root, "si")
        .last()
        .context("Missing shared entries")?
        .range()
        .end;
    let prefix = root
        .tag_name()
        .namespace()
        .and_then(|ns| root.lookup_prefix(ns))
        .map(|p| format!("{p}:"))
        .unwrap_or_default();
    let mut data = String::new();
    for value in &additions.values {
        ensure!(
            valid(value) && value.encode_utf16().count() <= 32767,
            "Invalid shared text"
        );
        data.push_str(&format!(
            "<{prefix}si><{prefix}t xml:space=\"preserve\">{}</{prefix}t></{prefix}si>",
            escape(value)
        ));
    }
    patches.push(Patch {
        start: end,
        end,
        bytes: data.into_bytes(),
    });
    if let Some(count) = root.attribute_node("uniqueCount") {
        let range = count.range_value();
        ensure!(
            root.document().input_text().get(range.clone()) == Some(count.value())
                && count.value().parse::<usize>()? == additions.base,
            "Inconsistent shared string count"
        );
        patches.push(Patch {
            start: range.start,
            end: range.end,
            bytes: additions.total.to_string().into_bytes(),
        });
    }
    Ok(())
}

pub(super) fn apply(part: usize, xml: &str, edits: Edits, io: &dyn Interaction) -> Result<String> {
    let original = Document::parse(xml)?;
    let mut patches = Vec::with_capacity(edits.text.len());
    for (slot, value) in &edits.text {
        io.check()?;
        let node = slot.resolve(part, &original)?;
        patches.push(text_patch(node, value)?);
    }
    if let Some(additions) = &edits.additions {
        ensure!(edits.text.is_empty(), "Mixed shared table edits");
        append(original.root_element(), additions, &mut patches)?;
    }
    patches.sort_unstable_by_key(|p| p.start);
    ensure!(
        patches.iter().all(|p| xml.get(p.start..p.end).is_some()),
        "Invalid UTF-8 edit boundary"
    );
    let mut length = xml.len();
    for patch in &patches {
        length = length
            .checked_sub(patch.end - patch.start)
            .and_then(|n| n.checked_add(patch.bytes.len()))
            .context("Output size overflow")?;
    }
    ensure!(length <= isize::MAX as usize, "XML too large");
    let result = String::from_utf8(
        splice::write(xml.as_bytes(), &patches).context("Conflicting XML edits")?,
    )?;
    ensure!(result.len() == length, "Incorrect output size");
    if let Some(additions) = &edits.additions {
        let doc = Document::parse(&result)?;
        let root = doc.root_element();
        let mut entries = children(root, "si").skip(additions.base);
        for value in &additions.values {
            let si = entries.next().context("Missing appended entry")?;
            let text = children(si, "t").next().context("Missing appended text")?;
            ensure!(
                text.text().unwrap_or("") == value,
                "Incorrect appended value"
            );
        }
        ensure!(
            entries.next().is_none()
                && root.attribute("count") == original.root_element().attribute("count")
                && root
                    .attribute("uniqueCount")
                    .is_none_or(|v| v.parse::<usize>() == Ok(additions.total)),
            "Incorrect shared string metadata"
        );
    }
    Ok(result)
}
