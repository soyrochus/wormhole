// Inputs are (start byte, end byte, Unicode scalar count) from the text adapter.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Piece {
    pub unit: usize,
    pub ordinal: usize,
    pub start: usize,
    pub end: usize,
}

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn spans(s: Seq<(usize, usize, usize)>, n: int, limit: int, atomic: bool) -> bool {
    &&& atomic ==> s.len() == 1
    &&& (s.len() == 0 ==> n == 0)
    &&& (s.len() > 0 ==> s.last().1 == n)
    &&& forall|j: int| 0 <= j < s.len() ==> {
        &&& (#[trigger] s[j]).0 == (if j == 0 { 0 } else { s[j-1].1 as int })
        &&& s[j].0 < s[j].1 <= n
        &&& s[j].2 > 0
        &&& atomic || s[j].2 <= limit
    }
}

pub open spec fn join(x: Seq<u8>, p: Seq<Piece>) -> Seq<u8>
    decreases p.len()
{
    if p.len() == 0 { Seq::empty() } else {
        join(x,p.drop_last()) + x.subrange(p.last().start as int,p.last().end as int)
    }
}

pub open spec fn keyed(p: Seq<Piece>, s: Seq<(usize, usize, usize)>, unit: usize) -> bool {
    forall|j: int| 0 <= j < p.len() ==> {
        &&& (#[trigger] p[j]).unit == unit
        &&& p[j].ordinal == j
        &&& p[j].start == s[j].0
        &&& p[j].end == s[j].1
    }
}

pub proof fn distinct(a: Seq<Piece>, b: Seq<Piece>, sa: Seq<(usize, usize, usize)>,
    sb: Seq<(usize, usize, usize)>, u: usize, v: usize, i: int, j: int)
    requires keyed(a,sa,u), keyed(b,sb,v), 0 <= i < a.len(), 0 <= j < b.len(), u != v || i != j
    ensures (a[i].unit,a[i].ordinal) != (b[j].unit,b[j].ordinal)
{}
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result.is_some() == spans(input@, src@.len() as int, limit as int, atomic),
        result.is_some() ==> {
            let p = result.unwrap()@;
            &&& p.len() == input.len()
            &&& keyed(p,input@,unit)
            &&& join(src@,p) == src@
        },
))]
pub fn index(
    src: &[u8],
    input: &[(usize, usize, usize)],
    unit: usize,
    limit: usize,
    atomic: bool,
) -> Option<Vec<Piece>> {
    if atomic && input.len() != 1 {
        return None;
    }
    let mut pieces: Vec<Piece> = Vec::with_capacity(input.len());
    let mut i = 0;
    let mut pos = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            atomic ==> input.len() == 1,
            i == pieces.len() <= input.len(),
            pos <= src.len(),
            pos == (if i == 0 { 0 } else { input@[i-1].1 as int }),
            keyed(pieces@,input@,unit),
            join(src@,pieces@) == src@.take(pos as int),
            forall|j: int| 0 <= j < i ==> {
                &&& (#[trigger] input@[j]).0 == (if j == 0 { 0 } else { input@[j-1].1 as int })
                &&& input@[j].0 < input@[j].1 <= src.len()
                &&& input@[j].2 > 0
                &&& atomic || input@[j].2 <= limit
            },
        decreases input.len() - i,
    ))]
    while i < input.len() {
        let (start, end, weight) = input[i];
        if start != pos
            || end <= start
            || end > src.len()
            || weight == 0
            || (!atomic && weight > limit)
        {
            return None;
        }
        let piece = Piece {
            unit,
            ordinal: i,
            start,
            end,
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            let next = pieces@.push(piece);
            assert(next.drop_last() =~= pieces@);
            assert(src@.take(pos as int) + src@.subrange(start as int, end as int) =~= src@.take(end as int));
        }
        pieces.push(piece);
        pos = end;
        i += 1;
    }
    if pos != src.len() {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(src@.take(pos as int) =~= src@); }
    Some(pieces)
}

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn decimal(d: Seq<u8>) -> int
    decreases d.len()
{
    if d.len() == 0 { 0 } else { 10 * decimal(d.drop_last()) + d.last() - 48 }
}
pub open spec fn digits_ok(d: Seq<u8>) -> bool {
    &&& d.len() > 0
    &&& d.len() == 1 || d[0] != 48
    &&& forall|j: int| 0 <= j < d.len() ==> 48 <= #[trigger] d[j] <= 57
}
pub proof fn value_bound(d: Seq<u8>, i: int)
    requires digits_ok(d), 0 < i <= d.len()
    ensures 0 <= decimal(d.take(i)) <= decimal(d)
    decreases d.len()
{
    if d.len() == 1 {
        assert(d.take(i) =~= d);
        reveal_with_fuel(decimal,2);
    } else {
        let p = d.drop_last();
        assert(digits_ok(p));
        if i < d.len() {
            value_bound(p,i);
            assert(p.take(i) =~= d.take(i));
        } else {
            value_bound(p,p.len() as int);
            assert(d.take(i) =~= d);
        }
    }
}
pub open spec fn wire(u: Seq<u8>, d: Seq<u8>) -> Seq<u8> {
    u + seq![35u8,115u8,101u8,103u8] + d
}
pub open spec fn plain(u: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < u.len() ==> #[trigger] u[i] != 35
}
pub proof fn injective(a: Seq<u8>, b: Seq<u8>, da: Seq<u8>, db: Seq<u8>)
    requires plain(a), plain(b), wire(a,da) == wire(b,db)
    ensures a == b, decimal(da) == decimal(db)
{
    if a.len() < b.len() {
        assert(wire(a,da)[a.len() as int] == 35);
        assert(b[a.len() as int] == 35);
    } else if b.len() < a.len() {
        assert(wire(b,db)[b.len() as int] == 35);
        assert(a[b.len() as int] == 35);
    }
    assert(a.len() == b.len());
    assert forall|i: int| 0 <= i < a.len() implies a[i] == b[i] by {
        assert(wire(a,da)[i] == a[i]);
        assert(wire(b,db)[i] == b[i]);
    }
    assert(a =~= b);
    assert(wire(a,da).len() == a.len() + 4 + da.len());
    assert(wire(b,db).len() == b.len() + 4 + db.len());
    assert(da.len() == db.len());
    assert forall|i: int| 0 <= i < da.len() implies da[i] == db[i] by {
        assert(wire(a,da)[a.len() + 4 + i] == da[i]);
        assert(wire(b,db)[a.len() + 4 + i] == db[i]);
    }
    assert(da =~= db);
}
}

// Check the decimal formatter's output before it crosses the wire.
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result.is_some() == (plain(unit@) && digits_ok(digits@) && decimal(digits@) == ordinal),
        result.is_some() ==> {
        &&& plain(unit@)
        &&& decimal(digits@) == ordinal
        &&& result.unwrap()@ == wire(unit@,digits@)
    },
))]
pub fn encode(unit: &[u8], digits: &[u8], ordinal: usize) -> Option<Vec<u8>> {
    if digits.is_empty() || (digits.len() > 1 && digits[0] == b'0') {
        return None;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= unit.len(), forall|j: int| 0 <= j < i ==> #[trigger] unit@[j] != 35,
        decreases unit.len() - i,
    ))]
    while i < unit.len() {
        if unit[i] == b'#' {
            return None;
        }
        i += 1;
    }
    let mut n = 0usize;
    let mut j = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant j <= digits.len(), n == decimal(digits@.take(j as int)),
            forall|k: int| 0 <= k < j ==> 48 <= #[trigger] digits@[k] <= 57,
        decreases digits.len() - j,
    ))]
    while j < digits.len() {
        let byte = digits[j];
        #[allow(clippy::manual_range_contains)] // Expose the two bounds directly to Verus.
        if byte < b'0' || byte > b'9' {
            return None;
        }
        let d = (byte - b'0') as usize;
        #[cfg(verus_keep_ghost)]
        proof! {
            let next = digits@.take(j + 1);
            assert(next.drop_last() =~= digits@.take(j as int));
            assert(next.last() == digits@[j as int]);
            if digits_ok(digits@) { value_bound(digits@,j + 1); }
        }
        if n > usize::MAX / 10 || n * 10 > usize::MAX - d {
            return None;
        }
        n = n * 10 + d;
        j += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(digits@.take(j as int) =~= digits@); }
    if n != ordinal {
        return None;
    }
    let mut id = Vec::new();
    id.extend_from_slice(unit);
    #[allow(clippy::byte_char_slices)] // Explicit bytes allow a proof of the wire delimiter.
    let marker = [b'#', b's', b'e', b'g'];
    #[cfg(verus_keep_ghost)]
    proof! { assert(marker@ =~= seq![35u8,115u8,101u8,103u8]); }
    id.extend_from_slice(&marker);
    id.extend_from_slice(digits);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(digits@.take(j as int) =~= digits@);
        assert(id@ =~= wire(unit@,digits@));
    }
    Some(id)
}
