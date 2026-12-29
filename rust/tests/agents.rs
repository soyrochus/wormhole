use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use tempfile::tempdir;
use wormhole_rs::{
    providers::{Settings, build, classify},
    *,
};
struct TestIo(Option<Instant>);
impl Interaction for TestIo {
    fn cancelled(&self) -> bool {
        self.0
            .is_some_and(|t| t.elapsed() > Duration::from_millis(400))
    }
}
fn invoke(
    stub: &Path,
    name: &str,
    model: &str,
    cancel: bool,
) -> anyhow::Result<providers::Translations> {
    let kind = classify(name).unwrap();
    let prefix = match kind {
        "claude-code" => "CLAUDE",
        "codex" => "CODEX",
        _ => "COPILOT",
    };
    let bin = format!("WORMHOLE_{prefix}_BIN");
    let setting = format!("WORMHOLE_{prefix}_MODEL");
    let s = Settings::from_pairs([
        ("LLM_PROVIDER", name),
        (bin.as_str(), stub.to_str().unwrap()),
        (setting.as_str(), "test-model"),
        ("WORMHOLE_AGENT_TIMEOUT", "1"),
    ]);
    let mut opts = Options::new("x.docx", "es");
    if model != "test-model" {
        opts.model = Some(model.into());
    }
    let mut agent = build(&opts, &s)?;
    assert_eq!(agent.name(), kind);
    agent.translate(
        &[Segment {
            id: "x".into(),
            text: "SRCHello".into(),
            unit: 0,
        }],
        &opts,
        &TestIo(cancel.then(Instant::now)),
    )
}
#[test]
fn native_agent_stubs_use_private_workdirs_and_respect_cancellation() {
    let dir = tempdir().unwrap();
    let stub = dir
        .path()
        .join(format!("test agent{}", std::env::consts::EXE_SUFFIX));
    assert!(
        Command::new("rustc")
            .args(["--edition=2024", "tests/support/agent.rs", "-o"])
            .arg(&stub)
            .status()
            .unwrap()
            .success()
    );
    let check_cleanup = || {
        let location = fs::read_to_string(stub.with_extension("location")).unwrap();
        assert!(!PathBuf::from(location).exists());
    };
    for name in ["claude_code", "chatgpt", "github-copilot"] {
        let reply = invoke(&stub, name, "test-model", false).unwrap();
        assert_eq!(reply["x"], "Hola");
        check_cleanup();
    }
    let failure = invoke(&stub, "codex", "failure", false)
        .unwrap_err()
        .to_string();
    assert!(failure.contains("sign-in") && !failure.contains("secret diagnostic"));
    let start = Instant::now();
    assert!(
        invoke(&stub, "claude", "slow", false)
            .unwrap_err()
            .to_string()
            .contains("timed out")
    );
    check_cleanup();
    assert!(
        invoke(&stub, "copilot_cli", "slow", true)
            .unwrap_err()
            .is::<Aborted>()
    );
    check_cleanup();
    assert!(start.elapsed() < Duration::from_secs(6));
}
#[test]
fn missing_executable_fails_before_invocation() {
    let dir = tempdir().unwrap();
    let e = invoke(
        &dir.path().join("missing-exe"),
        "codex-cli",
        "test-model",
        false,
    )
    .unwrap_err();
    assert!(e.to_string().contains("WORMHOLE_CODEX_BIN"));
}
