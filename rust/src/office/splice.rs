#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Patch {
    pub start: usize,
    pub end: usize,
    pub bytes: Vec<u8>,
}

#[cfg(verus_keep_ghost)]
verus! {
// Mathematical splicing by prefix. The tail after the last edit is copied once.
pub open spec fn cursor(e: Seq<Patch>) -> int {
    if e.len() == 0 { 0 } else { e.last().end as int }
}

pub open spec fn prefix(x: Seq<u8>, e: Seq<Patch>) -> Seq<u8>
    decreases e.len()
{
    if e.len() == 0 { Seq::empty() } else {
        let p = e.drop_last();
        prefix(x,p) + x.subrange(cursor(p), e.last().start as int) + e.last().bytes@
    }
}

pub open spec fn ordered(e: Seq<Patch>, n: int) -> bool
    decreases e.len()
{
    if e.len() == 0 { true } else {
        let p = e.drop_last();
        &&& ordered(p,n)
        &&& cursor(p) <= e.last().start <= e.last().end <= n
        &&& p.len() == 0 || p.last().start < e.last().start
    }
}

pub proof fn prefix_bound(x: Seq<u8>, e: Seq<Patch>, i: int)
    requires ordered(e,x.len() as int), 0 <= i <= e.len(),
    ensures ordered(e.take(i),x.len() as int),
        prefix(x,e.take(i)).len() <= prefix(x,e).len(),
    decreases e.len() - i,
{
    if i == e.len() {
        assert(e.take(i) =~= e);
    } else {
        assert(e.drop_last().take(i) =~= e.take(i));
        prefix_bound(x,e.drop_last(),i);
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    requires lo <= hi <= src.len(), old(out)@.len() + hi - lo <= usize::MAX,
    ensures final(out)@ == old(out)@ + src@.subrange(lo as int, hi as int),
))]
fn copy(out: &mut Vec<u8>, src: &[u8], lo: usize, hi: usize) {
    out.extend_from_slice(&src[lo..hi]);
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result.is_some() == (ordered(edits@, src@.len() as int)
            && prefix(src@, edits@).len() + src@.len() - cursor(edits@) <= usize::MAX),
        result.is_some() ==> result.unwrap()@ == prefix(src@, edits@)
            + src@.subrange(cursor(edits@), src@.len() as int),
))]
pub fn write(src: &[u8], edits: &[Patch]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(src.len());
    let mut pos = 0;
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= edits.len(),
            pos <= src.len(),
            pos == cursor(edits@.take(i as int)),
            ordered(edits@.take(i as int), src.len() as int),
            out@ == prefix(src@, edits@.take(i as int)),
        decreases edits.len() - i,
    ))]
    while i < edits.len() {
        let edit = &edits[i];
        #[cfg(verus_keep_ghost)]
        proof! {
            let next = edits@.take(i + 1);
            assert(next.drop_last() =~= edits@.take(i as int));
            assert(next.last() == edits@[i as int]);
            if i > 0 { assert(next.drop_last().last() == edits@[i-1]); }
            if ordered(edits@,src@.len() as int) {
                prefix_bound(src@, edits@, i + 1);
                assert(cursor(edits@) <= src@.len());
                assert(next.last().start >= pos);
                assert(prefix(src@,next).len() == out@.len() + edit.start - pos + edit.bytes@.len());
            }
        }
        if pos > edit.start
            || edit.start > edit.end
            || edit.end > src.len()
            || (i > 0 && edits[i - 1].start >= edit.start)
            || edit.start - pos > usize::MAX - out.len()
        {
            return None;
        }
        copy(&mut out, src, pos, edit.start);
        if edit.bytes.len() > usize::MAX - out.len() {
            return None;
        }
        copy(&mut out, &edit.bytes, 0, edit.bytes.len());
        pos = edit.end;
        #[cfg(verus_keep_ghost)]
        proof! {
            let next = edits@.take(i + 1);
            assert(next.drop_last() =~= edits@.take(i as int));
            assert(next.last() == edits@[i as int]);
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(edits@.take(i as int) =~= edits@); }
    if src.len() - pos > usize::MAX - out.len() {
        return None;
    }
    copy(&mut out, src, pos, src.len());
    Some(out)
}
