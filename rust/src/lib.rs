//! Shared translation engine for the command line and desktop.
mod association;
mod office;
pub mod providers;
mod routing;
mod runner;
mod segment;

pub use office::{Coverage, Unit};
pub use runner::{Summary, translate, translate_with};
pub use segment::{Segment, batches, segment_text};

use anyhow::Result;
use clap::Parser;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// Translate Word, PowerPoint or Excel while preserving the original layout.
#[derive(Parser, Clone)]
#[command(name = "wormhole-rs", version)]
pub struct Options {
    /// Input .docx, .pptx or .xlsx file
    #[arg(required_unless_present = "gui")]
    pub input_file: Option<PathBuf>,
    /// Destination language name or ISO code
    #[arg(short = 't', long, required_unless_present = "gui")]
    pub target_language: Option<String>,
    /// Optional source language hint
    #[arg(short = 's', long)]
    pub source_language: Option<String>,
    /// Destination document. Defaults to INPUT_LANGUAGE.ext
    #[arg(short = 'o', long)]
    pub output: Option<PathBuf>,
    /// openai, legacy-openai, claude-code, codex, copilot or echo
    #[arg(short = 'p', long)]
    pub provider: Option<String>,
    /// Provider model or deployment override
    #[arg(short = 'm', long)]
    pub model: Option<String>,
    /// Approximate maximum characters per batch
    #[arg(short = 'b', long, default_value_t = 2000)]
    pub batch_guidance: usize,
    /// Replace an existing output, never the source
    #[arg(short = 'f', long)]
    pub force: bool,
    /// Disable prompts. Stop when the error threshold is reached
    #[arg(long)]
    pub non_interactive: bool,
    /// Show progress and stage timings
    #[arg(short = 'v', long)]
    pub verbose: bool,
    /// Log provider prompts and replies, including document text
    #[arg(long)]
    pub debug_provider: bool,
    /// Extra instructions for the translation prompt
    #[arg(short = 'i', long)]
    pub instructions: Option<String>,
    /// Configure and run translations on the desktop
    #[arg(long)]
    pub gui: bool,
}

impl Options {
    pub fn new(input: impl Into<PathBuf>, target: impl Into<String>) -> Self {
        Self {
            input_file: Some(input.into()),
            target_language: Some(target.into()),
            batch_guidance: 2000,
            source_language: None,
            output: None,
            provider: None,
            model: None,
            force: false,
            non_interactive: false,
            verbose: false,
            debug_provider: false,
            instructions: None,
            gui: false,
        }
    }
}

pub fn derive_output(input: &Path, language: &str) -> PathBuf {
    let code: String = language
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let mut name = input.file_stem().unwrap_or_default().to_owned();
    name.push("_");
    name.push(if code.is_empty() { "translated" } else { &code });
    if let Some(ext) = input.extension() {
        name.push(".");
        name.push(ext);
    }
    input.with_file_name(name)
}

pub(crate) fn expand(path: &Path) -> PathBuf {
    if let Ok(tail) = path.strip_prefix("~")
        && let Some(home) = std::env::home_dir()
    {
        return home.join(tail);
    }
    path.to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Continue,
    Retry,
    Abort,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    Preflight,
    RepeatedErrors,
}
#[derive(Debug)]
pub struct Aborted(pub &'static str);
impl std::fmt::Display for Aborted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Aborted {}

/// Methods execute on the job thread. A GUI implementation sends events to its event loop.
pub trait Interaction {
    fn info(&self, _message: &str) {}
    fn warn(&self, _message: &str) {}
    fn progress(&self, _done: usize, _total: usize) {}
    fn decide(&self, _question: Question, _message: &str) -> Decision {
        Decision::Abort
    }
    fn cancelled(&self) -> bool {
        false
    }
    fn check(&self) -> Result<()> {
        if self.cancelled() {
            return Err(Aborted("Translation cancelled.").into());
        }
        Ok(())
    }
    fn wait(&self, seconds: u64) -> Result<()> {
        for _ in 0..seconds * 20 {
            self.check()?;
            std::thread::sleep(Duration::from_millis(50));
        }
        self.check()
    }
}
