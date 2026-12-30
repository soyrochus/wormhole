# Wormhole Document Translator

[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Rust stable](https://img.shields.io/badge/Rust-stable-b7410e.svg)](https://rust-lang.org/tools/install/)
![Python 3.13+](https://img.shields.io/badge/Python-3.13%2B-blue.svg)
[![Env: uv](https://img.shields.io/badge/Env-uv-8A2BE2.svg)](https://docs.astral.sh/uv/)
![OS: macOS | Linux | Windows](https://img.shields.io/badge/OS-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey.svg)
[![FOSS Pluralism Manifesto](https://img.shields.io/badge/Manifesto-FOSS%20Pluralism-8A2BE2.svg)](FOSS_PLURALISM_MANIFESTO.md)
[![Contributions welcome](https://img.shields.io/badge/Contributions-welcome-brightgreen.svg)](https://github.com/soyrochus/wormhole/issues)

![Wormhole icon](images/wormhole-min.png)

Wormhole translates Word (`.docx`), PowerPoint (`.pptx`) and Excel (`.xlsx`) documents. It saves a new file and reports which text units were translated or skipped. Review the result for layout changes, especially when translations are longer than the original text.

Both applications track text by ID, preserve styled runs, group segments into batches and retry failed requests. You can use OpenAI, Azure OpenAI or a signed-in agent CLI.

Choose either application or install both. The existing `wormhole` command and Python launchers stay in place. **Wormhole Rust runs without Python, uv or Microsoft Office.**

| Application | Run from the checkout on Linux or macOS | Source build requirements |
| --- | --- | --- |
| [Rust desktop and CLI](#install-wormhole-rust) | `./wormhole-rs.sh` | Stable Rust, Cargo, native build tools and desktop libraries |
| [Rust CLI only](#build-the-cli-only) | `./wormhole-rs.sh --help` after the CLI-only build | Stable Rust, Cargo and native build tools |
| [Python desktop and CLI](#install-wormhole-python) | `./wormhole.sh --gui` | Python 3.13+, uv and Tkinter for the GUI |

The [Rust port specification](specs/port-to-rust-spec.md) describes the two applications and open review decisions. The [validation notes](rust/VALIDATION.md) cover Linux testing, performance and known differences. See [TECHSPEC.md](TECHSPEC.md) for the Python implementation.

## Installation

If you have a compiled Rust archive or installer, follow the [package instructions](rust/README.md#install-a-packaged-build). You can skip the compiler, Cargo and source checkout.

For a source installation, clone the repository once. Run the commands below from its root.

```sh
git clone https://github.com/soyrochus/wormhole.git
cd wormhole
```

## Install Wormhole Rust

### Install native dependencies

**Debian or Ubuntu** — Install the compiler and linker for either build. The last command adds the desktop dependencies and can be skipped on a CLI-only machine.

```sh
sudo apt-get update
sudo apt-get install build-essential curl
sudo apt-get install pkg-config libxkbcommon-dev libwayland-dev libgl1-mesa-dev
```

The Linux desktop needs an X11 or Wayland session and an OpenGL driver. For file pickers, use `xdg-desktop-portal` with the backend for your desktop, such as `xdg-desktop-portal-gtk`, `xdg-desktop-portal-gnome` or `xdg-desktop-portal-kde`. The file picker can fall back to `zenity`.

**macOS** — Install the Xcode Command Line Tools with `xcode-select --install` if needed.

**Windows** — Install the [Visual Studio C++ Build Tools and Windows SDK](https://rust-lang.github.io/rustup/installation/windows-msvc.html). Choose the MSVC tools for your architecture.

### Install Rust and Cargo

Use the stable toolchain from [rustup](https://rust-lang.org/tools/install/). On Linux or macOS, run the installer and load Cargo into the current shell.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
. "$HOME/.cargo/env"
```

On Windows, run `rustup-init.exe` from the same page, select the stable MSVC toolchain and reopen PowerShell. If you already use rustup, run `rustup update stable` to update your toolchain.

Check that both tools are on `PATH`.

```sh
rustc --version
cargo --version
```

Cargo downloads and compiles the dependencies in [rust/Cargo.toml](rust/Cargo.toml) using the versions pinned in [rust/Cargo.lock](rust/Cargo.lock). The first build requires network access unless the crates are already cached.

### Build the desktop and CLI

The default build includes both the desktop and CLI. Use the same build command on Linux, macOS and Windows. For a headless installation, skip to [Build the CLI only](#build-the-cli-only).

```sh
cargo build --manifest-path rust/Cargo.toml --release --locked
```

On Linux or macOS, [wormhole-rs.sh](wormhole-rs.sh) opens the desktop with no arguments. It forwards any arguments to the Rust executable and preserves your working directory.

```sh
./wormhole-rs.sh
./wormhole-rs.sh --help
./wormhole-rs.sh --gui -t Spanish -p echo
```

The launcher checks the release build first, then the debug build. If neither exists, it uses Cargo to build and run the default release. **After updating the source, rerun the build command** because the launcher reuses an existing binary.

On Windows, run the executable directly from PowerShell.

```powershell
.\rust\target\release\wormhole-rs.exe --gui
.\rust\target\release\wormhole-rs.exe --help
```

### Build the CLI only

For a server or a machine without desktop libraries, disable the default `desktop` feature.

```sh
cargo build --manifest-path rust/Cargo.toml --release --locked --no-default-features
```

Both builds use `rust/target/release/wormhole-rs` (`wormhole-rs.exe` on Windows) unless you set `CARGO_TARGET_DIR`. The most recent build determines whether `--gui` is available. Use CLI arguments with `./wormhole-rs.sh` after a CLI-only build. To restore the desktop, rerun the default build.

### Check the installation offline

Run this from the repository root with either Rust build. On Windows, replace `./wormhole-rs.sh` with `.\rust\target\release\wormhole-rs.exe`.

```sh
./wormhole-rs.sh rust/tests/fixtures/word.docx -t es -p echo --non-interactive -o rust/target/echo-test.docx
```

The `echo` provider copies the original text without sending it to a service. Expect `rust/target/echo-test.docx` with 10 processed units and zero skips. The sample contains a Word field, so the warning about a retained paragraph is expected. Choose another output name for a second run.

### Install the command on your PATH

Optionally run `cargo install --path rust --locked` from the repository root. Add `--no-default-features` for the CLI-only version. With Cargo’s bin directory on `PATH`, use `wormhole-rs --help` anywhere or `wormhole-rs --gui` with the desktop build. Remove a Cargo installation with `cargo uninstall wormhole-rs`.

## Install Wormhole Python

Install [uv](https://docs.astral.sh/uv/) and use Python 3.13 or newer. The desktop also needs Tkinter. Sync the dependencies from `pyproject.toml` and `uv.lock`, then check the CLI.

```sh
uv sync --frozen
uv run python -m wormhole --help
```

Use `./wormhole.sh --gui` on Linux or macOS and `.\wormhole.ps1 --gui` on Windows. The Python launchers run `uv sync` before starting `python -m wormhole`. Set `UV_SYNC=0` to skip the explicit sync step or use `UV_ARGS` for extra `uv run` options, for example `UV_ARGS="--python 3.13" ./wormhole.sh --help`. These settings affect only Python.

![Wormhole Python desktop](images/wormhole-gui.png)

## Usage Overview

For OpenAI, set `OPENAI_API_KEY` in your environment or in a private `.env` in the repository root. Optionally set `OPENAI_MODEL`. Use [example.env](example.env) as a template if you need one. For Azure OpenAI or a signed-in Claude Code, Codex or GitHub Copilot CLI, see [Working with Providers](#working-with-providers).

Rust looks for `.env` in the working directory and its parents, then `~/.config/wormhole-rs/env`. Set `WORMHOLE_ENV_FILE` to select a trusted file explicitly, for example when launching from another directory. Process environment values take precedence. See [Rust provider configuration](rust/README.md#configure-providers) for executable overrides and endpoint settings.

Use the same translation options with either application. Choose one example for your platform and supply your own input file.

```sh
# Rust on Linux or macOS
./wormhole-rs.sh report.docx -t es -o report_rust_es.docx
./wormhole-rs.sh devloop.pptx -t en -s es -o devloop_en.pptx -v
./wormhole-rs.sh response-matrix.xlsx -t en

# Python on Linux or macOS
./wormhole.sh report.docx -t es -o report_python_es.docx
```

```powershell
# Rust and Python on Windows
.\rust\target\release\wormhole-rs.exe report.docx -t es -o report_rust_es.docx
.\wormhole.ps1 report.docx -t es -o report_python_es.docx
```

By default, `report.docx -t es` writes `report_es.docx` next to the source. Use distinct `-o` paths when comparing the applications. Each run can incur provider charges. Check the completion report for skipped units. Rust also reports protected locations and detected unsupported content.

## Known limitations for Excel

Both applications process text cells containing letters, including cells on hidden worksheets. Repeated eligible labels share one translation. Sheet names, formulas, dates, numbers, booleans, comments, chart titles and validation lists are outside the translation scope. Use `.xlsx` files. Other spreadsheet formats such as `.xlsm`, `.xls`, `.xlsb` and `.csv` are unsupported.

| What to review | Rust | Python |
| --- | --- | --- |
| Formulas and validation | Protects cells identified in direct comparisons with text and literal validation lists. Complex dependencies can still change results. | Translating a label can break a comparison, lookup or dropdown choice. |
| Mixed formatting | Keeps rich-text cells unchanged and reports them as protected. | Text can lose formatting within a cell. |
| Charts, drawings and pivots | Copies untouched package parts and flags detected unsupported content. | `openpyxl` may alter charts or images and drop shapes or text boxes. |

Check formulas, validation choices and formatting in the translated workbook. Rust offers a chance to stop before sending a flagged workbook. With `--non-interactive` it keeps the protections and proceeds with warnings. See [Rust document coverage](rust/README.md#document-coverage) for Word and PowerPoint limitations too.

## Command-Line Reference

| Option | Description | Notes |
| ------ | ----------- | ----- |
| `-h, --help` | Show available options and exit. | No document or credentials required. |
| `input_file` | Path to the `.docx`, `.pptx` or `.xlsx` file to translate. | Required for CLI translation. |
| `-t, --target-language` | Destination language (ISO code or full name). | Required for CLI translation. |
| `-s, --source-language` | Optional source language hint. | Included in the provider prompt. |
| `-o, --output` | Output file path. | Defaults to a sibling file with a language suffix. |
| `-p, --provider` | Translation provider identifier. | Overrides the configured provider. The fallback is `openai`. |
| `-m, --model` | Provider-specific model or engine name. | Overrides provider default (OpenAI reads `OPENAI_MODEL` if set, otherwise `gpt-6-luna`). |
| `-b, --batch-guidance` | Approximate max characters per translation batch. | Defaults to `2000` Unicode characters. Styled paragraphs may exceed it. |
| `-i, --instructions` | Custom instructions appended to the translation prompt. | Free-form text added to the LLM system prompt for every batch. |
| `-f, --force` | Allow overwriting an existing output file. | Without this flag, the CLI aborts if the output path exists. |
| `--non-interactive` | Disable prompts. | Retries and error thresholds still apply. |
| `-v, --verbose` | Print detailed progress information. | Helpful for tracking segmentation and batches. |
| `--debug-provider` | Log provider prompts and replies. | May expose document text. See [provider settings](#working-with-providers). |
| `--gui` | Open the desktop with any supplied values prefilled. | Rust uses egui with the `desktop` feature. Python uses Tkinter. |

### Error Handling Notes

- The input document is opened read-only and never overwritten.
- If the output file exists and `--force` is not supplied, Wormhole exits with a friendly message.
- Failed requests can be retried up to three times. Repeated errors prompt you to continue, retry or abort. Unattended runs stop at the error threshold.
- Rust returns `0` for completion, `1` for an operational failure and `2` for usage errors or an abort. A completed run can include skipped units.
- For Python automation, use `uv run python -m wormhole.cli`. The historical `python -m wormhole` entry point used by the wrappers discards the return value from `main()`.

## Custom Instructions

The `-i` / `--instructions` flag lets you append domain-specific guidance to the translation prompt sent to the LLM on every batch. This is useful when general-purpose translation is not enough and the source material requires specialised handling.

```bash
./wormhole-rs.sh contract.docx -t es \
  --instructions "Preserve all defined terms in their original English form enclosed in quotation marks."
```

The instructions are appended verbatim after the built-in system prompt, so the LLM still receives the core formatting and JSON-structure requirements first.

> **Note:** Instructions are applied independently to each batch. The LLM does not see the full document at once, so guidance that requires whole-document context (e.g. "use the terminology introduced in section 1") will not be reliably applied. Keep instructions stateless and segment-level wherever possible.

The GUI exposes the same capability through the **Custom instructions** text field.

### Example: Legal document translation

A common challenge when translating legal or regulatory documents is that concepts do not map one-to-one across legal systems. A term like *"writ of mandamus"* (U.S. common law) has no exact equivalent in civil law systems; a literal translation would distort its meaning. Similarly, Dutch or Spanish legal instruments may have no direct counterpart in English contract law.

The following instruction addresses this by asking the model to apply system-aware legal equivalence rather than literal word substitution (see [`example-custom-instruction.md`](example-custom-instruction.md)):

```
Treat the text as part of a legal or regulatory document.

When encountering legal terminology:

Prefer the correct legal equivalent used in the target legal system, not a literal translation.

If the concept belongs to a different legal system and no exact equivalent exists, translate
using the closest functional term and add a short clarification in parentheses.

Avoid false friends and misleading literal translations.

Preserve the original meaning and keep the translation stylistically appropriate for legal writing.
```

Pass it on the command line:

```bash
./wormhole.sh contract.docx -t nl \
  --instructions "$(cat example-custom-instruction.md)"
```

Or paste it directly into the **Custom instructions** field in the GUI before running the translation.

## Working with Providers

Use `-p echo` for a local check. Online providers receive the selected text and your instructions. Keep credentials out of version control. Enabling `--debug-provider`, `WORMHOLE_PROVIDER_DEBUG=1` or `WORMHOLE_DEBUG_PROVIDER=1` can expose document text in logs.

### Using a subscription instead of an API key

Install and sign in to the matching CLI only if you choose that provider. OpenAI and Azure HTTP requests run directly. Account access and usage limits depend on your provider.

| Provider (`-p`) | CLI required | Sign in once with |
| --- | --- | --- |
| `claude-code` (alias `claude`) | [Claude Code](https://claude.com/claude-code) (`claude`) | `claude`, then `/login` |
| `codex` (alias `chatgpt`) | [Codex CLI](https://developers.openai.com/codex/cli) (`codex`) | `codex login` |
| `copilot` (alias `github-copilot`) | [GitHub Copilot CLI](https://github.com/features/copilot/cli) (`copilot`) | `copilot login` |

```sh
./wormhole-rs.sh input.docx -t es -p claude-code
./wormhole-rs.sh input.pptx -t fr -p codex
./wormhole-rs.sh input.xlsx -t de -p copilot
```

For Python, use the same arguments with `./wormhole.sh` or `uv run python -m wormhole.cli`. To make an agent the default, set `LLM_PROVIDER` to `claude-code`, `codex` or `copilot`.

Each batch starts a separate agent process in a temporary directory. A larger `-b` value can reduce the number of launches. Wormhole removes the corresponding Anthropic or OpenAI API credentials from the Claude Code or Codex child process so the CLI can use its signed-in account.

| Variable | Purpose |
| --- | --- |
| `WORMHOLE_CLAUDE_MODEL`, `WORMHOLE_CODEX_MODEL`, `WORMHOLE_COPILOT_MODEL` | Default model when `--model` is omitted. |
| `WORMHOLE_CLAUDE_BIN`, `WORMHOLE_CODEX_BIN`, `WORMHOLE_COPILOT_BIN` | Absolute executable path. For Rust, export it directly or explicitly select a trusted file with `WORMHOLE_ENV_FILE`. |
| `WORMHOLE_AGENT_TIMEOUT` | Seconds to wait for one batch attempt (default `300`). |

### OpenAI Responses vs Legacy Completions

Use `-p openai` for the Responses API or `-p legacy-openai` for Chat Completions. Both applications support these modes with OpenAI and Azure OpenAI.

| Backend | Configuration |
| --- | --- |
| OpenAI (default) | Set `OPENAI_API_KEY` and optionally `OPENAI_MODEL`. Use `-m` for a per-run override. |
| Azure OpenAI | Set `LLM_PROVIDER=azure_openai`, `AZURE_OPENAI_API_KEY`, `AZURE_OPENAI_ENDPOINT`, `AZURE_OPENAI_API_VERSION` and `AZURE_OPENAI_DEPLOYMENT_NAME`. |

```sh
./wormhole-rs.sh input.docx -t es -p openai
./wormhole.sh input.docx -t es -p legacy-openai
```

## Development checks

Run the checks for the application you changed from the repository root. The Rust suite uses local HTTP and agent stubs. The paid provider test is disabled by default.

```sh
cargo test --manifest-path rust/Cargo.toml --locked
cargo test --manifest-path rust/Cargo.toml --locked --no-default-features
```

```sh
uv run python -B -m unittest discover -s tests -v
```

See the [Rust development and packaging guide](rust/README.md#development-and-packaging) for formatting, linting and release builds.

### Optional Pengu development environment

This project uses [Pengu](https://github.com/soyrochus/pengu) — a tool that gives you a persistent Linux environment in a container, instantly available from any operating system.

**Get started:**
```bash
# Install Pengu (Linux/macOS)
curl -fsSL https://raw.githubusercontent.com/soyrochus/pengu/main/pengu-install.sh | bash -s -- -y

# Start your Linux environment
./pengu up && ./pengu shell
```

**Windows:**
```powershell
iwr -useb https://raw.githubusercontent.com/soyrochus/pengu/main/pengu-install.ps1 | iex
.\pengu.ps1 up; .\pengu.ps1 shell
```

The project files are mounted at `/workspace`. The [Dockerfile](Dockerfile) includes basic build tools. For Rust development, install the [Rust toolchain](#install-rust-and-cargo) in the container and use the [CLI-only build](#build-the-cli-only) in a headless session.

## Principles of Participation

Everyone is invited and welcome to contribute: open issues, propose pull requests, share ideas, or help improve documentation.  
Participation is open to all, regardless of background or viewpoint.  

This project follows the [FOSS Pluralism Manifesto](./FOSS_PLURALISM_MANIFESTO.md),  
which affirms respect for people, freedom to critique ideas, and space for diverse perspectives.  


## License and Copyright

Copyright (c) 2025,2026 Iwan van der Kleijn

This project is licensed under the MIT License. See the [LICENSE](LICENSE) file for details.
