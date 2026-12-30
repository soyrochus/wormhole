// The adapter resolves opaque IDs to request positions, retaining duplicates.
// Only the verified inverse below selects which response goes into each slot.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn unique(keys: Seq<usize>, n: int) -> bool {
    forall|i: int| 0 <= i < keys.len() ==> {
        &&& #[trigger] keys[i] < n
        &&& forall|j: int| 0 <= j < i ==> #[trigger] keys[j] != keys[i]
    }
}
pub open spec fn aligned(keys: Seq<usize>, slots: Seq<Option<usize>>) -> bool {
    &&& keys.len() <= usize::MAX
    &&& forall|j: int| 0 <= j < slots.len() ==> (#[trigger] slots[j]).is_some() ==> {
        let i = slots[j].unwrap();
        &&& i < keys.len()
        &&& keys[i as int] == j
    }
    &&& forall|i: int| 0 <= i < keys.len() ==> {
        &&& #[trigger] keys[i] < slots.len()
        &&& slots[keys[i] as int] == Some(i as usize)
    }
}

// Two reply orders that contain the same (request index, payload) pairs
// select the same value wherever both have an answer.
pub proof fn independent<A>(k: Seq<usize>, l: Seq<usize>, a: Seq<A>, b: Seq<A>,
    p: Seq<Option<usize>>, q: Seq<Option<usize>>, j: int)
    requires aligned(k,p), aligned(l,q), a.len() == k.len(), b.len() == l.len(),
        0 <= j < p.len(), p.len() == q.len(), p[j].is_some(),
        forall|i: int| #![trigger k[i]] 0 <= i < k.len() ==> exists|h: int|
            0 <= h < l.len() && #[trigger] l[h] == k[i] && b[h] == a[i],
    ensures q[j].is_some(), a[p[j].unwrap() as int] == b[q[j].unwrap() as int]
{
    let i = p[j].unwrap() as int;
    assert(k[i] == j);
    let h = choose|h: int| #![trigger l[h]] 0 <= h < l.len() && l[h] == k[i] && b[h] == a[i];
    assert(q[l[h] as int] == Some(h as usize));
}
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result.is_some() == unique(keys@, n as int),
        result.is_some() ==> result.unwrap()@.len() == n && aligned(keys@,result.unwrap()@),
))]
pub fn align(n: usize, keys: &[usize]) -> Option<Vec<Option<usize>>> {
    let mut slots: Vec<Option<usize>> = vec![None; n];
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            slots.len() == n, i <= keys.len(),
            forall|j: int| 0 <= j < n ==> (#[trigger] slots@[j]).is_some() ==> {
                let h = slots@[j].unwrap();
                &&& h < i
                &&& keys@[h as int] == j
            },
            forall|h: int| 0 <= h < i ==> {
                &&& #[trigger] keys@[h] < n
                &&& slots@[keys@[h] as int] == Some(h as usize)
                &&& forall|k: int| 0 <= k < h ==> #[trigger] keys@[k] != keys@[h]
            },
        decreases keys.len() - i,
    ))]
    while i < keys.len() {
        let j = keys[i];
        if j >= n || slots[j].is_some() {
            return None;
        }
        slots[j] = Some(i);
        i += 1;
    }
    Some(slots)
}

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn complete(parts: Seq<Option<Vec<u8>>>) -> bool {
    forall|j: int| 0 <= j < parts.len() ==> (#[trigger] parts[j]).is_some()
}
pub open spec fn concat(parts: Seq<Option<Vec<u8>>>) -> Seq<u8>
    decreases parts.len()
{
    if parts.len() == 0 { Seq::empty() } else {
        concat(parts.drop_last()) + parts.last().unwrap()@
    }
}
}

// Only an unresolved occurrence may acquire a result on retry.
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result == if first.is_some() { first } else { retry },
))]
pub fn settle<A>(first: Option<A>, retry: Option<A>) -> Option<A> {
    match first {
        Some(value) => Some(value),
        None => retry,
    }
}

// The entire unit fails if even one ordinal is absent.
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result.is_some() == complete(parts@),
        result.is_some() ==> result.unwrap()@ == concat(parts@),
))]
pub fn assemble(parts: &[Option<Vec<u8>>]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= parts.len(),
            forall|j: int| 0 <= j < i ==> (#[trigger] parts@[j]).is_some(),
            out@ == concat(parts@.take(i as int)),
        decreases parts.len() - i,
    ))]
    while i < parts.len() {
        let Some(bytes) = &parts[i] else { return None };
        out.extend_from_slice(bytes);
        #[cfg(verus_keep_ghost)]
        proof! {
            let next = parts@.take(i + 1);
            assert(next.drop_last() =~= parts@.take(i as int));
            assert(next.last() == parts@[i as int]);
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(parts@.take(i as int) =~= parts@); }
    Some(out)
}

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn count(states: Seq<bool>, state: bool) -> int
    decreases states.len()
{
    if states.len() == 0 { 0 } else {
        count(states.drop_last(),state) + if states.last() == state { 1int } else { 0int }
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result.0 == count(states@,true), result.1 == count(states@,false),
        result.0 + result.1 == states.len(),
))]
pub fn tally(states: &[bool]) -> (usize, usize) {
    let mut accepted = 0;
    let mut skipped = 0;
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            accepted + skipped == i <= states.len(),
            accepted == count(states@.take(i as int), true),
            skipped == count(states@.take(i as int), false),
        decreases states.len() - i,
    ))]
    while i < states.len() {
        if states[i] {
            accepted += 1;
        } else {
            skipped += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let next = states@.take(i + 1);
            assert(next.drop_last() =~= states@.take(i as int));
            assert(next.last() == states@[i as int]);
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(states@.take(i as int) =~= states@); }
    (accepted, skipped)
}
