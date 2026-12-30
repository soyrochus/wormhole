#![feature(proc_macro_hygiene)]
use vstd::prelude::*;

#[path = "../src/segment/planner.rs"]
mod planner;
use planner::Descriptor;

verus! {

pub open spec fn budget(requested: usize) -> int {
    if requested == 0 { 1 } else { requested as int }
}

pub open spec fn valid(s: Seq<Descriptor>, b: int) -> bool {
    forall|i: int| 0 <= i < s.len() ==> (
        #[trigger] s[i].weight > 0 && (s[i].weight <= b || s[i].atomic)
    )
}

pub open spec fn weight(s: Seq<Descriptor>, lo: int, hi: int) -> int
    decreases hi - lo
{
    if hi <= lo { 0 } else { weight(s, lo, hi - 1) + s[hi - 1].weight }
}

pub open spec fn greedy(s: Seq<Descriptor>, b: int, lo: int, hi: int) -> bool {
    let w = weight(s, lo, hi);
    &&& 0 <= lo < hi <= s.len()
    &&& w <= b || (hi == lo + 1 && s[lo].atomic && s[lo].weight > b)
    &&& hi == s.len() || w + s[hi].weight > b
}

// A partition of [0, end) is empty at zero, or extends a partition of
// [0, lo) with one nonempty greedy range [lo, end).
pub open spec fn partition(s: Seq<Descriptor>, b: int, rs: Seq<(usize, usize)>, end: int) -> bool
    decreases rs.len()
{
    &&& 0 <= end <= s.len()
    &&& (rs.len() == 0 <==> end == 0)
    &&& rs.len() > 0 ==> {
        let last = rs.last();
        &&& last.1 == end
        &&& greedy(s, b, last.0 as int, end)
        &&& partition(s, b, rs.drop_last(), last.0 as int)
    }
}

// Tag by position so that swapping identical descriptors is observable.
pub open spec fn occurrences(s: Seq<Descriptor>) -> Seq<int> {
    Seq::new(s.len(), |i: int| i)
}

pub open spec fn flatten<A>(source: Seq<A>, rs: Seq<(usize, usize)>) -> Seq<A>
    decreases rs.len()
{
    if rs.len() == 0 {
        Seq::empty()
    } else {
        let last = rs.last();
        flatten(source, rs.drop_last()) + source.subrange(last.0 as int, last.1 as int)
    }
}

// Applies to arbitrary indexed payloads, including IDs and texts.
pub proof fn lossless<A>(
    source: Seq<A>, s: Seq<Descriptor>, b: int, rs: Seq<(usize, usize)>, end: int,
)
    requires
        source.len() == s.len(),
        partition(s, b, rs, end),
    ensures
        flatten(source, rs) == source.take(end),
    decreases rs.len()
{
    if rs.len() == 0 {
        assert(source.take(end) =~= Seq::<A>::empty());
    } else {
        let lo = rs.last().0 as int;
        let prefix = rs.drop_last();
        lossless(source, s, b, prefix, lo);
        assert(source.take(lo) + source.subrange(lo, end) =~= source.take(end));
    }
}

}
