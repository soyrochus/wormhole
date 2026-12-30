// An approved replacement is an offset in the appended portion of the table.
// Original entries are immutable, even when some references are unobserved.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Reference {
    pub original: usize,
    pub protected: bool,
    pub replacement: Option<usize>,
}

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn allowed(r: Reference, old: int, added: int) -> bool {
    &&& r.original < old
    &&& r.replacement.is_some() ==> !r.protected && r.replacement.unwrap() < added
}

pub open spec fn selection(r: Reference, old: int) -> int {
    if r.replacement.is_some() { old + r.replacement.unwrap() } else { r.original as int }
}

pub open spec fn isolated(rs: Seq<Reference>, old: int, added: int, indices: Seq<usize>) -> bool {
    &&& rs.len() == indices.len()
    &&& forall|j: int| 0 <= j < rs.len() ==> {
        &&& allowed(#[trigger] rs[j], old, added)
        &&& indices[j] == selection(rs[j], old)
        &&& indices[j] < old + added
        &&& rs[j].protected || rs[j].replacement.is_none() ==> indices[j] == rs[j].original
    }
}

// Abstract over the strings. Selecting a slot in the concatenated table
// resolves to the exact old or appended value, including repeated labels.
pub proof fn resolves<A>(before: Seq<A>, extra: Seq<A>, rs: Seq<Reference>, indices: Seq<usize>, j: int)
    requires isolated(rs,before.len() as int,extra.len() as int,indices), 0 <= j < rs.len()
    ensures (before + extra)[indices[j] as int] ==
        if rs[j].protected || rs[j].replacement.is_none() {
            before[rs[j].original as int]
        } else {
            extra[rs[j].replacement.unwrap() as int]
        }
{
    assert(allowed(rs[j],before.len() as int,extra.len() as int));
}
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result.is_some() == (base + added <= u32::MAX && base + added <= usize::MAX
            && forall|i: int| 0 <= i < refs.len() ==> allowed(#[trigger] refs@[i], base as int, added as int)),
        result.is_some() ==> result.unwrap().0 == base + added
            && isolated(refs@,base as int,added as int,result.unwrap().1@),
))]
pub fn project(base: usize, added: usize, refs: &[Reference]) -> Option<(usize, Vec<usize>)> {
    if added > usize::MAX - base || base + added > u32::MAX as usize {
        return None;
    }
    let mut indices: Vec<usize> = Vec::with_capacity(refs.len());
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            base + added <= usize::MAX,
            i == indices.len() <= refs.len(),
            forall|j: int| 0 <= j < i ==> {
                &&& allowed(#[trigger] refs@[j],base as int,added as int)
                &&& indices@[j] == selection(refs@[j],base as int)
                &&& indices@[j] < base + added
                &&& refs@[j].protected || refs@[j].replacement.is_none() ==> indices@[j] == refs@[j].original
            },
        decreases refs.len() - i,
    ))]
    while i < refs.len() {
        let r = &refs[i];
        if r.original >= base {
            return None;
        }
        let index = match r.replacement {
            None => r.original,
            Some(offset) => {
                if r.protected || offset >= added {
                    return None;
                }
                base + offset
            }
        };
        indices.push(index);
        i += 1;
    }
    Some((base + added, indices))
}
