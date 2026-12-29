# Wormhole proposal for parallel Python and Rust applications

**Confirmed scope · Keep the legacy Python application unchanged. Build a complete, independent Rust application alongside it in this repository.**

**Revision 3 · 28 December 2026 · Implementation details open for human review**

Users keep their existing Python commands, desktop launchers and automation. They can explicitly choose Wormhole Rust for the same workflows. The Rust application must run without an installed or bundled Python interpreter.

**Replacing Python is deferred.** Releasing the Rust application, matching features or meeting performance goals will not change the default, deprecate the Python application or remove any Python files. Any such change requires a separate proposal and an explicit future decision.

[Python baseline at `ff747d7`](https://github.com/soyrochus/wormhole/tree/ff747d71e408ef4371e31df602dfa8f77808ed62) · [Technical specification](TECHSPEC.md) · [Excel scope](specs/SPEC-2026-11-12-01-Excel-Support.md)

**Review guide.** Start with the [open decisions](#1-scope-and-review-decisions), then review the [Rust architecture](#2-target-architecture), [format requirements](#4-office-document-fidelity), [milestones](#6-rust-development-milestones) and [release checklist](#7-rust-release-and-coexistence-checks).

## 1. Scope and review decisions

**One repository, two applications.** Leave `wormhole/`, the root Python project files, tests, dependencies, lockfiles, scripts, documentation and release process in place. All implementation work below applies to Rust. Use the existing Python behavior as a reference and document any intended differences. Do not move the legacy application into a subdirectory or require Python users to install Rust.

**Proposed layout and commands.** Keep Rust source, tests, fixtures, build metadata, packaging and documentation under a new `rust/` directory. The proposed executable name is `wormhole-rs`. This keeps the current `wormhole` name and its shortcuts available to Python users.

| Workflow | Legacy Python, unchanged | New Rust application, opt-in |
|---|---|---|
| Translate a document | `./wormhole.sh input.docx -t es` | `wormhole-rs input.docx -t es` |
| Open the desktop | `./wormhole.sh --gui` | `wormhole-rs --gui` |
| Run offline tests from the repository root | `python -B -m unittest discover -s tests -v` | `cargo test --manifest-path rust/Cargo.toml --locked` |

Keep the original Python imports and `python -m wormhole` available. Give Rust its own library API. Installing one application must never redirect the other's commands or change file associations. Users choose which application to launch. Neither application should run the other automatically.

**Rust dependencies.** Users who select Claude Code, Codex or GitHub Copilot still need the corresponding signed-in CLI. Standard HTTP providers and the offline test provider must work independently of those programs. Keep the existing Python provider configuration and launch settings, including `UV_SYNC` and `UV_ARGS`, untouched.

| ID | Review topic | Proposed direction | Status or reviewer amendment |
|---|---|---|---|
| W1 | Completion report | Distinguish unsupported content, protected locations and failed translations in the CLI and GUI. | Open |
| W2 | Additional Word and PowerPoint content | Include hyperlinks, nested tables, header variants and grouped slide text. Initially flag unsupported charts and fields. | Open |
| W3 | Formula and validation dependencies | Protect confirmed dependencies and flag uncertain ones. Review unattended behavior before enabling exclusions. | Open |
| W4 | Risk of workbook content loss | Warn before translation and offer a stop option. Preserve or exclude mixed-format cells until safe editing is available. | Open |
| W5 | Application scope | Keep Python unchanged and build a full Rust application in this repository. The Rust package has no Python runtime dependency. | Confirmed |
| W6 | Concurrent requests | Keep sequential execution as the default. Evaluate bounded concurrency separately after parity. | Open |
| W7 | Desktop toolkit | Prototype a Rust desktop UI with native file dialogs. Check keyboard navigation, accessibility and packaging on all three platforms before choosing the toolkit. | Open |
| W8 | Process exit codes | Make every native launcher return the CLI's actual status. Document the difference from Python without changing legacy exit codes. | Open |
| W9 | Future substitution | Whether Rust will ever replace Python, take over its commands or become the default is outside this plan. Both applications remain available. | Deferred |

## 2. Target architecture

Use `rust/Cargo.toml` and `rust/Cargo.lock` for the Rust project. A shared Rust library powers the `wormhole-rs` CLI and desktop. Keep the CLI usable on a headless machine. The module names and crate choices below are proposals.

| Python reference | Independent Rust implementation | Required behavior |
|---|---|---|
| [Entry point](wormhole/__main__.py) and [CLI](wormhole/cli.py) | `main`, `cli` and `config`, with `clap` and a dotenv reader | Parse arguments, resolve configuration, validate paths, dispatch CLI or GUI and return exit status. |
| [Tkinter UI](wormhole/gui.py) and [interaction](wormhole/interaction.py) | `desktop` and a shared event interface. Trial `egui` with `rfd` for dialogs. | Keep interaction on the UI thread, run translation in a worker and exchange progress, decisions and cancellation events. |
| [Runner](wormhole/translator.py), [policy](wormhole/policy.py) and [errors](wormhole/errors.py) | `runner`, `policy` and typed errors | Share one state machine between both interfaces for retry, skip, abort, save and summary. |
| [Structures](wormhole/structures.py) and [segmenter](wormhole/segmenter.py) | `units` and `segmenter` | Preserve deterministic IDs, ordered segments, atomic tagged runs and batch boundaries. |
| [Document handlers](wormhole/documents.py) | `ooxml`, `docx`, `pptx`, `xlsx`, using `zip` and `quick-xml` as candidates | Read package relationships, identify text locations, validate replacements and preserve unrelated parts. |
| [HTTP and offline providers](wormhole/providers.py) | `providers` with Rust HTTP and JSON adapters, for example `reqwest` and `serde_json` | Implement Responses, Chat Completions, Azure configuration and deterministic echo in Rust. |
| [Agent providers](wormhole/agent_providers.py) | Rust subprocess adapters | Preserve each provider's invocation, authentication isolation, timeout and reply format. |

### How one translation runs

1. Resolve the input, destination, languages, provider, model and instructions. Refuse source overwrite even with `--force`. Validate the package and identify any approved preflight warnings before contacting the provider.
2. Follow the document's relationships and enumerate text in deterministic order. Represent each unit in Rust with a stable unit ID, source text, location, atomic flag and one or more write targets. A write target identifies the package part and exact run or cell. Compare these records with the baseline before implementing provider calls.
3. Segment and batch the units, translate, then associate replies with their original IDs. Validate the complete set of run tags for each unit before modifying any of its targets. Leave a skipped unit intact. Never insert a response by its position in the provider's JSON array.
4. Write changed XML parts to a temporary package beside the destination. Preserve namespaces, escaping, whitespace, relationships and untouched entries. Reject malformed or unsupported packages with a clear error. Reopen and verify the result before publishing it. A failure must preserve the source and any previous output. Never repeat a paid request merely because saving failed.
5. Produce one Rust summary for the CLI and desktop. Keep the existing counts and add only approved reporting changes.

## 3. Compatibility requirements

### Command line and desktop

Preserve the positional input and all existing aliases for `--target-language`, `--source-language`, `--output`, `--provider`, `--model`, `--batch-guidance`, `--force`, `--non-interactive`, `--verbose`, `--debug-provider`, `--instructions`, `--gui` and `--help`. Test sanitized target-language filenames, Unicode and spaced paths, existing destinations, missing files and shortcuts launched outside the installation directory.

A missing-input test on the baseline returned **0** from `python -m wormhole` and **1** from `python -m wormhole.cli`. The package entry point discards the return value. Under W8, the proposed Rust executable would return **0** for a completed run, **1** for an operational failure and **2** for usage errors or an abort. A completed run can include skipped units, which must remain visible. Leave both Python entry points unchanged.

The Rust desktop must support file pickers for all three formats, prefilled CLI values, custom instructions, provider and model selection, overwrite and non-interactive options, progress, retry decisions, close confirmation and the final output path. Test cancellation during a request, a pending prompt and saving. Closing must stop further work and clean up temporary files. Test the GUI without a console.

### Translation logic and failure policy

- Preserve the 2,000-character default. Count Unicode characters consistently with the baseline instead of counting UTF-8 bytes. Test sentence, clause and word boundaries, whitespace, CJK text, emoji and oversized unbroken strings. Keep multi-run units atomic even when one exceeds the nominal budget.
- Match the runner's initial attempt plus three retries with waits of 1, 4 and 9 seconds. Measure transport-level retries separately to avoid multiplying attempts. Use a controllable clock for tests.
- Preserve the thresholds of three consecutive errors in one category or ten total errors. Success resets the consecutive count. Exercise continue, retry and abort, non-interactive termination, missing translations and reinsertion failures.

### Provider and configuration parity

Read compatible `.env` and process settings without modifying the Python configuration. Test explicit CLI choices, environment overrides and defaults with synthetic settings. Preserve custom instructions, language hints, prompt text, JSON fields, tagged runs and provider aliases. Never commit credentials or include them in test fixtures.

| Provider | Required Rust behavior and offline checks |
|---|---|
| OpenAI Responses | Compare requests against [provider tests](tests/test_luna_provider.py). Retain `OPENAI_MODEL`, the current `gpt-6-luna` default and the direct-model reasoning option. Verify explicit model overrides. |
| Legacy Chat Completions | Preserve the legacy aliases, temperature and model-specific reasoning parameters. Test string and structured replies. |
| Azure OpenAI | Preserve `LLM_PROVIDER`, API key, endpoint, API version and deployment name. Keep deployment names opaque. Test both HTTP modes against a local stub. |
| Claude Code, Codex and Copilot | Preserve binary discovery, per-provider model and executable overrides, the 300-second timeout default and `WORMHOLE_AGENT_TIMEOUT`. Test the Claude JSON envelope, Codex reply file and Copilot JSON event stream with native stub executables. |
| Echo | Provide the existing offline provider and aliases in the released binary. Use deterministic substitutions in tests to expose missed text and wrong insertions. |

For each agent invocation, isolate the working directory, retain the provider-specific credential filtering and tool restrictions, keep document text out of command arguments and clean up temporary files. Test missing executables, timeouts, sign-in failures and cancellation. Keep provider debug output opt-in and preserve both debug environment flags.

## 4. Office document fidelity

Implement the full current coverage of Word, PowerPoint and Excel in Rust. Leave the Python handlers unchanged. Use the findings below to build regression fixtures. The additional handling under W1–W4 remains subject to review. Where an approved fix changes which text reaches a provider, record the new expected units and the reason.

### Baseline findings

The Python CLI and GUI route all three modern Office formats through the same [translation runner](wormhole/translator.py). [Document handlers](wormhole/documents.py) decide which text reaches the provider. The following tests used generated files and deterministic substitutions, then reopened the outputs. The counts describe units recognized by the current handlers.

| Format | Reported translated | Confirmed behavior | Problems reproduced |
|---|---:|---|---|
| Word `.docx` | 6 of 6 | Body text, styled runs, a merged table cell, standard header and footer | Hyperlink label, nested table and first-page header stayed untranslated. A linked section repeated the same header and footer. |
| PowerPoint `.pptx` | 4 of 4 | Slide text, styling, text box geometry, a table and speaker notes | A grouped text box and chart title stayed untranslated. One note entered the payload twice. |
| Excel `.xlsx` | 5 of 5 | Visible and hidden sheets, merged cells, cell-level formatting and repeated labels | Mixed formatting was flattened. The validation list retained old labels. A preserved formula returned a different result after recalculation. |

Every file reported zero skipped units. A location omitted during extraction never enters the skipped count. A single physical location reached through two paths can inflate the translated count and receive conflicting translations.

### Completion reporting

**Priority 1 · All formats · W1**

Model the Rust summary on [`TranslationSummary`](wormhole/translator.py). Retain the current counts and add separate fields for coverage. Carry handler warnings through to the final result. Define each measure explicitly.

| Measure | Counting rule |
|---|---|
| Eligible locations | Count each selected physical paragraph or cell once, even when reachable through several relationships. |
| Translation units | Count logical text units before segmentation. One repeated Excel label may serve many cells. |
| Translated and skipped units | Retain the current unit counts. A missing response or failed reinsertion is a skip. |
| Protected locations | Count known text deliberately left unchanged under an approved policy and give a reason. |
| Unsupported content | List detected unsupported categories and locations where available. Report an unknown count when exhaustive inspection is unavailable. |

Show the same counts and actionable warnings in the Rust CLI and desktop result dialog. A workbook can finish with “100 labels translated across 10,000 cells. Review 2 protected cells and 1 chart.” Display the warning before the GUI closes. Do not claim complete coverage of unexamined parts. Keep ordinary logs free of source text and secrets.

**Acceptance.** A mock provider can translate every submitted unit and still produce a visible coverage warning. Test zero eligible units, repeated labels and failed reinsertion. Confirm the CLI summary, GUI text and returned summary agree. Preserve overwrite checks and error thresholds. Apply the agreed W8 exit behavior.

### Excel

**Priority 1 · W3 and W4**

The existing [Excel specification](specs/SPEC-2026-11-12-01-Excel-Support.md) deliberately limits translation to text cells containing letters. Keep this starting point. Continue scanning hidden sheets, grouping identical eligible strings in first-seen order and treating translations beginning with `=` as text. Retain dates, numbers, booleans, formulas, errors, ranges, sheet names and defined names.

#### A regression case reviewers can reproduce

1. Put `SRCYes` in A1, `=IF(A1="SRCYes",1,0)` in A2 and a validation list containing `SRCYes` and `SRCNo` on A1.
2. Use a mock translation that changes `SRCYes` to `DSTYes`. Save a separate output file.
3. Recalculate both workbooks. LibreOffice Calc 26.2.7 returned **1** in the source and **0** in the output, even though A2's formula text was identical. The translated label also fell outside the original validation list.

#### Proposed handling

- Inspect dependencies before grouping identical strings. Begin with directly referenced text comparisons and literal validation lists. Where the relationship is clear, protect the relevant cells under W3. Keep unrelated occurrences of the same word eligible. If protected and eligible cells reference the same shared string, create a separate entry for the translated value and change only eligible references. Record addresses and reasons.
- Flag unresolved lookups, indirect references, external references and complex validation ranges. Avoid automatically translating formulas or rewriting string literals. Decide whether uncertainty prompts a warning, stops an unattended job or requires an explicit override. A partial dependency scan cannot guarantee equivalent results.
- Treat mixed formatting as a separate case. Preserve the original rich runs on load and save, including in skipped cells. If the writer cannot preserve them, flag the workbook before sending text. Simply skipping assignment after a plain-text load can still lose formatting.
- Retain the existing chart, drawing and pivot warnings. Check that the selected writer can preserve unsupported parts. If it cannot, apply W4 before making paid requests. Protect the original workbook and publish output only after a successful save and reopen check.

**Acceptance.** Under the proposed protection policy, the formula above still returns 1 and A1 remains a valid choice. An unrelated occurrence of `SRCYes` can still translate. Test shared and inline strings, rich text, merged ranges, repeated labels across sheets, numbers stored as text, hidden sheets and values starting with `=`. Compare calculated results in a spreadsheet application. Inspect the saved package for lost relationships, drawings, styles and validation rules.

### Word

**Priority 2 · W2**

Preserve body paragraphs, styled runs, top-level and merged table cells, and existing header and footer text in the Rust handler.

- Traverse hyperlink display runs in reading order. Preserve the target, bookmarks, relationships and styling. Leave field instructions untouched and flag ambiguous field results.
- Visit nested tables recursively in the body and in headers and footers. Retain merged-cell handling and identify each underlying cell only once.
- Inspect existing default, first-page and even-page header and footer parts. Deduplicate linked sections by physical part and paragraph identity. Avoid creating empty parts while checking for content.
- Preserve IDs for previously supported locations where possible. Give newly supported locations deterministic paths. Keep the existing tagged-run validation for mixed styles.

**Acceptance.** A two-section document with linked headers sends each shared paragraph once. The hyperlink label, nested table and first-page header change as approved. The link still opens the same destination. Distinct paragraphs with identical wording remain distinct. Check the original and translation for pagination and clipped text.

### PowerPoint

**Priority 2 · W2**

Preserve text frames, tables, tagged runs and speaker notes. Use the presentation's slide order when assigning IDs.

- Recursively visit group members and their tables. Use stable shape paths. Preserve grouping, position, dimensions, rotation, styles and hyperlinks.
- Visit the notes placeholder once. The convenience notes text frame and the corresponding notes shape refer to the same content. Continue inspecting additional notes shapes independently.
- Detect chart titles and distinguish literal labels from labels linked to workbook data. Initially report unsupported chart text. Leave chart relationships, embedded data, masters and layouts unchanged. Treat automatic resizing as a separate review decision.

**Acceptance.** A presentation with a nested group, table, chart and notes sends the group text and each note once. The chart warning identifies its slide. Reopen the output, compare geometry and inspect a longer translation for overflow. Missing or duplicate run IDs must never silently assign text to the wrong shape.

## 5. Performance measurements and goals

Median local processing time in milliseconds across five measured runs after one warm-up on Linux. The runner used the normal 2,000-character budget, synthetic content and a mock provider. Times include loading, extraction, batching, replacement and saving. They exclude live provider latency and Office rendering.

| Generated file | Batches | Existing Python | Direct XML in Python | Rust XML helper with Python runner |
|---|---:|---:|---:|---:|
| Word, 1,000 paragraphs | 20 | 56.4 | 10.9 | 7.0 |
| PowerPoint, 1,000 paragraphs on 50 slides | 20 | 35.6 | 15.4 | 15.4 |
| Excel, 1,000 distinct cells | 20 | 21.7 | 6.5 | 7.9 |
| Excel, 100,000 cells with 100 inline labels | 2 | 1,621.7 | 279.1 | 258.7 |
| Excel, 100,000 cells with 100 shared labels | 2 | 999.9 | 178.5 | 22.9 |

The experimental handlers covered simple generated layouts. The Rust helper copied unchanged compressed parts while the Python XML prototype recompressed them. The comparison includes algorithm and implementation differences. Neither prototype has demonstrated general Office compatibility.

The shared-string case saved about 156 ms over direct Python XML. If each of its two provider calls took one second, that would reduce the full job from about 2.18 to 2.02 seconds, roughly 7%. This is an illustrative scenario. Only a benchmark of the complete Rust application can establish the actual end-to-end gain.

- **Sparse Excel sheets.** Two populated cells spanning 5,000 rows and 50 columns took 370 ms with the original scan and 3.8 ms in a Python experiment visiting only stored cells. In Rust, iterate actual worksheet records, preserve worksheet and row-major order and avoid materializing empty rectangles.
- **Whole jobs.** Separate file load, extraction, segmentation, provider latency, agent process startup, retries, reinsertion and save time. Report medians, slow runs, peak memory, output size and call counts for identical documents and provider settings. Include cold starts and large presentations with media. Compare the release build with the Python baseline using the same offline replies. Report live timing separately if available.
- **Optional concurrency under W6.** Investigate two in-flight batches only after sequential parity. Preserve result order, prompt decisions, retry and abort behavior. Stop scheduling work on cancellation. Compare costs and provider limits separately from the initial Rust implementation.

## 6. Rust development milestones

Every milestone adds to the Rust application. The Python application remains usable from the same checkout throughout development and after the Rust release. Compare the applications using separate copies of the same fixtures, isolated output directories and deterministic provider replies. Never duplicate a live request for comparison.

| Milestone | Work | Evidence needed to move on |
|---|---|---|
| M0 · Capture current behavior | Record the Python baseline commit and run its six existing offline tests. Generate a small redistributable collection of synthetic documents, expected unit lists, batches, mock requests, summaries and negative cases. | Reviewers mark each known defect as a behavior to preserve temporarily or an approved change under W1–W4 and W8. Expected files can be read by Rust tests without Python. |
| M1 · Native core and CLI | Under `rust/`, create the Cargo workspace, configuration, command parser, segmentation, provider interface, echo provider, runner and policy. | Rust tests pass for recorded inputs, Unicode, error thresholds, cancellation and status codes. The executable starts on a clean machine. |
| M2 · All three document handlers | Build shared ZIP and XML handling, then implement DOCX, PPTX and XLSX. Add one end-to-end echo test and one deterministic translation test per format before expanding fixtures. | The native CLI reads, translates, saves and reopens every format. Compare locations and package contents, including unsupported parts. No format is delegated to Python. |
| M3 · All providers | Port both HTTP modes, Azure and all three agent CLI integrations. Create independent Rust equivalents of the provider tests and optional smoke test. | Local HTTP and subprocess fixtures pass for success, invalid replies, retry, timeout and missing configuration. Compare prompts and payloads without sending documents to live services. |
| M4 · Native desktop | Build the Rust desktop, connect the shared runner and verify background work, prompts, error recovery and cancellation. | A reviewer completes the same translation through CLI and GUI for every format on Linux, macOS and Windows. Both report the same outcome. |
| M5 · Side-by-side release | Package Wormhole Rust under a distinct name, with independent installation, updates and documentation. | Test Rust alone and with the legacy application installed. Verify that upgrading or uninstalling Rust leaves Python operational. |

### Independent builds and distribution

- Add a dedicated Rust build workflow for Linux, macOS and Windows. Give it separate artifact names and tags such as `rust-v1.0.0` so it cannot trigger the [Python workflow](.github/workflows/build.yml) that listens for `v*`. Keep that workflow, the [PyInstaller specification](wormhole.spec), the [development container](Dockerfile) and all Python project files unchanged.
- Stage Rust builds from `rust/` in their own output directory. Propose a Linux archive and installer, a macOS app and DMG, and a Windows ZIP and installer. Use distinct package identifiers, install directories, desktop IDs, shortcuts and uninstall records. Keep [the Linux installer](packaging/install-linux.sh) and [Windows installer](packaging/wormhole.iss) for the legacy release.
- Name the executable `wormhole-rs` or `wormhole-rs.exe` and its desktop shortcut “Wormhole Rust”. Preserve the original `wormhole` executable, [shell launcher](wormhole.sh), [PowerShell launcher](wormhole.ps1) and [Windows GUI launcher](Wormhole-GUI.vbs). No Rust installer may redirect them.
- Put Rust usage, installation, configuration and differences from the Python baseline in `rust/README.md`. Keep separate locations for any Rust settings, logs and caches. Preserve legacy credentials, provider configuration, `UV_SYNC` and `UV_ARGS`.
- Use distinct output paths when comparing the applications. The two versions can derive the same target-language filename. Test refusal to overwrite an existing translation without `--force` and refusal to overwrite the input even with `--force`.

## 7. Rust release and coexistence checks

These checks apply to the Rust release. The Python release remains independent.

- [ ] **Native build.** From `rust/`, run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked`, `cargo test --workspace --locked` and `cargo build --workspace --release --locked`. The Rust suite and fixture readers run without Python.
- [ ] **Rust without Python.** Inspect only the Rust release artifacts, linked libraries and child processes for embedded interpreters, Python DLLs, bytecode, Python subprocesses and interpreter-backed services. Test the installed Rust application with Python, uv and the Rust toolchain absent or inaccessible. Python source in the shared repository is expected.
- [ ] **Independent operation.** From outside the source tree, run `wormhole-rs --help`, `wormhole-rs sample.docx -t es -p echo --non-interactive` and equivalent PPTX and XLSX commands. Repeat through `wormhole-rs --gui`. Test with no network or optional agent CLI present. Verify outputs and summary counts.
- [ ] **Fidelity.** Compare deterministic substitutions, segment IDs, order, formatting, relationships, skipped content and warnings. Review Word pagination, PowerPoint text fit and Excel recalculation in target applications. Record all intentional differences. Compare document content and structure independently of ZIP timestamps or compression.
- [ ] **Provider behavior.** Exercise all adapters with local stubs, including debug settings, aliases, retry limits, malformed replies, authentication errors and cancellation. Confirm that non-interactive runs never wait for a prompt. Keep live provider checks separate and explicitly opt-in.
- [ ] **Coexistence.** Test both installation orders. Verify the Python test suite, imports, original commands, provider configuration and shortcuts before and after installing, updating and uninstalling Wormhole Rust. Verify existing documents and translations remain intact. Roll back only the Rust installation if needed.
- [ ] **Performance.** Attach complete-job and stage timings for each format, memory measurements and explanations for regressions. Confirm equivalent behavior before attributing any gain to Rust.

### Future decision on Python

Shipping Wormhole Rust completes this proposal. Continue to offer both applications. If a replacement is considered later, review real usage, feature gaps, performance, maintenance costs, compatibility with existing scripts and user feedback. Record any decision in a separate proposal. No switch date or retirement schedule is assumed.

## Review record

| Revision | Decision | Remaining review |
|---|---|---|
| 1 | Proposed a Python application with a possible Rust helper for Excel. Superseded. | Benchmark results and document findings retained. |
| 2 | Proposed replacing Python with a complete Rust application. Superseded. | Keep the Rust functionality and compatibility goals. |
| 3 | W5 confirmed. Both implementations coexist in this repository. W9 deferred. | Review W1–W4 and W6–W8, the proposed `rust/` layout, `wormhole-rs` name and independent release tests. |
| Next | Reviewer and date | Record accepted changes, exceptions and links to verification results here. |
