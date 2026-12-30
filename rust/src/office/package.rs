//! Package relationships, bounded input validation and atomic output publication.
use super::{Changes, render::apply};
use crate::Interaction;
use anyhow::{Context, Result, bail, ensure};
use roxmltree::{Document, Node};
use std::sync::Arc;
use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom, Write},
    path::Path,
};
use tempfile::NamedTempFile;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub struct Package {
    pub(super) snapshot: Arc<()>,
    zip: ZipArchive<File>,
    pub names: HashMap<String, usize>,
    xml: HashMap<usize, String>,
    pub main: String,
}

pub type Links = HashMap<String, (String, String)>;

pub fn link<'a>(links: &'a Links, id: &str, kind: &str) -> Result<&'a str> {
    let (ty, path) = links.get(id).context("Missing document relationship")?;
    ensure!(ty == kind, "Unexpected relationship type, expected {kind}");
    Ok(path)
}

pub fn rid<'a>(node: Node<'a, '_>) -> Result<&'a str> {
    node.attributes()
        .find(|a| a.name() == "id" && a.namespace().is_some_and(|s| s.ends_with("/relationships")))
        .map(|a| a.value())
        .context("Relationship ID missing")
}

fn resolve(base: &str, target: &str) -> Result<String> {
    ensure!(
        !target.contains('\\') && !target.contains("://"),
        "Invalid internal package relationship"
    );
    let mut parts: Vec<_> = if target.starts_with('/') || base.is_empty() {
        vec![]
    } else {
        base.split('/').collect()
    };
    for component in target.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                parts.pop().context("Relationship escapes package")?;
            }
            name => parts.push(name),
        }
    }
    Ok(parts.join("/"))
}

// zip 2.x builds an index keyed by name, so checking by_index alone can
// miss duplicate members. Count the central records before trusting the index.
fn check_directory(file: File, start: u64, count: usize) -> Result<()> {
    let mut reader = BufReader::new(file);
    reader.seek(SeekFrom::Start(start))?;
    let mut header = [0u8; 46];
    for _ in 0..count {
        reader.read_exact(&mut header)?;
        ensure!(&header[..4] == b"PK\x01\x02", "Invalid ZIP directory");
        let length =
            |offset: usize| i64::from(u16::from_le_bytes([header[offset], header[offset + 1]]));
        reader.seek_relative(length(28) + length(30) + length(32))?;
    }
    reader.read_exact(&mut header[..4])?;
    ensure!(&header[..4] != b"PK\x01\x02", "Duplicate ZIP path");
    Ok(())
}

const MAX_PART: u64 = 128 * 1024 * 1024;
const MAX_XML: u64 = 512 * 1024 * 1024;
impl Package {
    pub fn open(file: File, format: &str, io: &dyn Interaction) -> Result<Self> {
        let directory = file.try_clone()?;
        let mut zip = ZipArchive::new(file).context("Invalid or encrypted Office package")?;
        ensure!(zip.len() <= 50000, "Too many ZIP members");
        check_directory(directory, zip.central_directory_start(), zip.len())?;
        let mut names = HashMap::new();
        let mut xml = HashMap::new();
        let mut total = 0;
        for i in 0..zip.len() {
            io.check()?;
            let entry = zip.by_index(i).context("Cannot read ZIP member")?;
            let name = entry.name().to_owned();
            ensure!(
                entry.enclosed_name().is_some()
                    && !name.contains('\\')
                    && names.insert(name.clone(), i).is_none(),
                "Unsafe or duplicate ZIP path"
            );
            ensure!(
                !name.starts_with("_xmlsignatures/") && !name.ends_with("vbaProject.bin"),
                "Signed and macro-enabled packages are unsupported"
            );
            if name.ends_with(".xml") || name.ends_with(".rels") {
                ensure!(
                    entry.size() <= MAX_PART && total + entry.size() <= MAX_XML,
                    "Office XML exceeds safety limits"
                );
                let mut text = String::new();
                entry
                    .take(MAX_PART + 1)
                    .read_to_string(&mut text)
                    .context("Invalid UTF-8 Office XML or CRC")?;
                total += text.len() as u64;
                ensure!(
                    text.len() as u64 <= MAX_PART && total <= MAX_XML,
                    "Office XML exceeds safety limits"
                );
                Document::parse(&text).map_err(|_| {
                    anyhow::anyhow!("Malformed or unsupported Office XML in {name}")
                })?;
                xml.insert(i, text);
            }
        }
        let mut package = Self {
            snapshot: Arc::new(()),
            zip,
            names,
            xml,
            main: String::new(),
        };
        let root = package.links("")?;
        let mut roots = root.values().filter(|(k, _)| k == "officeDocument");
        let main = roots
            .next()
            .context("Office document relationship missing")?
            .1
            .clone();
        ensure!(roots.next().is_none(), "Ambiguous document root");
        let (_, manifest) = package.part("[Content_Types].xml")?;
        let expected = match format {
            "docx" => "wordprocessingml.document.main+xml",
            "pptx" => "presentationml.presentation.main+xml",
            "xlsx" => "spreadsheetml.sheet.main+xml",
            _ => bail!("Unsupported document type"),
        };
        ensure!(
            manifest
                .root_element()
                .children()
                .any(|e| e.has_tag_name("Override")
                    && e.attribute("PartName").and_then(|v| v.strip_prefix('/'))
                        == Some(main.as_str())
                    && e.attribute("ContentType")
                        .is_some_and(|v| v.ends_with(expected))),
            "File extension does not match Office content types"
        );
        package.part(&main)?;
        package.main = main;
        Ok(package)
    }

    pub(super) fn original(&self, part: usize) -> Result<&str> {
        self.xml
            .get(&part)
            .map(String::as_str)
            .context("Unknown XML part")
    }

    pub fn part(&self, path: &str) -> Result<(usize, Document<'_>)> {
        let i = *self
            .names
            .get(path)
            .with_context(|| format!("Missing package part {path}"))?;
        let xml = self.xml.get(&i).context("Expected an XML part")?;
        Ok((i, Document::parse(xml).context("Invalid Office XML")?))
    }

    pub fn links(&self, source: &str) -> Result<Links> {
        let (dir, file) = source.rsplit_once('/').unwrap_or(("", source));
        let path = if dir.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{dir}/_rels/{file}.rels")
        };
        let mut links = HashMap::new();
        if self.names.contains_key(&path) {
            let (_, rels) = self.part(&path)?;
            for item in rels
                .root_element()
                .children()
                .filter(|n| n.has_tag_name("Relationship"))
            {
                if item.attribute("TargetMode") == Some("External") {
                    continue;
                }
                let id = item.attribute("Id").context("Missing relationship ID")?;
                let kind = item
                    .attribute("Type")
                    .context("Missing relationship type")?
                    .rsplit('/')
                    .next()
                    .unwrap();
                let target = resolve(
                    dir,
                    item.attribute("Target")
                        .context("Missing relationship target")?,
                )?;
                ensure!(
                    links
                        .insert(id.to_string(), (kind.to_string(), target))
                        .is_none(),
                    "Duplicate relationship ID"
                );
            }
        }
        Ok(links)
    }

    pub fn save(
        mut self,
        path: &Path,
        format: &str,
        force: bool,
        mut changes: Changes,
        io: &dyn Interaction,
    ) -> Result<()> {
        io.check()?;
        ensure!(
            Arc::ptr_eq(&changes.snapshot, &self.snapshot),
            "Stale edit plan"
        );
        let parent = path.parent().context("Invalid output path")?;
        let mut temp =
            NamedTempFile::new_in(parent).context("Cannot stage output beside destination")?;
        let mut writer = ZipWriter::new(temp.as_file_mut());
        for i in 0..self.zip.len() {
            io.check()?;
            let original = self.zip.by_index(i)?;
            if let Some(edits) = changes.parts.remove(&i) {
                let text = self.xml.get_mut(&i).context("Expected editable XML")?;
                let updated = apply(i, text, edits, io)?;
                Document::parse(&updated).map_err(|_| anyhow::anyhow!("Invalid translated XML"))?;
                writer.start_file(
                    original.name(),
                    SimpleFileOptions::default().compression_method(original.compression()),
                )?;
                writer.write_all(updated.as_bytes())?;
                *text = updated;
            } else {
                writer.raw_copy_file(original)?;
            }
        }
        ensure!(changes.parts.is_empty(), "Unused package edits");
        writer.finish()?.sync_all()?;
        io.check()?;
        let saved =
            Self::open(temp.reopen()?, format, io).context("Could not verify staged output")?;
        ensure!(
            saved.names == self.names && saved.xml == self.xml,
            "Output verification failed"
        );
        drop(saved);
        io.check()?;
        if force {
            temp.persist(path).map_err(|e| e.error)?;
        } else {
            temp.persist_noclobber(path).map_err(|e| e.error)?;
        }
        Ok(())
    }
}
