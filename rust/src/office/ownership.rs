// One part at a time, sorted by start. The owner is the logical unit index.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn exclusive(s: Seq<(usize, usize, usize)>, n: int, units: int) -> bool {
    forall|i: int| 0 <= i < s.len() ==> {
        &&& (#[trigger] s[i]).0 < s[i].1 <= n
        &&& s[i].2 < units
        &&& forall|j: int| 0 <= j < i ==> #[trigger] s[j].1 <= s[i].0
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok =>
    ensures ok == exclusive(slots@, len as int, units as int),
))]
pub fn disjoint(slots: &[(usize, usize, usize)], len: usize, units: usize) -> bool {
    let mut i = 0;
    let mut end = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= slots.len(),
            end == (if i == 0 { 0 } else { slots@[i-1].1 as int }),
            forall|k: int| 0 <= k < i ==> {
                &&& (#[trigger] slots@[k]).0 < slots@[k].1 <= len
                &&& slots@[k].2 < units
                &&& slots@[k].1 <= end
                &&& forall|j: int| 0 <= j < k ==> #[trigger] slots@[j].1 <= slots@[k].0
            },
        decreases slots.len() - i,
    ))]
    while i < slots.len() {
        let (a, b, owner) = slots[i];
        if a < end || a >= b || b > len || owner >= units {
            return false;
        }
        end = b;
        i += 1;
    }
    true
}
