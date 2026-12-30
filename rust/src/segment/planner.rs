//! Greedy half-open ranges over segment occurrences. See verification/fv01.rs.
#[cfg(verus_keep_ghost)]
use crate::{budget, flatten, greedy, lossless, occurrences, partition, valid, weight};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Descriptor {
    pub weight: usize,
    pub atomic: bool,
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok =>
    ensures ok == valid(input@, limit as int)
))]
fn valid_input(input: &[Descriptor], limit: usize) -> bool {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= input.len(),
            forall|j: int| 0 <= j < i ==> (#[trigger] input@[j].weight > 0
                && (input@[j].weight <= limit || input@[j].atomic)),
        decreases input.len() - i,
    ))]
    while i < input.len() {
        let item = &input[i];
        if item.weight == 0 || (item.weight > limit && !item.atomic) {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost, verus_spec(end =>
    requires start < input.len(), valid(input@, limit as int),
    ensures greedy(input@, limit as int, start as int, end as int),
))]
fn batch_end(input: &[Descriptor], start: usize, limit: usize) -> usize {
    let mut end = start + 1;
    let mut used = input[start].weight;
    #[cfg(verus_keep_ghost)]
    proof! { reveal_with_fuel(weight, 2); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            start < end <= input.len(),
            used == weight(input@, start as int, end as int),
            used <= limit || (end == start + 1 && input@[start as int].atomic
                && input@[start as int].weight == used),
        decreases input.len() - end,
    ))]
    // Guard subtraction first. An oversized atomic segment remains alone.
    while end < input.len() && used <= limit && input[end].weight <= limit - used {
        used += input[end].weight;
        end += 1;
    }
    end
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result.is_some() == valid(input@, budget(requested)),
        result.is_some() ==> partition(input@, budget(requested), result.unwrap()@, input.len() as int),
        result.is_some() ==> flatten(occurrences(input@), result.unwrap()@) == occurrences(input@),
))]
pub fn plan(input: &[Descriptor], requested: usize) -> Option<Vec<(usize, usize)>> {
    let limit = if requested == 0 { 1 } else { requested };
    if !valid_input(input, limit) {
        return None;
    }
    let mut ranges = Vec::new();
    let mut start = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            limit == budget(requested),
            valid(input@, limit as int),
            partition(input@, limit as int, ranges@, start as int),
        decreases input.len() - start,
    ))]
    while start < input.len() {
        let end = batch_end(input, start, limit);
        #[cfg(verus_keep_ghost)]
        proof! { assert(ranges@.push((start, end)).drop_last() =~= ranges@); }
        ranges.push((start, end));
        start = end;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        let ids = occurrences(input@);
        lossless(ids, input@, limit as int, ranges@, start as int);
        assert(ids.take(start as int) =~= ids);
    }
    Some(ranges)
}
