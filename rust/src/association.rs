use crate::routing;
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;

/// Resolve IDs while multiplicity is still visible. The same inverse is used
/// for provider responses, library maps, and tagged paragraph runs.
pub(crate) fn associate<'a>(
    expected: impl Iterator<Item = &'a str>,
    replies: impl IntoIterator<Item = (String, String)>,
) -> Result<Vec<Option<String>>> {
    let mut ids = HashMap::new();
    for (index, id) in expected.enumerate() {
        ensure!(ids.insert(id, index).is_none(), "Duplicate request ID");
    }
    let mut keys = Vec::new();
    let mut values = Vec::new();
    for (id, value) in replies {
        keys.push(*ids.get(id.as_str()).context("Unknown response ID")?);
        values.push(Some(value));
    }
    let positions = routing::align(ids.len(), &keys).context("Duplicate response ID")?;
    Ok(positions
        .into_iter()
        .map(|position| position.and_then(|i| values[i].take()))
        .collect())
}
