//! Native mock executable compiled by tests/agents.rs. Never starts another program.
use std::{
    env, fs,
    io::{self, Read},
    time::Duration,
};
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let get =
        |key: &str| args[args.iter().position(|v| v == key).expect("missing option") + 1].as_str();
    let has = |key: &str| args.iter().any(|v| v == key);
    assert!(
        !args
            .iter()
            .any(|v| v.contains("SRCHello") || v.contains("professional translator"))
    );
    for key in [
        "OPENAI_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "ANTHROPIC_API_KEY",
        "CODEX_API_KEY",
        "AZURE_OPENAI_API_KEY",
    ] {
        assert!(env::var_os(key).is_none());
    }
    let mut payload = String::new();
    io::stdin().read_to_string(&mut payload).unwrap();
    assert!(payload.contains("SRCHello"));
    let mode = get("--model");
    let dir = env::current_dir().unwrap();
    assert!(
        dir.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("wormhole-rs-agent-")
    );
    fs::write(
        env::current_exe().unwrap().with_extension("location"),
        dir.to_string_lossy().as_bytes(),
    )
    .unwrap();
    match mode {
        "slow" => std::thread::sleep(Duration::from_secs(30)),
        "failure" => {
            eprintln!("secret diagnostic");
            std::process::exit(1)
        }
        "test-model" => {}
        _ => panic!("wrong model"),
    }
    if has("--print") {
        assert_eq!(get("--tools"), "");
        assert!(
            has("--no-session-persistence")
                && has("--strict-mcp-config")
                && has("--disable-slash-commands")
        );
        assert!(
            fs::read_to_string(get("--system-prompt-file"))
                .unwrap()
                .contains("professional translator")
        );
        println!(
            "{}",
            r#"{"is_error":false,"result":"{\"translations\":[{\"id\":\"x\",\"translated\":\"Hola\"}]}"}"#
        );
    } else if has("exec") {
        assert!(
            payload.contains("professional translator")
                && has("--ephemeral")
                && has("--ignore-rules")
        );
        assert_eq!(get("--sandbox"), "read-only");
        assert_eq!(args.last().unwrap(), "-");
        assert!(
            fs::read_to_string(get("--output-schema"))
                .unwrap()
                .contains("translations")
        );
        fs::write(
            get("--output-last-message"),
            r#"{"translations":[{"id":"x","translated":"Hola"}]}"#,
        )
        .unwrap();
    } else {
        assert!(
            payload.contains("professional translator")
                && has("--no-ask-user")
                && has("--disable-builtin-mcps")
        );
        println!(
            "{}",
            r#"{"type":"assistant.message","data":{"content":"ignore"}}
{"type":"assistant.message","data":{"content":"{\"translations\":[{\"id\":\"x\",\"translated\":\"Hola\"}]}"}}
{"type":"assistant.message","data":{"content":""}}"#
        );
    }
}
