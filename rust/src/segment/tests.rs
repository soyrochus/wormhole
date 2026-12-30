use super::{
    Segment, materialize,
    planner::{Descriptor, plan},
};

fn group(weights: &[(usize, bool)], limit: usize) -> Option<Vec<(usize, usize)>> {
    let input: Vec<_> = weights
        .iter()
        .map(|&(weight, atomic)| Descriptor { weight, atomic })
        .collect();
    plan(&input, limit)
}

#[test]
fn fv01_examples_and_machine_limits() {
    let plain = |n| (n, false);
    let atomic = |n| (n, true);
    let max = usize::MAX;
    assert_eq!(group(&[], 0), Some(vec![]));
    assert_eq!(group(&[plain(1), plain(1)], 0), Some(vec![(0, 1), (1, 2)]));
    assert_eq!(
        group(&[plain(2), plain(3), plain(1)], 5),
        Some(vec![(0, 2), (2, 3)])
    );
    assert_eq!(
        group(&[plain(2), atomic(6), plain(3)], 5),
        Some(vec![(0, 1), (1, 2), (2, 3)])
    );
    assert_eq!(group(&[plain(1), plain(6)], 5), None);
    assert_eq!(group(&[plain(0)], 5), None);
    assert_eq!(group(&[atomic(0)], 0), None);
    assert_eq!(
        group(&[plain(max - 1), plain(2)], max),
        Some(vec![(0, 1), (1, 2)])
    );
    assert_eq!(group(&[plain(max - 1), plain(1)], max), Some(vec![(0, 2)]));
    assert_eq!(
        group(&[atomic(max), atomic(max)], 1),
        Some(vec![(0, 1), (1, 2)])
    );
}

#[test]
fn fv01_adapter_refuses_incomplete_or_conflicting_ranges() {
    let segment = || Segment {
        unit: 0,
        id: "x".into(),
        text: "a".into(),
    };
    for ranges in [
        vec![],
        vec![(0, 0)],
        vec![(0, 1)],
        vec![(1, 2)],
        vec![(0, 1), (0, 2)],
        vec![(0, 3)],
        vec![(0, 1), (1, 0)],
    ] {
        assert!(materialize(vec![segment(), segment()], ranges).is_err());
    }
}

#[test]
fn fv03_exact_unicode_partition_and_wire_keys() {
    use super::{
        pieces::{encode, index},
        segment_text,
    };
    let text = format!("\r\n café\u{301}🙂?  \t{}。\r\n", "猫".repeat(4097));
    for n in [0, 1, 3, 13, usize::MAX] {
        let chunks = segment_text(&text, n);
        assert!(
            chunks
                .iter()
                .all(|s| !s.is_empty() && s.chars().count() <= n.max(1))
        );
        assert_eq!(chunks.concat(), text);
    }
    assert!(index(b"abc", &[(0, 1, 1), (2, 3, 1)], 0, 3, false).is_none());
    assert!(index(b"abc", &[(0, 1, 1)], 0, 3, false).is_none());
    assert!(index(b"abc", &[(0, 1, 1), (1, 3, 2)], 0, 3, true).is_none());
    assert!(index(b"abc", &[(0, 3, 3)], 0, 1, true).is_some());
    for i in [0, 1, 21, usize::MAX] {
        let d = i.to_string();
        assert_eq!(
            encode(b"a", d.as_bytes(), i).unwrap(),
            format!("a#seg{i}").as_bytes()
        );
    }
    assert!(encode(b"a#seg0", b"1", 1).is_none());
    assert!(encode(b"a", b"01", 1).is_none());
    assert!(encode(b"a", b"0", 1).is_none());
    assert!(encode(b"a", b"18446744073709551616", 0).is_none());
}
