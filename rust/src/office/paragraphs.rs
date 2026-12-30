use super::{
    Plan, Slot, Targets, Unit, children, escape,
    package::{Package, link, rid},
};
use crate::Interaction;
use anyhow::{Context, Result, ensure};
use roxmltree::Node;
use std::collections::HashSet;

fn paragraph(
    plan: &mut Plan,
    part: usize,
    node: Node<'_, '_>,
    id: String,
    word: bool,
    field_depth: &mut usize,
) {
    let ns = node.tag_name().namespace();
    let mut field = *field_depth > 0;
    for element in node.descendants().filter(Node::is_element) {
        if element.tag_name().namespace() != ns {
            continue;
        }
        match element.tag_name().name() {
            "fldChar" => {
                field = true;
                match element.attribute((ns.unwrap_or_default(), "fldCharType")) {
                    Some("begin") => *field_depth += 1,
                    Some("end") => *field_depth = field_depth.saturating_sub(1),
                    _ => {}
                }
            }
            "fldSimple" | "instrText" | "fld" => field = true,
            _ => {}
        }
    }
    if field {
        plan.coverage
            .unsupported
            .push(format!("{id}: field, paragraph retained"));
        return;
    }
    let mut fragments = vec![];
    let mut next = 0;
    for child in node.children().filter(Node::is_element) {
        let mut runs = Vec::new();
        if child.has_tag_name((ns.unwrap_or_default(), "r")) {
            runs.push(child)
        }
        if word && child.has_tag_name((ns.unwrap_or_default(), "hyperlink")) {
            runs.extend(children(child, "r"))
        }
        for run in runs {
            let base = next;
            next += 1;
            // Keep tabs, hard line breaks and drawings in place within a run.
            for (i, t) in children(run, "t").enumerate() {
                let text = t.text().unwrap_or("");
                if text.trim().is_empty() {
                    continue;
                }
                let mut key = format!("{id}.r{base}");
                if i > 0 {
                    key.push_str(&format!(".t{i}"))
                }
                fragments.push((key, text, Slot::new(part, t)));
            }
        }
    }
    if fragments.is_empty() {
        return;
    }
    let (key, text) = if fragments.len() == 1 {
        (fragments[0].0.clone(), fragments[0].1.to_string())
    } else {
        (
            id.clone(),
            fragments
                .iter()
                .map(|(key, s, _)| format!("<run id=\"{key}\">{}</run>", escape(s)))
                .collect(),
        )
    };
    let slots = fragments
        .into_iter()
        .map(|(key, _, slot)| (key, slot))
        .collect();
    plan.units.push(Unit {
        id: key,
        text,
        location: id,
        targets: Targets::Runs(slots),
    });
    plan.coverage.eligible_locations += 1;
}

fn word_container(
    plan: &mut Plan,
    part: usize,
    node: Node<'_, '_>,
    base: &str,
    io: &dyn Interaction,
) -> Result<()> {
    let mut fields = 0;
    for (p, para) in children(node, "p").enumerate() {
        io.check()?;
        paragraph(plan, part, para, format!("{base}.p{p}"), true, &mut fields);
    }
    for (t, table) in children(node, "tbl").enumerate() {
        for (r, row) in children(table, "tr").enumerate() {
            let mut col = 0;
            for cell in children(row, "tc") {
                let props = children(cell, "tcPr").next();
                let span = props
                    .and_then(|n| children(n, "gridSpan").next())
                    .and_then(|s| {
                        s.attribute((s.tag_name().namespace().unwrap_or_default(), "val"))
                    })
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 16384);
                let continuation = props
                    .and_then(|n| children(n, "vMerge").next())
                    .is_some_and(|s| {
                        s.attribute((s.tag_name().namespace().unwrap_or_default(), "val"))
                            != Some("restart")
                    });
                if !continuation {
                    word_container(
                        plan,
                        part,
                        cell,
                        &format!("{base}.table{t}.row{r}.cell{col}"),
                        io,
                    )?;
                }
                col += span;
            }
        }
    }
    Ok(())
}

pub(super) fn word(pkg: &Package, plan: &mut Plan, io: &dyn Interaction) -> Result<()> {
    let (part, doc) = pkg.part(&pkg.main)?;
    let root = doc.root_element();
    ensure!(root.has_tag_name("document"), "Invalid Word main part");
    let body = children(root, "body")
        .next()
        .context("Missing document body")?;
    word_container(plan, part, body, "body", io)?;
    let rels = pkg.links(&pkg.main)?;
    let mut visited = HashSet::new();
    for (idx, section) in body
        .descendants()
        .filter(|n| n.has_tag_name((root.tag_name().namespace().unwrap_or_default(), "sectPr")))
        .enumerate()
    {
        for (tag, kind) in [("headerReference", "header"), ("footerReference", "footer")] {
            for reference in children(section, tag) {
                let path = link(&rels, rid(reference)?, kind)?;
                if !visited.insert(path) {
                    continue;
                }
                let (header, xml) = pkg.part(path)?;
                let variant = match reference
                    .attribute((root.tag_name().namespace().unwrap_or_default(), "type"))
                {
                    Some("first") => ".first",
                    Some("even") => ".even",
                    _ => "",
                };
                word_container(
                    plan,
                    header,
                    xml.root_element(),
                    &format!("section{idx}.{kind}{variant}"),
                    io,
                )?;
            }
        }
    }
    for (tag, label) in [
        ("txbxContent", "text boxes"),
        ("sdt", "content controls"),
        ("ins", "tracked changes"),
    ] {
        if body
            .descendants()
            .any(|e| e.has_tag_name((root.tag_name().namespace().unwrap_or_default(), tag)))
        {
            plan.coverage
                .unsupported
                .push(format!("Word body: {label} left unchanged"));
        }
    }
    for (ty, _) in rels.values() {
        if matches!(ty.as_str(), "footnotes" | "endnotes" | "comments" | "chart") {
            plan.coverage
                .unsupported
                .push(format!("Word {ty} part retained"));
        }
    }
    Ok(())
}
fn frame(plan: &mut Plan, part: usize, body: Node<'_, '_>, base: &str) {
    for (i, p) in body
        .children()
        .filter(|n| n.has_tag_name("p") && drawing(*n))
        .enumerate()
    {
        paragraph(plan, part, p, format!("{base}.p{i}"), false, &mut 0)
    }
}
fn drawing(n: Node<'_, '_>) -> bool {
    n.tag_name()
        .namespace()
        .is_some_and(|v| v.ends_with("/drawingml/2006/main") || v.ends_with("/drawingml/main"))
}

struct Shapes<'a> {
    pkg: &'a Package,
    path: &'a str,
    part: usize,
    notes: bool,
    io: &'a dyn Interaction,
}

impl Shapes<'_> {
    fn visit(&self, plan: &mut Plan, tree: Node<'_, '_>, base: &str) -> Result<()> {
        let shapes = tree.children().filter(|n| {
            n.is_element()
                && matches!(
                    n.tag_name().name(),
                    "sp" | "grpSp" | "pic" | "graphicFrame" | "cxnSp" | "contentPart"
                )
        });
        for (idx, shape) in shapes.enumerate() {
            self.io.check()?;
            let key = format!("{base}.shape{idx}");
            if shape.has_tag_name("grpSp") {
                self.visit(plan, shape, &key)?;
                continue;
            }
            if let Some(body) = children(shape, "txBody").next() {
                let placeholder = self.notes
                    && shape
                        .descendants()
                        .any(|n| n.has_tag_name("ph") && n.attribute("type") == Some("body"));
                let prefix = if placeholder {
                    base.to_owned()
                } else {
                    format!("{key}.tf")
                };
                frame(plan, self.part, body, &prefix);
            }
            for table in shape
                .descendants()
                .filter(|n| n.has_tag_name("tbl") && drawing(*n))
            {
                for (r, row) in children(table, "tr").enumerate() {
                    for (c, cell) in children(row, "tc").enumerate() {
                        if let Some(body) = children(cell, "txBody").next() {
                            frame(
                                plan,
                                self.part,
                                body,
                                &format!("{key}.table.row{r}.cell{c}"),
                            );
                        }
                    }
                }
            }
            for item in shape.descendants().filter(|n| n.has_tag_name("chart")) {
                let rels = self.pkg.links(self.path)?;
                let path = link(&rels, rid(item)?, "chart")?;
                let (_, chart) = self.pkg.part(path)?;
                let title = chart.descendants().find(|n| n.has_tag_name("title"));
                let kind = match title {
                    Some(t)
                        if t.descendants()
                            .any(|n| n.has_tag_name("strRef") || n.has_tag_name("f")) =>
                    {
                        "linked chart title"
                    }
                    Some(_) => "literal chart title",
                    None => "chart",
                };
                plan.coverage
                    .unsupported
                    .push(format!("{key}: {kind} and embedded data unchanged"));
            }
            if shape.descendants().any(|n| n.has_tag_name("relIds")) {
                plan.coverage
                    .unsupported
                    .push(format!("{key}: diagram retained"));
            }
        }
        Ok(())
    }
}

pub(super) fn slides(pkg: &Package, plan: &mut Plan, io: &dyn Interaction) -> Result<()> {
    let (_, doc) = pkg.part(&pkg.main)?;
    let root = doc.root_element();
    ensure!(
        root.has_tag_name("presentation"),
        "Invalid presentation main part"
    );
    let rels = pkg.links(&pkg.main)?;
    let mut seen = HashSet::new();
    let mut notes = Vec::new();
    for (i, slide) in children(root, "sldIdLst")
        .flat_map(|l| children(l, "sldId"))
        .enumerate()
    {
        let path = link(&rels, rid(slide)?, "slide")?;
        if !seen.insert(path.to_owned()) {
            continue;
        }
        let (part, xml) = pkg.part(path)?;
        let tree = children(xml.root_element(), "cSld")
            .flat_map(|c| children(c, "spTree"))
            .next()
            .context("Missing slide shape tree")?;
        Shapes {
            pkg,
            path,
            part,
            notes: false,
            io,
        }
        .visit(plan, tree, &format!("slide{i}"))?;
        let mut links: Vec<_> = pkg.links(path)?.into_values().collect();
        links.sort();
        for (kind, name) in links {
            if kind == "notesSlide" && seen.insert(name.clone()) {
                notes.push((i, name))
            }
        }
    }
    for (i, path) in notes {
        let (part, xml) = pkg.part(&path)?;
        let tree = children(xml.root_element(), "cSld")
            .flat_map(|c| children(c, "spTree"))
            .next()
            .context("Missing notes shape tree")?;
        Shapes {
            pkg,
            path: &path,
            part,
            notes: true,
            io,
        }
        .visit(plan, tree, &format!("slide{i}.notes"))?;
    }
    Ok(())
}
