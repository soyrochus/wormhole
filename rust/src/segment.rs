use crate::Unit;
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
        if size + n > limit && size > 0 {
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

/// Preserve all whitespace, including whitespace attached to punctuation.
pub fn segment_text(text: &str, budget: usize) -> Vec<String> {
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

pub fn batches(units: &[Unit], limit: usize) -> Vec<Vec<Segment>> {
    let limit = limit.max(1);
    let mut groups = Vec::new();
    let mut group = Vec::new();
    let mut used = 0;
    for (unit, u) in units.iter().enumerate() {
        let pieces = if u.atomic() {
            vec![u.text.clone()]
        } else {
            segment_text(&u.text, limit)
        };
        for (i, text) in pieces.into_iter().enumerate() {
            let size = text.chars().count();
            if used + size > limit && !group.is_empty() {
                groups.push(std::mem::take(&mut group));
                used = 0;
            }
            group.push(Segment {
                id: format!("{}#seg{i}", u.id),
                text,
                unit,
            });
            used += size;
        }
    }
    if !group.is_empty() {
        groups.push(group)
    }
    groups
}
