mod support;
use serde_json::Value;
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use support::*;
use tempfile::tempdir;
use wormhole_rs::{
    providers::{Provider, Translations},
    *,
};

#[derive(Default)]
struct Substitute {
    calls: Vec<Vec<Segment>>,
}
impl Provider for Substitute {
    fn name(&self) -> &str {
        "deterministic"
    }
    fn translate(
        &mut self,
        segments: &[Segment],
        _: &Options,
        _: &dyn Interaction,
    ) -> anyhow::Result<Translations> {
        self.calls.push(segments.to_vec());
        Ok(segments
            .iter()
            .rev()
            .map(|seg| {
                let text = match seg.text.as_str() {
                    "SRCResult" => "=safe text".to_owned(),
                    "SRCNo" | "SRCYes" | "SRCRepeat" => seg.text.replace("SRC", "DST"),
                    _ => seg.text.replace("SRC", "DST"),
                };
                (seg.id.clone(), text)
            })
            .collect())
    }
}
struct Silent;
impl Interaction for Silent {}
fn run(name: &str, dir: &Path) -> (Summary, Vec<Segment>) {
    let opts = options(dir, name);
    let mut fake = Substitute::default();
    let summary = translate_with(&opts, &Silent, &mut fake).unwrap();
    assert_eq!(summary.total_units, summary.translated_units);
    assert_eq!(summary.total_errors, 0);
    assert_eq!(fake.calls.len(), 1);
    let inputs = fake.calls.pop().unwrap();
    // Compare every unchanged baseline location and its tagged payload.
    let saved: Value = serde_json::from_str(include_str!("fixtures/python-baseline.json")).unwrap();
    for legacy in saved[&summary.document_type][0].as_array().unwrap() {
        let id = legacy["id"].as_str().unwrap();
        if id.starts_with("section1.")
            || id.starts_with("slide0.notes.shape")
            || matches!(id, "sheet0.A1#seg0" | "sheet0.C1#seg0" | "sheet0.B3#seg0")
        {
            continue;
        }
        let current = inputs.iter().find(|s| s.id == id).unwrap();
        assert_eq!(legacy["text"], current.text);
    }
    assert!(!summary.to_string().contains("SRC"));
    (summary, inputs)
}

#[test]
fn echo_complete_packages_and_launch_from_elsewhere() {
    let dir = tempdir().unwrap();
    for name in ["word.docx", "slides.pptx", "book.xlsx"] {
        let original = fixture(name);
        let local = dir.path().join(format!("réunion 3.{name}"));
        fs::copy(&original, &local).unwrap();
        let out = cli(dir.path())
            .arg(local.file_name().unwrap())
            .args([
                "-p",
                "echo",
                "-t",
                " Español  /  中文 ",
                "--non-interactive",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let output = derive_output(&local, " Español  /  中文 ");
        assert!(output.exists());
        assert_unchanged(&original, &output, &[]);
        assert_unchanged(&original, &local, &[]);
        assert!(String::from_utf8_lossy(&out.stdout).contains("0 skipped"));
    }
}
#[test]
fn word_hyperlinks_nested_cells_and_linked_sections() {
    let dir = tempdir().unwrap();
    let (s, segments) = run("word.docx", dir.path());
    assert_eq!(s.total_units, 10);
    assert_eq!(s.coverage.unsupported.len(), 1);
    assert_eq!(segments.iter().filter(|r| r.text == "SRCRepeat").count(), 2);
    assert_eq!(segments.iter().filter(|r| r.text == "SRCHeader").count(), 1);
    let doc = xml(&s.output_path, "word/document.xml");
    for token in [
        "DSTLink",
        "DSTNested",
        "DSTMerged",
        "DSTBudget &amp;",
        "DSTcost &lt;",
        "<w:b/>",
        "<w:i/>",
        "w:hyperlink",
        "PAGE",
    ] {
        assert!(doc.contains(token), "{token}")
    }
    for i in 1..=3 {
        assert!(xml(&s.output_path, &format!("word/header{i}.xml")).contains("DST"))
    }
    assert!(xml(&s.output_path, "word/footer1.xml").contains("DSTFooter"));
    assert_unchanged(
        &s.input_path,
        &s.output_path,
        &[
            "word/document.xml",
            "word/header1.xml",
            "word/header2.xml",
            "word/header3.xml",
            "word/footer1.xml",
        ],
    );
}
#[test]
fn slides_keep_geometry_groups_notes_and_chart() {
    let dir = tempdir().unwrap();
    let (s, segments) = run("slides.pptx", dir.path());
    assert_eq!(s.total_units, 5);
    assert_eq!(segments.iter().filter(|r| r.text == "SRCNotes").count(), 1);
    assert!(s.coverage.unsupported[0].contains("literal chart title"));
    let parts = [
        "ppt/slides/slide1.xml",
        "ppt/slides/slide2.xml",
        "ppt/notesSlides/notesSlide1.xml",
    ];
    for part in parts {
        assert_eq!(
            xml(&s.input_path, part).replace("SRC", "DST"),
            xml(&s.output_path, part).replace(" xml:space=\"preserve\"", "")
        );
    }
    assert!(xml(&s.output_path, "ppt/charts/chart1.xml").contains("SRCChart"));
    assert_unchanged(&s.input_path, &s.output_path, &parts);
}
#[test]
fn workbook_protects_criteria_splits_shared_strings_and_preserves_styles() {
    let dir = tempdir().unwrap();
    let (s, segments) = run("book.xlsx", dir.path());
    assert_eq!(
        (
            s.total_units,
            s.coverage.eligible_locations,
            s.coverage.protected.len()
        ),
        (5, 6, 3)
    );
    assert_eq!(segments[0].id, "sheet0.B1#seg0");
    assert_eq!(segments.iter().filter(|r| r.text == "SRCRepeat").count(), 1);
    assert!(
        !segments
            .iter()
            .any(|r| r.text.contains("Rich") || r.text == "SRCNo")
    );
    let parts = [
        "xl/worksheets/sheet1.xml",
        "xl/worksheets/sheet2.xml",
        "xl/sharedStrings.xml",
    ];
    let book = xml(&s.output_path, parts[0]);
    for token in [
        "<v>0</v>",
        "<v>1</v>",
        "IF(A1=\"SRCYes\",1,0)",
        "SRCYes,SRCNo",
        "SRCRich",
        "DSTRepeat",
        "=safe text",
        "DSTMerged",
        "#DIV/0!",
        "00123",
        "<mergeCell",
    ] {
        assert!(book.contains(token), "{token}")
    }
    assert!(xml(&s.output_path, parts[1]).contains("DSTRepeat"));
    let table = xml(&s.output_path, parts[2]);
    assert!(
        table.contains("SRCYes") && table.contains("DSTYes") && table.contains("uniqueCount=\"2\"")
    );
    assert_unchanged(&s.input_path, &s.output_path, &parts);
}
#[test]
fn cancellation_while_saving_preserves_both_files() {
    struct AbortSave(AtomicBool);
    impl Interaction for AbortSave {
        fn info(&self, msg: &str) {
            if msg.starts_with("Saving and") {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        fn cancelled(&self) -> bool {
            self.0.load(Ordering::Relaxed)
        }
    }
    let dir = tempdir().unwrap();
    let mut opts = options(dir.path(), "word.docx");
    opts.force = true;
    let out = opts.output.as_ref().unwrap();
    fs::write(out, b"previous").unwrap();
    let err =
        translate_with(&opts, &AbortSave(false.into()), &mut Substitute::default()).unwrap_err();
    assert!(err.is::<Aborted>());
    assert_eq!(fs::read(out).unwrap(), b"previous");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}
#[test]
fn overwrite_conflict_usage_and_invalid_packages() {
    let dir = tempdir().unwrap();
    let p = dir.path();
    let src = simple(p);
    for (args, code) in [
        (vec!["--help"], 0),
        (vec![], 2),
        (vec!["missing.docx", "-t", "es"], 1),
        (vec!["simple.docx"], 2),
        (
            vec!["simple.docx", "-t", "es", "-o", "simple.docx", "-f"],
            1,
        ),
        (vec!["simple.docx", "-t", "es", "-p", "unknown"], 1),
        (vec!["simple.docx", "-t", "es", "-p", "openai"], 1),
    ] {
        assert_eq!(
            cli(p).args(args).output().unwrap().status.code(),
            Some(code)
        );
    }
    let old = p.join("old.docx");
    fs::write(&old, b"original").unwrap();
    let mut opts = Options::new(&src, "en");
    opts.output = Some(old.clone());
    let mut fake = Substitute::default();
    assert!(translate_with(&opts, &Silent, &mut fake).is_err());
    opts.force = true;
    let alias = p.join("alias.docx");
    fs::hard_link(&src, &alias).unwrap();
    opts.output = Some(alias);
    assert!(translate_with(&opts, &Silent, &mut fake).is_err());
    let invalid = p.join("malformed.docx");
    rewrite(&src, &invalid, "word/document.xml", "<invalid>");
    opts.output = Some(old.clone());
    opts.input_file = Some(invalid);
    assert!(translate_with(&opts, &Silent, &mut fake).is_err());
    assert!(fake.calls.is_empty());
    assert_eq!(fs::read(&old).unwrap(), b"original");
    assert_eq!(
        derive_output(Path::new("x.DOCX"), "中文"),
        Path::new("x_translated.DOCX")
    );
}

#[test]
fn sparse_workbook_and_no_eligible_units() {
    let dir = tempdir().unwrap();
    let p = dir.path();
    let mut src = fixture("book.xlsx");
    for i in 1..=2 {
        let next = p.join(format!("tmp{i}.xlsx"));
        rewrite(
            &src,
            &next,
            &format!("xl/worksheets/sheet{i}.xml"),
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension ref="A1:XFD1048576"/><sheetData><row r="1048576"><c r="XFD1048576" t="n"><v>5</v></c></row></sheetData></worksheet>"#,
        );
        src = next;
    }
    let mut fake = Substitute::default();
    let result = translate_with(&Options::new(src, "es"), &Silent, &mut fake).unwrap();
    assert!(fake.calls.is_empty() && result.to_string().contains("No eligible text"));
}

#[test]
fn workbook_preflight_decline_on_stdin_exits_two() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = tempdir().unwrap();
    let mut child = cli(dir.path())
        .arg(fixture("book.xlsx"))
        .args(["-p", "echo", "-t", "es", "-o", "out.xlsx"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"a\n").unwrap();
    let result = child.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(!dir.path().join("out.xlsx").exists());
}

#[test]
fn failure_to_publish_does_not_repeat_requests_or_leave_staging() {
    struct OtherWriter(std::path::PathBuf);
    impl Interaction for OtherWriter {
        fn info(&self, msg: &str) {
            if msg.starts_with("Saving and") {
                fs::write(&self.0, b"existing result").unwrap();
            }
        }
    }
    let dir = tempdir().unwrap();
    let opts = options(dir.path(), "word.docx");
    let out = opts.output.as_ref().unwrap();
    let mut fake = Substitute::default();
    assert!(translate_with(&opts, &OtherWriter(out.clone()), &mut fake).is_err());
    assert_eq!(fs::read(out).unwrap(), b"existing result");
    assert_eq!(fake.calls.len(), 1);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn later_hidden_sheet_can_protect_an_earlier_label_before_grouping() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("cross-sheet.xlsx");
    let source = fixture("book.xlsx");
    let part = "xl/worksheets/sheet2.xml";
    let hidden = xml(&source, part).replace(
        "</row>",
        r#"<c r="C1"><f>IF("SRCRepeat"='Data'!$A$3,1,0)</f><v>1</v></c>
           <c r="D1"><f>INDIRECT("B1")</f><v/></c></row>"#,
    );
    rewrite(&source, &input, part, &hidden);
    let mut opts = options(dir.path(), "book.xlsx");
    opts.input_file = Some(input);
    let mut fake = Substitute::default();
    let summary = translate_with(&opts, &Silent, &mut fake).unwrap();
    assert!(
        summary
            .coverage
            .protected
            .iter()
            .any(|s| s.starts_with("sheet0.A3: formula"))
    );
    assert!(
        summary
            .coverage
            .warnings
            .iter()
            .any(|s| s.contains("complex formula"))
    );
    assert!(xml(&summary.output_path, "xl/worksheets/sheet1.xml").contains(">SRCRepeat</t>"));
    let out = xml(&summary.output_path, part);
    assert!(out.contains(">DSTRepeat</t>"));
    assert!(out.contains(r#"IF("SRCRepeat"='Data'!$A$3,1,0)"#));
    assert!(
        fake.calls[0]
            .iter()
            .any(|s| s.id == "sheet1.A1#seg0" && s.text == "SRCRepeat")
    );
}

#[test]
fn linked_chart_title_and_embedded_data_remain_intact() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("linked.pptx");
    let source = fixture("slides.pptx");
    let part = "ppt/charts/chart1.xml";
    let mut chart = xml(&source, part);
    let start = chart.find("<c:rich>").unwrap();
    let end = chart.find("</c:rich>").unwrap() + "</c:rich>".len();
    chart.replace_range(start..end, "<c:strRef><c:f>Sheet1!$A$1</c:f></c:strRef>");
    rewrite(&source, &input, part, &chart);
    let mut opts = options(dir.path(), "slides.pptx");
    opts.input_file = Some(input.clone());
    let summary = translate_with(&opts, &Silent, &mut Substitute::default()).unwrap();
    assert!(
        summary
            .coverage
            .unsupported
            .iter()
            .any(|s| s.contains("slide0.") && s.contains("linked chart title"))
    );
    assert_unchanged(
        &input,
        &summary.output_path,
        &[
            "ppt/slides/slide1.xml",
            "ppt/slides/slide2.xml",
            "ppt/notesSlides/notesSlide1.xml",
        ],
    );
}
