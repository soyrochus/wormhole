mod support;
use serde_json::{Value, json};
use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use support::*;
use tempfile::tempdir;
use tiny_http::{Response, Server};
use wormhole_rs::{
    providers::{Settings, build},
    *,
};

const SECRET: &str = "test-key-never-log-this";
fn roundtrip(alias: &str, azure: bool, model: Option<&str>, debug: Option<&str>) -> Value {
    let dir = tempdir().unwrap();
    let src = simple(dir.path());
    let server = Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.server_addr());
    let legacy = alias.contains("legacy");
    let handle = thread::spawn(move || {
        let mut req = server
            .recv_timeout(Duration::from_secs(8))
            .unwrap()
            .expect("expected request");
        let expected = match (azure, legacy) {
            (false, false) => "/v1/responses",
            (false, true) => "/v1/chat/completions",
            (true, false) => "/openai/responses?api-version=test",
            (true, true) => "/openai/deployments/gpt-6-luna/chat/completions?api-version=test",
        };
        assert_eq!(req.url(), expected);
        let auth = if azure { "api-key" } else { "Authorization" };
        let expected_key = if azure {
            SECRET.to_string()
        } else {
            format!("Bearer {SECRET}")
        };
        assert!(
            req.headers()
                .iter()
                .any(|h| h.field.equiv(auth) && h.value.as_str() == expected_key)
        );
        let body: Value = serde_json::from_reader(req.as_reader()).unwrap();
        let data =
            json!({"translations":[{"id":"body.p0.r0#seg0","translated":"Hola <hola> & sí"}]});
        let reply = match (azure, legacy) {
            (true, false) => json!({"output":[{"content":[{"json":data}]}]}),
            (false, false) => {
                json!({"output":[{"content":[{"type":"output_text","text":format!("\x60\x60\x60json\n{data}\n\x60\x60\x60")}]}]})
            }
            (true, true) => {
                json!({"choices":[{"message":{"content":[{"type":"text","text":data.to_string()}]}}]})
            }
            (false, true) => json!({"choices":[{"message":{"content":data.to_string()}}]}),
        };
        req.respond(Response::from_string(reply.to_string()))
            .unwrap();
        body
    });
    let mut cmd = cli(dir.path());
    cmd.env("OPENAI_BASE_URL", format!("{base}/v1"))
        .env("OPENAI_API_KEY", SECRET)
        .arg(src)
        .args([
            "-p",
            alias,
            "-s",
            "en",
            "-t",
            "es",
            "-i",
            "Keep terms",
            "--non-interactive",
        ]);
    if let Some(model) = model {
        fs::write(
            dir.path().join(".env"),
            "OPENAI_MODEL=file\nOPENAI_API_KEY=wrong\n",
        )
        .unwrap();
        if model != "file" {
            cmd.env("OPENAI_MODEL", "environment");
        }
        if model == "override" {
            cmd.args(["-m", "override"]);
        }
    }
    if let Some(key) = debug {
        cmd.env(key, "yes");
    }
    if azure {
        cmd.env("LLM_PROVIDER", "azure_open_ai")
            .env("AZURE_OPENAI_API_KEY", SECRET)
            .env("AZURE_OPENAI_API_VERSION", "test")
            .env("AZURE_OPENAI_DEPLOYMENT_NAME", "gpt-6-luna")
            .env("AZURE_OPENAI_ENDPOINT", base);
    }
    let out = cmd.output().unwrap();
    let logs = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{logs}");
    assert!(!logs.contains(SECRET));
    assert_eq!(logs.contains("SRCHello"), debug.is_some());
    assert!(
        xml(&dir.path().join("simple_es.docx"), "word/document.xml")
            .contains("Hola &lt;hola&gt; &amp; sí")
    );
    let body = handle.join().unwrap();
    let (system, user) = if legacy {
        (
            &body["messages"][0]["content"],
            &body["messages"][1]["content"],
        )
    } else {
        (
            &body["input"][0]["content"][0]["text"],
            &body["input"][1]["content"][0]["text"],
        )
    };
    assert!(
        system
            .as_str()
            .unwrap()
            .ends_with("Additional instructions:\nKeep terms")
    );
    let payload: Value = serde_json::from_str(user.as_str().unwrap()).unwrap();
    assert_eq!(
        payload,
        json!({"segments":[{"id":"body.p0.r0#seg0","text":"SRCHello"}],"source_language":"en","target_language":"es"})
    );
    body
}

#[test]
fn responses_and_legacy_luna() {
    let body = roundtrip("gpt", false, None, None);
    assert_eq!(body["model"], "gpt-6-luna");
    assert_eq!(body["reasoning"]["effort"], "none");
    let legacy = roundtrip(
        "legacy_openai",
        false,
        None,
        Some("WORMHOLE_PROVIDER_DEBUG"),
    );
    assert_eq!(legacy["temperature"], 0);
    assert_eq!(legacy["reasoning_effort"], "none");
}
#[test]
fn azure_deployments_are_opaque() {
    for alias in ["openai", "openai-legacy"] {
        let body = roundtrip(alias, true, None, None);
        assert!(body.get("reasoning").is_none() && body.get("reasoning_effort").is_none());
    }
}
#[test]
fn model_precedence_and_debug_alias() {
    for model in ["file", "environment", "override"] {
        let body = roundtrip(
            "default",
            false,
            Some(model),
            Some("WORMHOLE_DEBUG_PROVIDER"),
        );
        assert_eq!(body["model"], model);
        assert!(body.get("reasoning").is_none());
    }
}

struct Quiet;
impl Interaction for Quiet {}
fn request(base: String, io: &dyn Interaction) -> anyhow::Result<providers::Translations> {
    let settings = Settings::from_pairs([("OPENAI_API_KEY", SECRET), ("OPENAI_BASE_URL", &base)]);
    let opts = Options::new("x.docx", "es");
    build(&opts, &settings)?.translate(
        &[Segment {
            id: "x".into(),
            text: "example".into(),
            unit: 0,
        }],
        &opts,
        io,
    )
}
#[test]
fn malformed_duplicate_and_unexpected_ids() {
    for payload in [
        json!("invalid JSON"),
        json!([{"id":"unknown","translated":"x"}]),
        json!([{"id":"x","translated":7}]),
        json!([{"id":"x","translated":"valid"},{"id":"x"}]),
        json!([{"id":"x","translated":"a"},{"id":"x","translated":"b"}]),
    ] {
        let server = Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.server_addr());
        let handle = thread::spawn(move || {
            let req = server
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap();
            req.respond(Response::from_string(
                json!({"output_text":payload.to_string()}).to_string(),
            ))
            .unwrap();
        });
        assert!(request(base, &Quiet).is_err());
        handle.join().unwrap();
    }
}
#[test]
fn cancellation_interrupts_a_pending_http_request() {
    struct Stop(AtomicBool);
    impl Interaction for Stop {
        fn cancelled(&self) -> bool {
            self.0.load(Ordering::Acquire)
        }
    }
    let stop = Stop(false.into());
    let server = Server::http("127.0.0.1:0").unwrap();
    let t0 = Instant::now();
    thread::scope(|s| {
        s.spawn(|| {
            let _req = server
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap();
            stop.0.store(true, Ordering::Release);
            thread::sleep(Duration::from_millis(150));
        });
        let result = request(format!("http://{}", server.server_addr()), &stop);
        assert!(result.unwrap_err().is::<Aborted>());
    });
    assert!(t0.elapsed() < Duration::from_secs(3));
}

#[test]
fn no_credentials_or_unknown_config_does_not_contact_services() {
    let opts = Options::new("abc.docx", "fr");
    assert!(build(&opts, &Settings::default()).is_err());
    assert!(
        build(
            &opts,
            &Settings::from_pairs([("LLM_PROVIDER", "azure-openai")])
        )
        .is_err()
    );
}

#[test]
fn authentication_failure_has_one_transport_attempt_and_no_sensitive_body() {
    let server = Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.server_addr());
    let worker = thread::spawn(move || {
        let req = server
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        req.respond(
            Response::from_string(format!("private diagnostic {SECRET}")).with_status_code(401),
        )
        .unwrap();
        assert!(
            server
                .recv_timeout(Duration::from_millis(100))
                .unwrap()
                .is_none()
        );
    });
    let err = request(base, &Quiet).unwrap_err().to_string();
    worker.join().unwrap();
    assert!(err.contains("401"));
    assert!(!err.contains(SECRET) && !err.contains("private diagnostic"));
}

#[test]
fn discovered_file_cannot_select_an_executable_or_redirect_an_inherited_key() {
    let dir = tempdir().unwrap();
    let input = simple(dir.path());
    fs::write(
        dir.path().join(".env"),
        "OPENAI_BASE_URL=http://127.0.0.1:1/v1\nWORMHOLE_CODEX_BIN=missing-test-command\n",
    )
    .unwrap();
    for (name, setting) in [
        ("openai", "OPENAI_BASE_URL"),
        ("codex", "WORMHOLE_CODEX_BIN"),
    ] {
        let out = cli(dir.path())
            .env_remove("WORMHOLE_CODEX_BIN")
            .env_remove("OPENAI_BASE_URL")
            .env("OPENAI_API_KEY", SECRET)
            .arg(&input)
            .args(["-p", name, "-t", "es", "--non-interactive"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(setting) && err.contains("WORMHOLE_ENV_FILE"));
        assert!(!err.contains(SECRET));
    }
    assert!(!dir.path().join("simple_es.docx").exists());
}
