mod pieces;
mod planner;

use crate::Unit;
use anyhow::{Context, Result, ensure};
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

static SENTENCES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s).+?(?:[.!?…‽。！？；؛](?:\s+|$)|$)").unwrap());
static CLAUSES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s).+?(?:[,;:،，；：](?:\s+|$)|$)").unwrap());
static WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S+\s*|\s+").unwrap());

#[derive(Debug, Serialize, Clone)]
pub struct Segment {
    pub id: String,
    pub text: String,
    #[serde(skip)]
    pub unit: usize,
}

fn pack<'a>(chunks: impl Iterator<Item = &'a str>, limit: usize, out: &mut Vec<String>) {
    let mut current = String::new();
    let mut size = 0;
    for chunk in chunks {
        let n = chunk.chars().count();
        if n > limit - size && size > 0 {
            out.push(std::mem::take(&mut current));
            size = 0;
        }
        if n > limit {
            let mut start = 0;
            for (end, _) in chunk.char_indices().step_by(limit).skip(1) {
                out.push(chunk[start..end].to_owned());
                start = end;
            }
            out.push(chunk[start..].to_owned());
        } else {
            current.push_str(chunk);
            size += n;
        }
    }
    if size > 0 {
        out.push(current)
    }
}

fn candidates(text: &str, budget: usize) -> Vec<String> {
    let budget = budget.max(1);
    let mut out = Vec::new();
    for sentence in SENTENCES.find_iter(text).map(|m| m.as_str()) {
        if sentence.chars().count() <= budget {
            out.push(sentence.to_owned());
            continue;
        }
        let clauses = CLAUSES
            .find_iter(sentence)
            .map(|m| m.as_str())
            .collect::<Vec<_>>();
        if clauses.iter().all(|c| c.chars().count() <= budget) {
            pack(clauses.into_iter(), budget, &mut out)
        } else {
            pack(
                WORDS.find_iter(sentence).map(|m| m.as_str()),
                budget,
                &mut out,
            )
        }
    }
    out
}

// Regexes choose boundaries. Check the proposed contents against the
// original UTF-8 bytes before accepting any occurrence.
fn checked(
    text: &str,
    limit: usize,
    unit: usize,
    atomic: bool,
) -> Result<Vec<(pieces::Piece, String)>> {
    let chunks = if atomic {
        vec![text.to_owned()]
    } else {
        candidates(text, limit)
    };
    let mut pos = 0usize;
    let mut spans = Vec::with_capacity(chunks.len());
    for chunk in &chunks {
        let end = pos
            .checked_add(chunk.len())
            .context("Segment offset overflow")?;
        ensure!(
            text.get(pos..end) == Some(chunk.as_str()),
            "Invalid segment boundary"
        );
        spans.push((pos, end, chunk.chars().count()));
        pos = end;
    }
    let keys = pieces::index(text.as_bytes(), &spans, unit, limit.max(1), atomic)
        .context("Invalid source partition")?;
    Ok(keys.into_iter().zip(chunks).collect())
}

/// Preserve all whitespace, including whitespace attached to punctuation.
pub fn segment_text(text: &str, budget: usize) -> Vec<String> {
    checked(text, budget, 0, false)
        .expect("invalid segmentation")
        .into_iter()
        .map(|(_, text)| text)
        .collect()
}

/// Group extracted units using the same planner as the CLI and desktop.
///
/// # Panics
/// A broken internal segmentation or grouping invariant is a programming error.
/// The application uses the fallible entry point to stop before provider calls.
pub fn batches(units: &[Unit], limit: usize) -> Vec<Vec<Segment>> {
    try_batches(units, limit).expect("invalid internal batch plan")
}

pub(crate) fn try_batches(units: &[Unit], limit: usize) -> Result<Vec<Vec<Segment>>> {
    let mut segments = Vec::with_capacity(units.len());
    let mut descriptors = Vec::with_capacity(units.len());
    for (unit, u) in units.iter().enumerate() {
        let atomic = u.atomic();
        for (key, text) in checked(&u.text, limit, unit, atomic)? {
            ensure!(
                u.text.get(key.start..key.end) == Some(text.as_str()),
                "Segment content mismatch"
            );
            let id = pieces::encode(
                u.id.as_bytes(),
                key.ordinal.to_string().as_bytes(),
                key.ordinal,
            )
            .context("Invalid segment ID")?;
            descriptors.push(planner::Descriptor {
                weight: text.chars().count(),
                atomic,
            });
            segments.push(Segment {
                id: String::from_utf8(id)?,
                text,
                unit: key.unit,
            });
        }
    }

    let ranges = planner::plan(&descriptors, limit).context("Invalid segment weight")?;
    drop(descriptors);
    materialize(segments, ranges)
}

// This adapter is outside the proof. Only move segments forwards, without
// cloning text or trusting a malformed range to index the payload vector.
fn materialize(segments: Vec<Segment>, ranges: Vec<(usize, usize)>) -> Result<Vec<Vec<Segment>>> {
    let count = segments.len();
    let mut remaining = segments.into_iter();
    let mut groups = Vec::with_capacity(ranges.len());
    let mut cursor = 0;
    for (start, end) in ranges {
        ensure!(
            start == cursor && start < end && end <= count,
            "Invalid batch range"
        );
        groups.push(remaining.by_ref().take(end - start).collect());
        cursor = end;
    }
    ensure!(remaining.len() == 0, "Incomplete batch plan");
    Ok(groups)
}

#[cfg(test)]
mod tests;
