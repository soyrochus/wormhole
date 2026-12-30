mod support;
use anyhow::{Result, bail};
use std::{
    cell::{Cell, RefCell},
    fs,
};
use support::*;
use tempfile::tempdir;
use wormhole_rs::{
    providers::{Provider, Translations},
    *,
};

struct Harness {
    choice: Decision,
    prompts: Cell<usize>,
    waits: RefCell<Vec<u64>>,
}
impl Harness {
    fn new(choice: Decision) -> Self {
        Self {
            choice,
            prompts: Cell::new(0),
            waits: RefCell::default(),
        }
    }
}
impl Interaction for Harness {
    fn wait(&self, n: u64) -> Result<()> {
        self.waits.borrow_mut().push(n);
        Ok(())
    }
    fn decide(&self, _: Question, _: &str) -> Decision {
        self.prompts.set(self.prompts.get() + 1);
        self.choice
    }
}
struct Faults {
    calls: usize,
    fail: usize,
    omit: bool,
    bad_tag: Option<&'static str>,
}
impl Faults {
    fn new(fail: usize) -> Self {
        Self {
            calls: 0,
            fail,
            omit: false,
            bad_tag: None,
        }
    }
}
impl Provider for Faults {
    fn name(&self) -> &str {
        "test"
    }
    fn translate(
        &mut self,
        segments: &[Segment],
        _: &Options,
        _: &dyn Interaction,
    ) -> Result<Translations> {
        self.calls += 1;
        if self.calls <= self.fail {
            bail!("temporary failure")
        }
        Ok(segments
            .iter()
            .skip(usize::from(self.omit))
            .map(|s| {
                let text = if s.text.starts_with("<run") {
                    self.bad_tag.unwrap_or(&s.text).to_owned()
                } else {
                    s.text.replace("SRC", "DST")
                };
                (s.id.clone(), text)
            })
            .collect())
    }
}
#[test]
fn segmentation_boundaries_and_whitespace() {
    for (s, n, expected) in [
        ("Hi. Next! ", 12, vec!["Hi. ", "Next! "]),
        ("One, two; three", 7, vec!["One, ", "two; ", "three"]),
        ("one  two ", 6, vec!["one  ", "two "]),
        ("猫🙂漢字hello", 3, vec!["猫🙂漢", "字he", "llo"]),
        ("  abc\n", 2, vec!["  ", "ab", "c\n"]),
        ("abc", 0, vec!["a", "b", "c"]),
    ] {
        let got = segment_text(s, n);
        assert_eq!(got, expected);
        assert_eq!(got.concat(), s);
    }
    assert!(segment_text("", 5).is_empty());
}
#[test]
fn retries_then_success_and_skip() {
    for failures in [3, 4] {
        let dir = tempdir().unwrap();
        let opts = options(dir.path(), "word.docx");
        let io = Harness::new(Decision::Abort);
        let mut provider = Faults::new(failures);
        let s = translate_with(&opts, &io, &mut provider).unwrap();
        assert_eq!(s.attempts, 4);
        assert_eq!(s.skipped_units, if failures == 3 { 0 } else { 10 });
        assert_eq!(*io.waits.borrow(), vec![1, 4, 9]);
    }
}
#[test]
fn three_consecutive_errors_abort_or_prompt() {
    for (non_interactive, choice) in [
        (true, Decision::Continue),
        (false, Decision::Abort),
        (false, Decision::Retry),
        (false, Decision::Continue),
    ] {
        let dir = tempdir().unwrap();
        let io = Harness::new(choice);
        let mut opts = options(dir.path(), "word.docx");
        opts.batch_guidance = 8;
        opts.non_interactive = non_interactive;
        let mut fake = Faults::new(12);
        let result = translate_with(&opts, &io, &mut fake);
        assert_eq!(io.prompts.get(), usize::from(!non_interactive));
        if non_interactive || choice == Decision::Abort {
            assert!(result.unwrap_err().is::<Aborted>());
            assert!(!opts.output.unwrap().exists());
        } else {
            let s = result.unwrap();
            assert_eq!(s.total_errors, 3);
            assert_eq!(
                s.attempts,
                s.total_batches + 9 + usize::from(choice == Decision::Retry)
            );
            // First tagged paragraph stays atomic even when much larger than the limit.
            assert!(xml(&s.output_path, "word/document.xml").contains("SRCBudget"));
        }
    }
}
#[test]
fn invalid_run_sets_keep_all_original_runs() {
    for broken in [
        r#"<run id="body.p0.r0">bad</run>"#,
        r#"<run id="body.p0.r0">bad</run><run id="body.p0.r0">again</run>"#,
        r#"<run id="body.p0.r1">bad</run><run id="unknown">no</run>"#,
        r#"before <run id="body.p0.r0">x</run><run id="body.p0.r1">y</run>"#,
    ] {
        let dir = tempdir().unwrap();
        let io = Harness::new(Decision::Abort);
        let mut fake = Faults::new(0);
        fake.bad_tag = Some(broken);
        let s = translate_with(&options(dir.path(), "word.docx"), &io, &mut fake).unwrap();
        assert_eq!(s.skipped_units, 1);
        let xml = xml(&s.output_path, "word/document.xml");
        assert!(xml.contains("SRCBudget") && xml.contains("SRCcost") && xml.contains("DSTRepeat"));
    }
}
#[test]
fn missing_translation_is_a_visible_skip() {
    let dir = tempdir().unwrap();
    let mut fake = Faults::new(0);
    fake.omit = true;
    let s = translate_with(
        &options(dir.path(), "slides.pptx"),
        &Harness::new(Decision::Abort),
        &mut fake,
    )
    .unwrap();
    assert_eq!((s.skipped_units, s.total_errors), (1, 1));
    assert!(xml(&s.output_path, "ppt/slides/slide1.xml").contains("SRCName"));
}
#[test]
fn preflight_abort_sends_nothing() {
    let dir = tempdir().unwrap();
    let mut fake = Faults::new(0);
    let mut opts = options(dir.path(), "book.xlsx");
    opts.non_interactive = false;
    assert!(
        translate_with(&opts, &Harness::new(Decision::Abort), &mut fake)
            .unwrap_err()
            .is::<Aborted>()
    );
    assert_eq!(fake.calls, 0);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn fv04_retry_only_the_missing_occurrence() {
    struct Partial(usize);
    impl Provider for Partial {
        fn name(&self) -> &str {
            "partial"
        }
        fn translate(
            &mut self,
            segments: &[Segment],
            _: &Options,
            _: &dyn Interaction,
        ) -> Result<Translations> {
            self.0 += 1;
            let mut replies = Translations::new();
            if self.0 == 1 {
                assert_eq!(segments.len(), 4);
                replies.insert(segments[3].id.clone(), "end".into());
            } else {
                assert_eq!(self.0, 2);
                assert_eq!(segments.len(), 1);
                assert_eq!(segments[0].id, "body.p2.r0#seg0");
                replies.insert(segments[0].id.clone(), "start ".into());
            }
            Ok(replies)
        }
    }
    let dir = tempdir().unwrap();
    let input = dir.path().join("partial.docx");
    rewrite(
        &fixture("word.docx"),
        &input,
        "word/document.xml",
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:t>two</w:t></w:r></w:p><w:p><w:r><w:t>three. four.</w:t></w:r></w:p></w:body></w:document>"#,
    );
    let s = translate_with(
        &Options::new(&input, "es"),
        &Harness::new(Decision::Retry),
        &mut Partial(0),
    )
    .unwrap();
    assert_eq!(
        (
            s.attempts,
            s.total_errors,
            s.translated_units,
            s.skipped_units
        ),
        (2, 3, 1, 2)
    );
    assert_eq!(
        xml(&s.output_path, "word/document.xml"),
        xml(&input, "word/document.xml").replace("three. four.", "start end")
    );
}

#[test]
fn fv04_failed_map_is_discarded_and_missing_middle_skips_whole_unit() {
    struct Map(bool);
    impl Provider for Map {
        fn name(&self) -> &str {
            "map"
        }
        fn translate(
            &mut self,
            segments: &[Segment],
            _: &Options,
            _: &dyn Interaction,
        ) -> Result<Translations> {
            let mut map: Translations = segments
                .iter()
                .filter(|s| !s.id.ends_with("#seg1"))
                .map(|s| (s.id.clone(), "new".to_owned()))
                .collect();
            if !self.0 {
                self.0 = true;
                map.insert("not-in-this-request".into(), "bad".into());
            }
            Ok(map)
        }
    }
    let dir = tempdir().unwrap();
    let src = simple(dir.path());
    let mut opts = Options::new(&src, "es");
    opts.batch_guidance = 3;
    let io = Harness::new(Decision::Continue);
    let result = translate_with(&opts, &io, &mut Map(false)).unwrap();
    assert_eq!(
        (result.total_batches, result.attempts, result.skipped_units),
        (3, 4, 1)
    );
    assert_eq!(*io.waits.borrow(), vec![1]);
    assert_unchanged(&src, &result.output_path, &[]);
}
