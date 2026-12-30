//! HTTP, agent and offline translation providers.
mod agent;
mod http;

use crate::{Aborted, Interaction, Options, Segment};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{collections::HashMap, env, path::Path, time::Duration};
use tokio::runtime::{Builder, Runtime};

pub type Translations = HashMap<String, String>;
pub trait Provider {
    fn name(&self) -> &str;
    fn model(&self) -> Option<&str> {
        None
    }
    fn translate(
        &mut self,
        segments: &[Segment],
        options: &Options,
        io: &dyn Interaction,
    ) -> Result<Translations>;
}

pub struct Echo;
impl Provider for Echo {
    fn name(&self) -> &str {
        "echo"
    }
    fn translate(
        &mut self,
        segments: &[Segment],
        _: &Options,
        _: &dyn Interaction,
    ) -> Result<Translations> {
        Ok(segments
            .iter()
            .map(|s| (s.id.clone(), s.text.clone()))
            .collect())
    }
}

#[derive(Default)]
pub struct Settings(HashMap<String, String>);
impl Settings {
    /// Explicit configuration for callers embedding Wormhole without dotenv discovery.
    pub fn from_pairs<'a>(values: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        Self(
            values
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
        )
    }
    pub fn load() -> Result<Self> {
        let explicit = env::var_os("WORMHOLE_ENV_FILE");
        let path = if let Some(file) = &explicit {
            Some(crate::expand(Path::new(file)))
        } else {
            env::current_dir()?
                .ancestors()
                .map(|dir| dir.join(".env"))
                .find(|f| f.is_file())
                .or_else(|| {
                    env::home_dir()
                        .map(|dir| dir.join(".config/wormhole-rs/env"))
                        .filter(|p| p.is_file())
                })
        };
        let mut settings = HashMap::new();
        if let Some(path) = path {
            let entries = dotenvy::from_path_iter(path)
                .map_err(|_| anyhow::anyhow!("Cannot open settings file"))?;
            for entry in entries {
                let (k, v) =
                    entry.map_err(|_| anyhow::anyhow!("Invalid setting in environment file"))?;
                // Do not allow an untrusted working directory to inject an executable
                // or redirect an inherited account credential to another endpoint.
                if explicit.is_none() && env::var_os(&k).is_none() && !v.is_empty() {
                    let executable = k.starts_with("WORMHOLE_") && k.ends_with("_BIN");
                    let redirect = (k == "OPENAI_BASE_URL"
                        && env::var_os("OPENAI_API_KEY").is_some())
                        || (k == "AZURE_OPENAI_ENDPOINT"
                            && env::var_os("AZURE_OPENAI_API_KEY").is_some());
                    if executable || redirect {
                        // Only the selected backend should raise this error. Echo needs no credentials.
                        settings.insert(format!("confirm:{k}"), String::new());
                    }
                }
                settings.insert(k, v);
            }
        }
        for (k, v) in env::vars_os() {
            if let (Ok(k), Ok(v)) = (k.into_string(), v.into_string())
                && ["OPENAI_", "AZURE_OPENAI_", "LLM_PROVIDER", "WORMHOLE_"]
                    .iter()
                    .any(|p| k.starts_with(p))
            {
                settings.insert(k, v);
            }
        }
        Ok(Self(settings))
    }
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .get(key)
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
    }
    fn confirm(&self, key: &str) -> Result<()> {
        ensure!(
            !self.0.contains_key(&format!("confirm:{key}")),
            "Export {key} or explicitly select a trusted settings file with WORMHOLE_ENV_FILE."
        );
        Ok(())
    }
    pub fn debug(&self) -> bool {
        ["WORMHOLE_PROVIDER_DEBUG", "WORMHOLE_DEBUG_PROVIDER"]
            .iter()
            .any(|k| {
                self.get(k).is_some_and(|s| {
                    matches!(
                        s.trim().to_ascii_lowercase().as_str(),
                        "1" | "yes" | "true" | "on"
                    )
                })
            })
    }
    pub fn default_provider(&self) -> &'static str {
        match classify(self.get("LLM_PROVIDER").unwrap_or("")) {
            Some(name @ ("claude-code" | "codex" | "copilot" | "echo" | "legacy-openai")) => name,
            _ => "openai",
        }
    }
}

pub fn classify(s: &str) -> Option<&'static str> {
    Some(
        match s.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "openai" | "gpt" | "default" => "openai",
            "legacy-openai" | "legacy" | "openai-legacy" => "legacy-openai",
            "claude-code" | "claude" => "claude-code",
            "codex" | "codex-cli" | "chatgpt" => "codex",
            "copilot" | "copilot-cli" | "github-copilot" => "copilot",
            "echo" | "noop" | "mock" => "echo",
            _ => return None,
        },
    )
}

pub fn build(opts: &Options, s: &Settings) -> Result<Box<dyn Provider>> {
    let name = match opts.provider.as_deref().filter(|n| !n.trim().is_empty()) {
        Some(value) => classify(value).context("Unknown translation provider")?,
        None => s.default_provider(),
    };
    let choice = opts.model.as_deref().filter(|m| !m.is_empty());
    let backend = match name {
        "echo" => return Ok(Box::new(Echo)),
        "openai" | "legacy-openai" => {
            Backend::Http(http::Http::new(s, choice, name == "legacy-openai")?)
        }
        _ => Backend::Agent(agent::Agent::new(name, s, choice)?),
    };
    Ok(Box::new(Remote {
        name,
        backend,
        debug: opts.debug_provider || s.debug(),
        runtime: Builder::new_current_thread().enable_all().build()?,
    }))
}

const PROMPT: &str = concat!(
    "You are a professional translator. Return only JSON. ",
    "Translate the provided text segments into the requested language. ",
    "Preserve formatting, placeholders, numbers, and markup. ",
    "Respond strictly with an object shaped as ",
    r#"{"translations": [{"id": "...", "translated": "..."}]}. "#,
    "Input may include tags such as <run id=\"…\">…</run>; keep tags and their ",
    "attributes exactly as provided, translate only the inner text, and you may ",
    "redistribute translated words across sequential runs as needed while ",
    "preserving tag order. ",
    "Do not add commentary. Do not wrap the JSON in markdown code fences."
);

enum Backend {
    Http(http::Http),
    Agent(agent::Agent),
}
struct Remote {
    name: &'static str,
    backend: Backend,
    debug: bool,
    runtime: Runtime,
}
impl Provider for Remote {
    fn name(&self) -> &str {
        self.name
    }
    fn model(&self) -> Option<&str> {
        match &self.backend {
            Backend::Http(h) => Some(&h.model),
            Backend::Agent(a) => a.model.as_deref(),
        }
    }
    fn translate(
        &mut self,
        segments: &[Segment],
        opts: &Options,
        io: &dyn Interaction,
    ) -> Result<Translations> {
        let mut system = PROMPT.to_string();
        if let Some(extra) = opts.instructions.as_deref().filter(|v| !v.is_empty()) {
            system.push_str("\n\nAdditional instructions:\n");
            system.push_str(extra);
        }
        let payload = json!({
            "target_language": opts.target_language,
            "source_language": opts.source_language,
            "segments": segments
        })
        .to_string();
        if self.debug {
            io.warn(&format!(
                "[wormhole][provider-debug] provider.request\n{system}\n{payload}"
            ))
        }
        io.check()?;
        let reply = self.runtime.block_on(async {
            let request = async {
                match &self.backend {
                    Backend::Http(http) => http.send(&system, &payload).await,
                    Backend::Agent(agent) => agent.send(&system, &payload).await,
                }
            };
            let cancellation = async {
                while !io.cancelled() {
                    tokio::time::sleep(Duration::from_millis(40)).await;
                }
            };
            tokio::select! {
                result = request => result,
                _ = cancellation => Err(Aborted("Translation cancelled during provider request.").into()),
            }
        })?;
        if self.debug {
            io.warn(&format!(
                "[wormhole][provider-debug] provider.response\n{reply}"
            ))
        }
        let mut entries = Vec::new();
        let data = reply
            .get("translations")
            .unwrap_or(&reply)
            .as_array()
            .context("Malformed response. Expected a translations list")?;
        for entry in data {
            let (Some(id), Some(text)) = (entry["id"].as_str(), entry["translated"].as_str())
            else {
                bail!("Malformed translation fields")
            };
            entries.push((id.to_owned(), text.to_owned()));
        }
        let answers =
            crate::association::associate(segments.iter().map(|s| s.id.as_str()), entries)?;
        Ok(segments
            .iter()
            .zip(answers)
            .filter_map(|(s, value)| value.map(|v| (s.id.clone(), v)))
            .collect())
    }
}
fn parse_reply(s: &str) -> Result<Value> {
    let s = s.trim();
    let s = if s.starts_with("```") {
        s.split_once('\n')
            .map_or(s, |(_, v)| v.trim_end_matches("```").trim())
    } else {
        s
    };
    serde_json::from_str(s).map_err(|_| anyhow::anyhow!("Provider returned invalid JSON"))
}
