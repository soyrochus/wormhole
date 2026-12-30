# Wormhole Rust

`wormhole-rs` translates Word (`.docx`), PowerPoint (`.pptx`) and Excel (`.xlsx`) documents. The CLI and desktop use the same Rust engine. They run independently of Python, uv and Microsoft Office. The existing `wormhole` application and its launchers remain available. This is a review build. Read [validation and limitations](VALIDATION.md) before translating production files.

If you have a release archive or installer, skip to [Install a packaged build](#install-a-packaged-build). The repository's `specs/port-to-rust-spec.md` describes the scope of the Rust port.

## Build and try it offline

### Prerequisites for a source build

- **macOS** — Install the Xcode Command Line Tools with `xcode-select --install`.
- **Windows** — Install the [MSVC C++ build tools and Windows SDK](https://rust-lang.github.io/rustup/installation/windows-msvc.html).
- **Linux** — Install a C compiler and linker. On Debian or Ubuntu, use the commands below. Omit the last command for a CLI-only build.

```sh
sudo apt-get update
sudo apt-get install build-essential curl
sudo apt-get install pkg-config libxkbcommon-dev libwayland-dev libgl1-mesa-dev
```

Install stable Rust and Cargo with [rustup](https://rust-lang.org/tools/install/). On Linux or macOS, use the following commands. On Windows, run `rustup-init.exe`, select the stable MSVC toolchain and reopen PowerShell.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
. "$HOME/.cargo/env"
```

Verify `rustc --version` and `cargo --version`. If an older toolchain cannot build the locked dependencies, run `rustup update stable`. Cargo fetches dependencies on the first build. Once built, the offline check needs no network, agent or key.

### Run from the repository root

```sh
cargo build --manifest-path rust/Cargo.toml --release --locked
./wormhole-rs.sh --help
./wormhole-rs.sh rust/tests/fixtures/word.docx -t es -p echo --non-interactive -o rust/target/echo-test.docx
./wormhole-rs.sh --gui -p echo -t es
```

**Echo copies the original text.** The sample should report 10 processed units, zero skips and a retained Word field. Choose a translation provider for actual translation and a fresh output name on subsequent runs.

On Linux and macOS, `./wormhole-rs.sh` opens the desktop when called without arguments. It checks release and debug builds in that order and runs Cargo if neither exists. Rebuild explicitly after source changes. The script preserves the working directory for relative paths and settings lookup. On Windows, substitute `.\rust\target\release\wormhole-rs.exe` for `./wormhole-rs.sh` and include `--gui` for desktop use.

For a headless build, run `cargo build --manifest-path rust/Cargo.toml --release --locked --no-default-features`. This omits the GUI and native dialogs. Both variants write the same executable path. Run the default build again to restore the desktop.

To install the command for your user, run `cargo install --locked --path rust` from the repository root, optionally with `--no-default-features`. Remove a Cargo installation with `cargo uninstall wormhole-rs`.

## Install a packaged build

Unpack the archive for your platform. Release binaries require no Rust toolchain. The desktop uses egui, native file dialogs and a graphics driver. Linux needs an X11 or Wayland session with OpenGL. For native file selection, use `xdg-desktop-portal` with a GTK, GNOME or KDE backend. The file dialog can fall back to `zenity`.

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

Excel checks are conservative and incomplete. When a shared value changes, Wormhole appends the translated entry and redirects only eligible cells. The original table entries stay in place, which can increase workbook size. Formula text is preserved. Translation may still affect formulas whose dependencies cannot be inferred. Retain the original and inspect the output in the target application.

The engine edits XML ranges and copies unchanged ZIP members. Use ordinary unencrypted, unsigned, macro-free Office Open XML packages with UTF-8 XML. Limits are 50,000 ZIP entries, 128 MiB per XML part and 512 MiB of XML in total.

## Development and packaging

For development, add the formatter and linter with `rustup component add rustfmt clippy`. Run the following checks from `rust/`.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked --no-default-features
cargo build --workspace --release --locked
```

The optional [Verus checks](verification/README.md) cover production code for batching, target ownership, segmentation, reply routing, byte splicing and Excel shared references. Run `./rust/verification/verify.sh` at the repository root on x86-64 Linux after installing the pinned proof toolchain. Ordinary builds and tests require no Verus installation. XML extraction, rendering and package handling still rely on runtime checks and tests.

The crate `wormhole_rs` exports `Options::new`, `translate`, `Interaction` and `Summary`. Use `translate_with` to inject a `providers::Provider`. See `tests/office.rs` for deterministic substitutions. Tests use synthetic documents, loopback HTTP and temporary Rust agent executables.

Run `./packaging/package.sh` on Linux or macOS and add `--cli` for a smaller command-line archive. On Windows run `.\packaging\package-windows.ps1` and add `-Installer` with Inno Setup 6 installed. Find artifacts under `rust/dist/`. The independent `.github/workflows/rust.yml` builds on relevant pull requests, manual dispatch and `rust-v*` tags. It uploads build artifacts without publishing a release or changing the Python workflow.
