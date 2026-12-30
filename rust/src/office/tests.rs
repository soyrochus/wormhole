use super::*;
use isolation::{Reference, project};
use splice::{Patch, write};

struct Quiet;
impl Interaction for Quiet {}

fn fixture() -> Package {
    let file = std::fs::File::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/word.docx"
    ))
    .unwrap();
    Package::open(file, "docx", &Quiet).unwrap()
}

#[test]
fn fv02_snapshot_ownership_and_run_ids() {
    let a = fixture();
    let b = fixture();
    let mut plan = extract(&a, "docx", &Quiet).unwrap();
    let other = extract(&b, "docx", &Quiet).unwrap();
    assert!(plan.validate(&b, &Quiet).is_err());
    assert!(
        plan.units
            .iter()
            .map(|u| &u.id)
            .eq(other.units.iter().map(|u| &u.id))
    );
    let Targets::Runs(runs) = &mut plan.units[0].targets else {
        panic!()
    };
    runs[1].0 = runs[0].0.clone();
    assert!(plan.validate(&a, &Quiet).is_err());
    let mut plan = extract(&a, "docx", &Quiet).unwrap();
    let Targets::Runs(runs) = &mut plan.units[0].targets else {
        panic!()
    };
    runs[1].1 = runs[0].1.clone();
    assert!(plan.validate(&a, &Quiet).is_err());
    let mut plan = extract(&a, "docx", &Quiet).unwrap();
    plan.units[1].id = plan.units[0].id.clone();
    assert!(plan.validate(&a, &Quiet).is_err());
    assert!(ownership::disjoint(&[(0, 1, 1), (1, 3, 0)], 3, 2));
    assert!(!ownership::disjoint(&[(0, 1, 2)], 3, 2));
    assert!(!ownership::disjoint(&[(0, 2, 0), (1, 3, 1)], 3, 2));
}

#[test]
fn fv04_run_permutations_and_immutable_acceptance() {
    let pkg = fixture();
    let mut plan = extract(&pkg, "docx", &Quiet).unwrap();
    assert!(
        plan.insert(
            0,
            r#"<run id="body.p0.r0">first</run><run id="body.p0.r1"><b>nested</b></run>"#
        )
        .is_err()
    );
    assert!(plan.accepted[0].is_none());
    plan.insert(
        0,
        r#"<run id="body.p0.r1">second</run> <run id="body.p0.r0">first</run>"#,
    )
    .unwrap();
    assert!(plan.insert(0, "later").is_err());
    plan.insert(1, "<run>literal</run>").unwrap();
    let (changes, states, _) = plan.finish(&Quiet).unwrap();
    assert_eq!(crate::routing::tally(&states), (2, 8));
    let part = pkg.names["word/document.xml"];
    let values: Vec<_> = changes.parts[&part]
        .text
        .iter()
        .map(|(_, s)| s.as_str())
        .collect();
    assert_eq!(values, ["first", "second", "<run>literal</run>"]);
    assert_eq!(crate::routing::settle(Some(1), Some(2)), Some(1));
}

#[test]
fn fv05_splice_preserves_byte_gaps_and_fails_closed() {
    let patch = |start, end, s: &str| Patch {
        start,
        end,
        bytes: s.as_bytes().to_vec(),
    };
    let src = b"abcdef";
    assert_eq!(write(src, &[]).unwrap(), src);
    let ok = [
        patch(1, 2, "long"),
        patch(2, 3, ""),
        patch(5, 5, "!"),
        patch(6, 6, "."),
    ];
    assert_eq!(write(src, &ok).unwrap(), b"alongde!f.");
    for bad in [
        vec![patch(4, 2, "")],
        vec![patch(1, usize::MAX, "")],
        vec![patch(7, 7, "")],
        vec![patch(1, 3, ""), patch(2, 4, "")],
        vec![patch(2, 2, "a"), patch(2, 2, "b")],
        vec![patch(2, 2, "a"), patch(2, 3, "b")],
        vec![patch(4, 5, "a"), patch(0, 1, "b")],
    ] {
        assert!(write(src, &bad).is_none());
    }
}

#[test]
fn fv05_only_xml_space_and_escaped_content_change() {
    let src = r#"<r><t other="default" data=">" xml:space='default'>猫</t></r>"#;
    let doc = Document::parse(src).unwrap();
    let slot = Slot::new(0, doc.root_element().first_element_child().unwrap());
    let edits = Edits {
        text: vec![(slot, " <&>\r".into())],
        additions: None,
    };
    assert_eq!(
        render::apply(0, src, edits, &Quiet).unwrap(),
        r#"<r><t other="default" data=">" xml:space='preserve'> &lt;&amp;&gt;&#13;</t></r>"#
    );
}

#[test]
fn fv06_bounds_protection_and_count_overflow() {
    let r = |original, protected, replacement| Reference {
        original,
        protected,
        replacement,
    };
    assert_eq!(
        project(
            2,
            2,
            &[
                r(1, false, Some(0)),
                r(1, true, None),
                r(0, false, None),
                r(1, false, Some(1))
            ]
        ),
        Some((4, vec![2, 1, 0, 3]))
    );
    for bad in [r(2, true, None), r(1, true, Some(0)), r(1, false, Some(2))] {
        assert!(project(2, 2, &[bad]).is_none());
    }
    assert!(project(u32::MAX as usize, 1, &[]).is_none());
    assert!(project(1, usize::MAX, &[]).is_none());
}
