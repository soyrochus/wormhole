# Wormhole Rust

`wormhole-rs` translates Word (`.docx`), PowerPoint (`.pptx`) and Excel (`.xlsx`) documents. The CLI and desktop use the same Rust engine. They run independently of Python, uv and Microsoft Office. The existing `wormhole` application and its launchers remain available. This is a review build. Read [validation and limitations](VALIDATION.md) before translating production files.

## Build and try it offline

Install the stable Rust toolchain with Cargo and a native linker. On Windows use the MSVC C++ build tools and Windows SDK. On macOS install the Xcode command line tools. On Debian or Ubuntu, install the desktop build dependencies with

```sh
sudo apt-get install build-essential pkg-config libxkbcommon-dev libwayland-dev libgl1-mesa-dev
```

Run these commands from the repository root. Cargo downloads the dependencies pinned in `rust/Cargo.lock` on the first build.

```sh
cd rust
cargo build --release --locked
./target/release/wormhole-rs --help
./target/release/wormhole-rs tests/fixtures/word.docx -t es -p echo --non-interactive -o target/example.docx
./target/release/wormhole-rs --gui -p echo -t es
```

On Windows run `.\target\release\wormhole-rs.exe`. **Echo copies the original text.** It tests the document pipeline without using a key, network or agent. Choose a translation provider for actual translation. Use a fresh output name when repeating the example.

For servers, `cargo build --release --locked --no-default-features` omits the GUI and native dialogs. Both configurations write the same executable path. To install on your Cargo path, run `cargo install --locked --path .` from `rust/`, optionally with `--no-default-features`. Remove a Cargo installation with `cargo uninstall wormhole-rs`.

## Install a packaged build

Unpack the archive for your platform. Release binaries require no Rust toolchain. The desktop uses egui, native file dialogs and a graphics driver. Linux needs a working X11 or Wayland session and a desktop file chooser portal.

- **Linux** — Run `./install-linux.sh` in the extracted directory. The default destination is `~/.local/bin/wormhole-rs`. Add that directory to `PATH` if necessary. The desktop archive also installs a **Wormhole Rust** menu entry. Run the new installer to update or `./install-linux.sh --uninstall` to remove. Set the same absolute `PREFIX` each time for a custom destination. Installing the CLI-only archive removes the Rust menu entry.
- **macOS** — Open the DMG and copy **Wormhole Rust.app** to Applications. To upgrade, replace that app. To uninstall, delete it. The archive also contains `bin/wormhole-rs` for terminal use.
- **Windows** — Run the per-user installer for a separate Start menu entry or unzip the portable archive. Use `wormhole-rs.exe` in a terminal and `WormholeRust.vbs` for the desktop. Upgrade by running a newer installer or replacing the portable folder. Remove the installed build through Installed apps.

These packages do not change document associations or install a command named `wormhole`. Rust removal leaves user configuration and translated documents alone. Keep each application's outputs in different directories during comparisons.

## Translate

After configuring a provider, use one of these commands.

```sh
wormhole-rs report.docx -s en -t es -o translated/report.docx
wormhole-rs "Board meeting.pptx" -t French -i "Keep product names in English."
wormhole-rs budget.xlsx -t de -p codex -b 2000 -v
wormhole-rs --gui report.docx -t Spanish -p openai
```

The desktop accepts the same initial values. Select the input and destination, review provider and model, then start. The worker reports progress, offers decisions on repeated failures and displays the output path. Use Cancel or Ctrl+C in the terminal to stop. A provider may already have processed a request when you cancel.

- `-t` sets the target language. `-s` gives a source language hint. `-i` adds instructions. `-p` and `-m` select the provider and model.
- `-o` sets a destination of the same format. By default `report.docx -t es` produces `report_es.docx` next to the source. Whitespace becomes hyphens and only ASCII letters, digits and hyphens remain in the suffix. An empty suffix becomes `translated`.
- `-f` allows overwriting an existing output. The program refuses the input itself, hard links to it and symbolic-link destinations. It writes a temporary package beside the destination, reopens and checks the XML, then publishes the result.
- `-b` guides sequential batching in Unicode characters, default 2,000. A styled paragraph may exceed the budget to keep all its runs together. `-v` reports progress and stage timings.
- `--non-interactive` proceeds past workbook warnings with protections active and aborts at the error threshold. Interactive mode offers a chance to stop before sending a flagged workbook. A failed request can be retried after 1, 4 and 9 seconds. Three consecutive errors of one kind or ten total errors trigger a decision to continue, retry or abort.
- CLI status **0** means completed, **1** means an operational failure and **2** means invalid usage or abort. **Check skipped units even on success.** Missing segments and unsafe run mappings leave the source unit intact. The summary distinguishes eligible locations, grouped text units, protected locations, unsupported content and errors. It lists up to 30 details per category. The library exposes the full lists.

## Configure providers

Set process environment variables or use a private dotenv file. Set `WORMHOLE_ENV_FILE` to choose a specific trusted file. Otherwise the program looks for the nearest `.env` in the working directory or its parents, then `~/.config/wormhole-rs/env`. The process environment overrides file entries. The application reads settings without rewriting them. For launches from desktop shortcuts prefer the user configuration file or an explicit absolute path.

| Selection | Configuration |
|---|---|
| `-p echo` | Offline identity transform. Also `noop` or `mock`. |
| `-p openai` | Responses API. Set `OPENAI_API_KEY` and optionally `OPENAI_MODEL`. The legacy project's default is `gpt-6-luna`. Use `-m` for a model your account supports. |
| `-p legacy-openai` | Chat Completions with the same OpenAI settings. Also `legacy` or `openai-legacy`. |
| Azure OpenAI | Set `LLM_PROVIDER=azure_openai`, `AZURE_OPENAI_API_KEY`, `AZURE_OPENAI_ENDPOINT`, `AZURE_OPENAI_API_VERSION` and `AZURE_OPENAI_DEPLOYMENT_NAME`. Choose either HTTP mode above. `-m` overrides the deployment name. |
| `-p claude-code` | Install and sign in to `claude`. Optional `WORMHOLE_CLAUDE_BIN` and `WORMHOLE_CLAUDE_MODEL`. |
| `-p codex` | Install and sign in to `codex`. Optional `WORMHOLE_CODEX_BIN` and `WORMHOLE_CODEX_MODEL`. |
| `-p copilot` | Install and sign in to `copilot`. Optional `WORMHOLE_COPILOT_BIN` and `WORMHOLE_COPILOT_MODEL`. |

An explicit provider takes precedence over the default selected by `LLM_PROVIDER`. Otherwise OpenAI is the fallback. The Azure setting still selects the Azure backend for either HTTP mode. HTTP requests time out after 300 seconds. Agent launches use private temporary directories and default to 300 seconds per attempt. Set `WORMHOLE_AGENT_TIMEOUT` to a positive whole number of seconds to change that limit.

Use trusted working directories. Export executable overrides and custom endpoints such as `OPENAI_BASE_URL` directly or set `WORMHOLE_ENV_FILE` explicitly. Auto-discovered files cannot set an executable or redirect an inherited API key. HTTP endpoints require HTTPS except for local loopback testing.

**Privacy** — Online providers and signed-in agents receive document text and instructions and may incur costs. `--debug-provider`, `WORMHOLE_PROVIDER_DEBUG=1` and `WORMHOLE_DEBUG_PROVIDER=1` can print prompts and replies. Keep these disabled for sensitive content. Never commit credentials or debug logs.

## Document coverage

| Format | Translated | Review after translation |
|---|---|---|
| Word | Paragraphs, hyperlinks, nested tables and referenced header and footer variants. Linked parts are visited once. | Fields and unsupported structures may retain source text. Check pagination and line breaks. |
| PowerPoint | Slide text, grouped shapes, tables and speaker notes. | Chart text, layouts and masters stay unchanged. Check slide fit, notes, images and embedded objects. |
| Excel | Populated string cells containing letters, including hidden sheets. Repeated eligible labels share a translation. | Direct text comparisons, literal list validation and rich text can protect cells. Review complex formulas, lookups, validation, charts and recalculation. |

Excel checks are conservative and incomplete. If a protected cell shares a string with a translatable cell, only eligible references change. Formula text is preserved. Translation may still affect formulas whose dependencies cannot be inferred. Retain the original and inspect the output in the target application.

The engine edits XML ranges and copies unchanged ZIP members. Use ordinary unencrypted, unsigned, macro-free Office Open XML packages with UTF-8 XML. Limits are 50,000 ZIP entries, 128 MiB per XML part and 512 MiB of XML in total.

## Development and packaging

From `rust/` run

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked --no-default-features
cargo build --workspace --release --locked
```

The crate `wormhole_rs` exports `Options::new`, `translate`, `Interaction` and `Summary`. Use `translate_with` to inject a `providers::Provider`. See `tests/office.rs` for deterministic substitutions. Tests use synthetic documents, loopback HTTP and temporary Rust agent executables.

Run `./packaging/package.sh` on Linux or macOS and add `--cli` for a smaller command-line archive. On Windows run `.\packaging\package-windows.ps1` and add `-Installer` with Inno Setup 6 installed. Find artifacts under `rust/dist/`. The independent `.github/workflows/rust.yml` builds on relevant pull requests, manual dispatch and `rust-v*` tags. It uploads build artifacts without publishing a release or changing the Python workflow.
