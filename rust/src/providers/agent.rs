use super::{Settings, parse_reply};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncWriteExt, process::Command};

pub struct Agent {
    name: &'static str,
    program: PathBuf,
    timeout: Duration,
    pub model: Option<String>,
}
fn executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        true
    }
}
fn locate(name: &str, configured: Option<&str>) -> Option<PathBuf> {
    let path = crate::expand(Path::new(configured.unwrap_or(name)));
    let mut dirs = env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect::<Vec<_>>();
    if configured.is_none() {
        if let Some(home) = env::home_dir() {
            dirs.extend([".local/bin", ".claude/local", ".npm-global/bin"].map(|p| home.join(p)));
            if let Ok(versions) = fs::read_dir(home.join(".nvm/versions/node")) {
                let mut bins = versions
                    .flatten()
                    .map(|d| d.path().join("bin"))
                    .collect::<Vec<_>>();
                bins.sort();
                dirs.extend(bins.into_iter().rev());
            }
        }
        dirs.extend([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ]);
        if let Some(app) = env::var_os("APPDATA") {
            dirs.push(PathBuf::from(app).join("npm"))
        }
    }
    if path.components().count() > 1 {
        dirs = vec![env::current_dir().ok()?];
    }
    for dir in dirs {
        let full = dir.join(&path);
        for ext in if cfg!(windows) {
            &["exe", "cmd", "bat", ""][..]
        } else {
            &[""][..]
        } {
            let file = if ext.is_empty() || full.extension().is_some() {
                full.clone()
            } else {
                full.with_extension(ext)
            };
            if executable(&file) {
                return std::path::absolute(file).ok();
            }
        }
    }
    None
}

// Agent CLIs may spawn helper processes. Terminate the isolated group if the
// request future is dropped by cancellation or timeout.
struct ChildGuard(Option<u32>);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            #[cfg(unix)]
            // SAFETY: this is our child's process group created with process_group(0).
            unsafe {
                libc::kill(-(id as i32), libc::SIGKILL);
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let _ = std::process::Command::new("taskkill")
                    .creation_flags(0x08000000)
                    .args(["/T", "/F", "/PID", &id.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
    }
}

impl Agent {
    pub fn new(
        name: &'static str,
        settings: &Settings,
        override_model: Option<&str>,
    ) -> Result<Self> {
        let bin = if name == "claude-code" {
            "claude"
        } else {
            name
        };
        let prefix = format!("WORMHOLE_{}", bin.to_ascii_uppercase());
        let key = format!("{prefix}_BIN");
        settings.confirm(&key)?;
        let program = locate(bin, settings.get(&key)).with_context(|| {
            format!("Cannot find {bin}. Install and sign in or set {key} to the executable path.")
        })?;
        let model = override_model
            .or_else(|| settings.get(&format!("{prefix}_MODEL")))
            .map(str::to_owned);
        let seconds = settings
            .get("WORMHOLE_AGENT_TIMEOUT")
            .unwrap_or("300")
            .parse::<u32>()
            .context("WORMHOLE_AGENT_TIMEOUT must be a positive whole number of seconds")?;
        ensure!(seconds > 0, "WORMHOLE_AGENT_TIMEOUT must be positive");
        Ok(Self {
            name,
            program,
            timeout: Duration::from_secs(seconds.into()),
            model,
        })
    }

    pub async fn send(&self, system: &str, payload: &str) -> Result<Value> {
        let tmp = tempfile::Builder::new()
            .prefix("wormhole-rs-agent-")
            .tempdir()?;
        let dir = tmp.path();
        let reply = dir.join("reply.txt");
        let mut cmd = Command::new(&self.program);
        let search = env::var_os("PATH").unwrap_or_default();
        let path = std::iter::once(self.program.parent().unwrap().to_owned())
            .chain(env::split_paths(&search));
        cmd.env("PATH", env::join_paths(path)?)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        // Keep account credentials out of unrelated agent processes.
        for key in [
            "OPENAI_API_KEY",
            "AZURE_OPENAI_API_KEY",
            "CODEX_API_KEY",
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
        ] {
            cmd.env_remove(key);
        }
        #[cfg(unix)]
        cmd.process_group(0);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let mut stdin = format!("{system}\n\nInput:\n{payload}\n");
        match self.name {
            "claude-code" => {
                let file = dir.join("system-prompt.txt");
                fs::write(&file, system)?;
                cmd.args(["--print", "--output-format", "json", "--system-prompt-file"])
                    .arg(file)
                    .args([
                        "--tools",
                        "",
                        "--setting-sources",
                        "",
                        "--strict-mcp-config",
                        "--disable-slash-commands",
                        "--no-session-persistence",
                    ]);
                stdin = payload.to_owned();
            }
            "codex" => {
                let schema = dir.join("schema.json");
                fs::write(&schema,json!({"type":"object","properties":{"translations":{"type":"array","items":{
                    "type":"object","properties":{"id":{"type":"string"},"translated":{"type":"string"}},
                    "required":["id","translated"],"additionalProperties":false}}},
                    "required":["translations"],"additionalProperties":false}).to_string())?;
                cmd.args([
                    "exec",
                    "--skip-git-repo-check",
                    "--ephemeral",
                    "--ignore-user-config",
                    "--ignore-rules",
                    "--sandbox",
                    "read-only",
                    "--color",
                    "never",
                    "--output-schema",
                ])
                .arg(schema)
                .arg("--output-last-message")
                .arg(&reply);
            }
            _ => {
                cmd.args([
                    "--output-format",
                    "json",
                    "--stream",
                    "off",
                    "--no-custom-instructions",
                    "--disable-builtin-mcps",
                    "--no-ask-user",
                    "--no-color",
                ]);
            }
        }
        if let Some(model) = &self.model {
            cmd.arg("--model").arg(model);
        }
        if self.name == "codex" {
            cmd.arg("-");
        }
        let mut child = cmd.spawn().context("Cannot start agent CLI")?;
        let mut guard = ChildGuard(child.id());
        let mut pipe = child.stdin.take().context("No agent stdin")?;
        let output = tokio::time::timeout(self.timeout, async move {
            let send = async move {
                let _ = pipe.write_all(stdin.as_bytes()).await;
                drop(pipe);
            };
            tokio::join!(send, child.wait_with_output()).1
        })
        .await
        .context("Agent timed out. Check WORMHOLE_AGENT_TIMEOUT")??;
        guard.0 = None;
        ensure!(
            output.status.success(),
            "{} failed ({}). Check CLI installation and sign-in.",
            self.name,
            output.status
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let raw = match self.name {
            "claude-code" => {
                let env = parse_reply(&stdout)?;
                ensure!(
                    env["is_error"] != true,
                    "Claude Code reported an error. Check sign-in."
                );
                env["result"]
                    .as_str()
                    .context("Missing Claude result")?
                    .to_owned()
            }
            "codex" if reply.is_file() => fs::read_to_string(reply)?,
            "copilot" => stdout
                .lines()
                .rev()
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .filter(|v| v["type"] == "assistant.message")
                .find_map(|v| {
                    v["data"]["content"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_owned)
                })
                .context("No Copilot assistant message")?,
            _ => stdout.into_owned(),
        };
        if let Ok(v) = parse_reply(&raw) {
            return Ok(v);
        }
        if let (Some(a), Some(b)) = (raw.find('{'), raw.rfind('}'))
            && a < b
        {
            return parse_reply(&raw[a..=b]);
        }
        anyhow::bail!("Agent returned no usable translation")
    }
}
