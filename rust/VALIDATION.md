# Wormhole Rust validation record

This record covers a Linux review build against the Wormhole Python baseline at `ff747d7`. It does not certify all Office files or operating systems. Python was used separately as a reference and independent reader. The Rust build and test suite have no Python dependency.

## Reproduce the offline checks

Run the development commands in [README.md](README.md) from `rust/`. The HTTP tests bind a local loopback port. The agent tests compile a short Rust stub with `rustc`. No account, external service, provider CLI or Office installation is needed for these tests. To exercise a packaged binary, set `WORMHOLE_TEST_BIN` to its absolute path and run `cargo test --locked --test office`.

The synthetic documents in `tests/fixtures/` contain invented text. `python-baseline.json` records the original runner's requests by segment and batch. Compare the same inputs in separate output directories. The Rust tests return controlled substitutions, change response order and compare extracted XML, package members, warnings, IDs and counts. A successful echo alone cannot prove text was replaced correctly.

| Fixture | Python units | Rust units | Rust locations and intended differences |
|---|---:|---:|---|
| `word.docx` | 8 | 10 | 10 paragraphs. Include the hyperlink, nested table and header variants. Visit shared parts once. Keep two distinct occurrences of identical text. Flag fields. |
| `slides.pptx` | 5 | 5 | 5 paragraphs. Add grouped text, remove a duplicate note visit and retain the original chart with a warning. |
| `book.xlsx` | 7 | 5 | 6 eligible cells and 3 protected cells. Group repeated eligible labels after checking text comparisons, list constraints and mixed formatting. |

## Linux evidence

- The six existing Python offline tests passed. Rust formatting and Clippy with warnings denied passed. The desktop configuration passed 30 offline tests and the CLI-only build passed 29. Both exclude one paid opt-in test.
- The suites exercise CLI exit statuses, overwrite conflicts, sparse sheets, no eligible text, invalid packages, malformed replies, missing translations, run validation, agent failures, timeout, cancellation, retry delays, error thresholds and failed publication. The desktop test cancels a pending workbook decision and restarts the job.
- A release executable operated with an isolated home and inaccessible tool search path. A loopback server returned reversed segment order and changed `SRC` to `DST`. Process tracing showed only the Rust executable for HTTP translation. Independent readers reopened all three translated documents.
- LibreOffice 26.2.7.3 exported the translated Word document and presentation to PDF. Extracted text included translated content and the retained chart label. Calc exported both workbooks after recalculation. A1 remained `SRCYes`, B1 changed from `SRCYes` to `DSTYes` despite sharing the original string and A2's `=IF(A1="SRCYes",1,0)` returned **1** before and after.
- Under Xvfb, the desktop accepted prefilled options and produced all three file types through the echo provider. This checks background execution and results in a virtual Linux display. Native accessibility, file dialogs and desktop integration still need hands-on review.
- Linux archives were unpacked outside the checkout. The installer used a temporary prefix containing a space alongside a link to the original Python launcher. The CLI-only and desktop builds were installed, upgraded, switched and removed. The installed binaries processed all three formats with an empty tool search path. The desktop also ran this check under Xvfb with no terminal input. The desktop entry passed `desktop-file-validate`. Archive contents and linked libraries showed no Python dependency. The Python launcher help and all six Python tests passed before, during and after installation.

## Performance sample

Ubuntu Linux, AMD Ryzen 9 5900HX, rustc 1.100.1, release profile. Each invocation started a fresh process. Times include process startup, document handling and output. One warm-up preceded five timed runs per case. The commands used `python -B -m wormhole.cli` or `wormhole-rs` with identical copies of the input and `-t es -p echo --non-interactive -f -v`. Both used the default 2,000-character budget. Memory is the highest maximum RSS reported by GNU time across the measured runs.

The inputs use `Record 00000, review budget for 2026 now.` with a changing five-digit index. Word has one paragraph per index. PowerPoint has 20 paragraphs per slide. Excel has ten columns and either 1,000 distinct labels or 100 repeating labels. Each pair below gives **Python / Rust**.

| Input | Calls each | Median ms | Slowest ms | Peak KiB | Output bytes |
|---|---:|---:|---:|---:|---:|
| Word, 1,000 paragraphs | 21 | 166.0 / 19.5 | 166.6 / 20.1 | 39,148 / 13,820 | 40,551 / 39,482 |
| PowerPoint, 50 slides | 21 | 266.4 / 12.5 | 269.6 / 13.0 | 47,148 / 9,296 | 75,622 / 75,622 |
| PowerPoint, 200 slides with media | 84 | 2,370.9 / 100.9 | 2,437.1 / 102.1 | 139,096 / 13,428 | 72,503,125 / 72,503,125 |
| Excel, 1,000 labels | 21 | 259.5 / 7.0 | 262.3 / 7.6 | 41,812 / 8,880 | 8,915 / 8,893 |
| Excel, 100,000 inline cells | 3 | 1,775.5 / 220.4 | 1,788.0 / 222.5 | 88,308 / 82,156 | 337,615 / 337,588 |
| Excel, 100,000 shared-string cells | 3 | 1,367.3 / 166.5 | 1,422.1 / 168.1 | 87,080 / 69,484 | 337,617 / 282,977 |

Example Rust stage times in milliseconds from the final measured run. Startup and shutdown are outside these stages.

| Input | Load and validate | Extract | Segment | Provider and retries | Reinsert | Save and verify |
|---|---:|---:|---:|---:|---:|---:|
| Word | 7.55 | 0.63 | 0.42 | 0.23 | 0.02 | 6.99 |
| PowerPoint, 50 | 2.89 | 1.22 | 0.66 | 0.25 | 0.02 | 4.02 |
| PowerPoint, 200 with media | 10.30 | 7.48 | 1.87 | 0.85 | 0.09 | 77.32 |
| Excel, 1,000 | 1.08 | 1.15 | 0.56 | 0.11 | 0.02 | 0.98 |
| Excel, inline | 63.54 | 89.88 | 0.18 | 0.11 | 0.01 | 59.79 |
| Excel, shared | 47.16 | 69.66 | 0.19 | 0.11 | 0.00 | 44.60 |

The larger presentation contained one distinct synthetic 3,840 × 2,160 JPEG per slide. Its first process took 2,390.0 ms in Python and 93.3 ms in Rust. The OS page cache was not cleared.

Echo returns the original text. Unchanged XML can be copied without rewriting. These figures compare implementations, including different ZIP strategies, on a warm filesystem. They do not predict live translation speed, agent startup, translated XML rewrite costs or results for other media mixes.

## Review before release

The following choices implement provisional defaults in the proposal. Their review status remains open.

- **W1 and W2** — Count physical locations separately from logical units. List detected unsupported categories without guessing a total. Preserve ambiguous field results and chart content. Review longer translations for page breaks, overflow, link destinations and missing text in Microsoft Office.
- **W3 and W4** — Protect direct text criteria, literal list cells and mixed rich text. Warn about unresolved dependencies. Interactive users may abort before sending the workbook. Unattended jobs keep these protections and proceed with warnings. Review complex formulas and validation in Excel before relying on recalculated values.
- **W6 and W7** — Use sequential requests and an egui desktop with native pickers. Verify keyboard navigation, assistive technologies, desktop cancellation during live work and restart on Linux, macOS and Windows. Evaluate concurrency separately.
- **W8** — Return the actual CLI status. The historical `python -m wormhole` entry point can return zero on failure. Its behavior remains unchanged.

Run the dedicated Rust workflow and review the native Windows and macOS installers, signing, updates, uninstall, both installation orders and coexistence with real legacy shortcuts. Review dependency licenses, large-file memory usage and performance with changed text and media. These are outstanding release checks. No change of default application or retirement of Python has been approved.

Live provider checks may send text and incur charges. The ignored `providers::http::tests::live_luna` test requires `WORMHOLE_LIVE_LUNA=yes` and an exported `OPENAI_API_KEY`. It uses three small synthetic requests against the project's default direct OpenAI model. Run only with explicit authorization using `cargo test --locked --lib providers::http::tests::live_luna -- --ignored --exact --nocapture`. No live calls were used for this record.
