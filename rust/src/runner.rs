use crate::{
    Aborted, Coverage, Decision, Interaction, Options, Question, Segment,
    association::associate,
    derive_output, expand,
    office::{self, Package},
    providers::{self, Provider, Settings},
    routing,
    segment::try_batches,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fmt, fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Debug)]
pub struct Summary {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub document_type: String,
    pub total_units: usize,
    pub translated_units: usize,
    pub skipped_units: usize,
    pub total_segments: usize,
    pub total_batches: usize,
    pub total_errors: usize,
    pub provider_name: String,
    pub model: Option<String>,
    pub source_language: Option<String>,
    pub target_language: String,
    pub elapsed_seconds: f64,
    pub error_messages: Vec<String>,
    pub coverage: Coverage,
    pub attempts: usize,
}
impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Translation complete.")?;
        writeln!(f, "Input file: {}", self.input_path.display())?;
        writeln!(f, "Output file: {}", self.output_path.display())?;
        writeln!(f, "Document type: {}", self.document_type)?;
        writeln!(
            f,
            "Text units: {} translated / {} total ({} skipped)",
            self.translated_units, self.total_units, self.skipped_units
        )?;
        writeln!(
            f,
            "Eligible locations: {} | Protected locations: {}",
            self.coverage.eligible_locations,
            self.coverage.protected.len()
        )?;
        writeln!(
            f,
            "Segments: {} in {} batches",
            self.total_segments, self.total_batches
        )?;
        writeln!(f, "Provider attempts: {}", self.attempts)?;
        writeln!(
            f,
            "Provider: {} {}",
            self.provider_name,
            self.model.as_deref().unwrap_or("")
        )?;
        if let Some(source) = &self.source_language {
            writeln!(f, "Source language: {source}")?;
        }
        writeln!(f, "Target language: {}", self.target_language)?;
        writeln!(f, "Elapsed time: {:.2} seconds", self.elapsed_seconds)?;
        if self.total_units == 0 {
            writeln!(
                f,
                "No eligible text found. No translation requests were made."
            )?
        }
        if !self.coverage.unsupported.is_empty() {
            writeln!(f, "Unsupported content detected (full count unknown).")?
        }
        for (prefix, items) in [
            ("Protected", &self.coverage.protected),
            ("Unsupported", &self.coverage.unsupported),
            ("Review", &self.coverage.warnings),
            ("Error", &self.error_messages),
        ] {
            for msg in items.iter().take(30) {
                writeln!(f, "{prefix}: {msg}")?
            }
            if items.len() > 30 {
                writeln!(f, "{} more {prefix} entries", items.len() - 30)?
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Translation,
    Reinsertion,
}
#[derive(Default)]
struct Policy {
    last: Option<Category>,
    consecutive: usize,
    errors: Vec<String>,
    attempts: usize,
}
impl Policy {
    fn success(&mut self) {
        self.consecutive = 0;
        self.last = None;
    }
    fn error(
        &mut self,
        category: Category,
        msg: String,
        opts: &Options,
        io: &dyn Interaction,
    ) -> Result<Decision> {
        self.consecutive = if self.last == Some(category) {
            self.consecutive + 1
        } else {
            1
        };
        self.last = Some(category);
        io.warn(&msg);
        self.errors.push(msg);
        if self.consecutive < 3 && self.errors.len() < 10 {
            return Ok(Decision::Continue);
        }
        if opts.non_interactive {
            return Err(Aborted(
                "Error threshold reached in non-interactive mode. Stopping safely.",
            )
            .into());
        }
        match io.decide(
            Question::RepeatedErrors,
            "Repeated errors. Continue skips this item. Retry attempts it again.",
        ) {
            Decision::Abort => Err(Aborted("Translation aborted.").into()),
            d => Ok(d),
        }
    }

    fn request(
        &mut self,
        idx: usize,
        segments: &[Segment],
        provider: &mut dyn Provider,
        opts: &Options,
        io: &dyn Interaction,
    ) -> Result<Vec<Option<String>>> {
        let mut attempt = 0;
        loop {
            io.check()?;
            self.attempts += 1;
            let response = provider
                .translate(segments, opts, io)
                .and_then(|map| associate(segments.iter().map(|s| s.id.as_str()), map));
            io.check()?;
            match response {
                Ok(map) => return Ok(map),
                Err(e) if e.is::<Aborted>() => return Err(e),
                Err(e) if attempt < 3 => {
                    let wait = [1, 4, 9][attempt];
                    attempt += 1;
                    io.warn(&format!(
                        "Batch {idx} failed ({e}). Retry {attempt}/3 in {wait}s."
                    ));
                    io.wait(wait)?;
                }
                Err(e) => {
                    let action = self.error(
                        Category::Translation,
                        format!("Batch {idx} failed after four attempts ({e})."),
                        opts,
                        io,
                    )?;
                    if action == Decision::Retry {
                        attempt = 0
                    } else {
                        return Ok(vec![None; segments.len()]);
                    }
                }
            }
        }
    }

    fn batch(
        &mut self,
        idx: usize,
        batch: &[Segment],
        provider: &mut dyn Provider,
        opts: &Options,
        io: &dyn Interaction,
        buffers: &mut [Vec<Option<Vec<u8>>>],
    ) -> Result<()> {
        let previous = self.errors.len();
        let answers = self.request(idx, batch, provider, opts, io)?;
        let failed = self.errors.len() > previous;
        ensure!(answers.len() == batch.len(), "Incomplete routing plan");
        for (seg, first) in batch.iter().zip(answers) {
            io.check()?;
            let mut retry = None;
            if !failed && first.is_none() {
                let decision = self.error(
                    Category::Translation,
                    format!("Translation missing for {}.", seg.id),
                    opts,
                    io,
                )?;
                if decision == Decision::Retry {
                    retry = self
                        .request(idx, std::slice::from_ref(seg), provider, opts, io)?
                        .pop()
                        .flatten();
                }
            }
            // Each occurrence is committed once, after any retry, in request order.
            buffers
                .get_mut(seg.unit)
                .context("Unknown segment owner")?
                .push(routing::settle(first, retry).map(String::into_bytes));
        }
        if previous == self.errors.len() {
            self.success()
        }
        Ok(())
    }
}

fn paths(opts: &Options) -> Result<(PathBuf, PathBuf, String)> {
    let source = expand(opts.input_file.as_deref().context("Select a document")?);
    let language = opts
        .target_language
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .context("Enter a target language")?;
    let input = source
        .canonicalize()
        .context("Input file not found. Select a readable Office document.")?;
    ensure!(input.is_file(), "Input path must be a file");
    let ext = |p: &Path| {
        p.extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let kind = ext(&input);
    ensure!(
        matches!(kind.as_str(), "docx" | "pptx" | "xlsx"),
        "Unsupported document. Choose .docx, .pptx or .xlsx."
    );
    let output = opts
        .output
        .as_deref()
        .map(expand)
        .unwrap_or_else(|| derive_output(&input, language));
    let output = std::path::absolute(output)?;
    ensure!(
        ext(&output) == kind,
        "Use the input document's extension for the output"
    );
    if output.is_symlink() {
        bail!("Refusing a symbolic link as output")
    }
    if output.try_exists()? {
        ensure!(output.is_file(), "Output path is not a file");
        ensure!(
            !same_file::is_same_file(&input, &output)?,
            "Refusing to overwrite the source file"
        );
        ensure!(
            opts.force,
            "Output file already exists. Choose another filename or use --force."
        );
    }
    Ok((input, output, kind))
}

pub fn translate(opts: &Options, io: &dyn Interaction) -> Result<Summary> {
    run(opts, io, None)
}

pub fn translate_with(
    opts: &Options,
    io: &dyn Interaction,
    provider: &mut dyn Provider,
) -> Result<Summary> {
    run(opts, io, Some(provider))
}

fn run(opts: &Options, io: &dyn Interaction, custom: Option<&mut dyn Provider>) -> Result<Summary> {
    let start = Instant::now();
    let mut previous = start;
    let mut stage = |label: &str| {
        if opts.verbose {
            io.info(&format!(
                "{label}: {:.2} ms",
                previous.elapsed().as_secs_f64() * 1000.
            ));
        }
        previous = Instant::now();
    };
    io.check()?;
    let (input, output, format) = paths(opts)?;
    let package = Package::open(fs::File::open(&input)?, &format, io)?;
    stage("Loading and validation");
    let mut plan = office::extract(&package, &format, io)?;
    stage("Extraction");
    let coverage = &plan.coverage;
    for msg in coverage.unsupported.iter().chain(&coverage.warnings) {
        io.warn(msg)
    }
    if !coverage.protected.is_empty() {
        io.warn(&format!(
            "{} protected locations will be left unchanged.",
            coverage.protected.len()
        ));
    }
    let needs_review = !coverage.unsupported.is_empty()
        || !coverage.warnings.is_empty()
        || !coverage.protected.is_empty();
    if format == "xlsx" && !opts.non_interactive && needs_review {
        let prompt = "This workbook has protected or unsupported content. Check validation rules and recalculated values after translation. Continue?";
        if io.decide(Question::Preflight, prompt) == Decision::Abort {
            return Err(Aborted("Workbook translation cancelled before provider requests.").into());
        }
    }
    let groups = try_batches(plan.units(), opts.batch_guidance)?;
    let total_segments = groups.iter().map(Vec::len).sum();
    let total_units = plan.units().len();
    stage("Segmentation");
    if opts.verbose {
        io.info(&format!(
            "Prepared {total_units} text units, {total_segments} segments, {} batches.",
            groups.len()
        ));
    }
    let mut built;
    let mut offline = providers::Echo;
    let provider: &mut dyn Provider = if let Some(p) = custom {
        p
    } else if groups.is_empty()
        || opts.provider.as_deref().and_then(providers::classify) == Some("echo")
    {
        &mut offline
    } else {
        built = providers::build(opts, &Settings::load()?)?;
        &mut *built
    };
    let parent = output.parent().context("Missing output directory")?;
    fs::create_dir_all(parent)?;
    // Detect permissions issues before the first billable attempt.
    drop(tempfile::NamedTempFile::new_in(parent).context("Cannot write to the output directory")?);
    let mut buffers = vec![Vec::new(); total_units];
    let mut policy = Policy::default();
    io.progress(0, groups.len());
    for (i, batch) in groups.iter().enumerate() {
        policy.batch(i + 1, batch, provider, opts, io, &mut buffers)?;
        if opts.verbose {
            io.info(&format!(
                "Processed batch {} ({} segments)",
                i + 1,
                batch.len()
            ));
        }
        io.progress(i + 1, groups.len());
    }
    stage("Provider and retries");
    for (i, buffer) in buffers.into_iter().enumerate() {
        io.check()?;
        ensure!(!buffer.is_empty(), "Missing unit segments");
        let Some(bytes) = routing::assemble(&buffer) else {
            continue;
        };
        let text = String::from_utf8(bytes)?;
        let mut retried = false;
        loop {
            match plan.insert(i, &text) {
                Ok(()) => {
                    policy.success();
                    break;
                }
                Err(e) => {
                    let msg = format!("Could not reinsert {} ({e}).", plan.units()[i].location);
                    if policy.error(Category::Reinsertion, msg, opts, io)? != Decision::Retry
                        || retried
                    {
                        break;
                    }
                    retried = true;
                }
            }
        }
    }
    let (changes, accepted, coverage) = plan.finish(io)?;
    let (translated, skipped) = routing::tally(&accepted);
    stage("Reinsertion");
    io.info("Saving and verifying the document…");
    package.save(&output, &format, opts.force, changes, io)?;
    stage("Saving and verification");
    Ok(Summary {
        input_path: input,
        output_path: output,
        document_type: format,
        total_units,
        translated_units: translated,
        skipped_units: skipped,
        total_segments,
        total_batches: groups.len(),
        total_errors: policy.errors.len(),
        error_messages: policy.errors,
        attempts: policy.attempts,
        provider_name: if groups.is_empty() {
            "unused".into()
        } else {
            provider.name().into()
        },
        model: provider
            .model()
            .map(str::to_owned)
            .or_else(|| opts.model.clone()),
        target_language: opts.target_language.clone().unwrap_or_default(),
        source_language: opts.source_language.clone(),
        elapsed_seconds: start.elapsed().as_secs_f64(),
        coverage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Quiet;
    impl Interaction for Quiet {}
    #[test]
    fn success_and_category_changes_reset_streak_but_total_remains() {
        let mut opts = Options::new("x.docx", "es");
        opts.non_interactive = true;
        let mut p = Policy::default();
        for i in 0..9 {
            p.error(
                if i % 2 == 0 {
                    Category::Translation
                } else {
                    Category::Reinsertion
                },
                "issue".into(),
                &opts,
                &Quiet,
            )
            .unwrap();
            assert_eq!(p.consecutive, 1);
            if i == 4 {
                p.success();
                assert_eq!(p.consecutive, 0)
            }
        }
        p.success();
        assert!(
            p.error(Category::Translation, "tenth".into(), &opts, &Quiet)
                .unwrap_err()
                .is::<Aborted>()
        );
    }
}
