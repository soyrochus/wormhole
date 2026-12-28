# Wormhole Document Translator

[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
![Python 3.13+](https://img.shields.io/badge/Python-3.13%2B-blue.svg)
[![Env: uv](https://img.shields.io/badge/Env-uv-8A2BE2.svg)](https://docs.astral.sh/uv/)
![OS: macOS | Linux | Windows](https://img.shields.io/badge/OS-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey.svg)
[![FOSS Pluralism Manifesto](https://img.shields.io/badge/Manifesto-FOSS%20Pluralism-8A2BE2.svg)](FOSS_PLURALISM_MANIFESTO.md)
[![Contributions welcome](https://img.shields.io/badge/Contributions-welcome-brightgreen.svg)](https://github.com/soyrochus/wormhole/issues)

![Wormhole icon](images/wormhole-min.png)

Wormhole is a command-line translator that rewrites Word (`.docx`), PowerPoint (`.pptx`) and Excel (`.xlsx`) files into another language while keeping the original layout intact. The tool walks every paragraph, table cell, header, footer, text box, note, and worksheet cell, collects their text with deterministic identifiers, batches the content for an LLM, reinserts the translated text in place, and finally saves the result as a new document plus a friendly completion report.

The CLI is designed for teams that want a provider-agnostic workflow: switching to a different LLM requires only a new adapter, not a new command-line contract.

## Key Features

- Full support for `.docx` and `.pptx` sources (body, tables, headers/footers, notes).
- Support for `.xlsx` workbooks: text cells on every worksheet, with repeated values translated once and consistently (see [Known limitations for Excel](#known-limitations-for-excel)).
- Deterministic IDs for every text unit to guarantee stable reinsertion.
- Layout-preserving reinsertion, even across runs with custom formatting.
- Batch planner that respects sentence boundaries with a default 2,000 character budget.
- Automatic retries, resumable error policy, and friendly messaging for interactive and non-interactive environments.
- Provider abstraction with an OpenAI implementation out of the box and support for `.env` configuration via `python-dotenv`.

## Requirements

- Python 3.13 (managed through [uv](https://github.com/astral-sh/uv)).
- An OpenAI API key (`OPENAI_API_KEY`) when using the default provider, **or** no API key at all when translating through a signed-in Claude Code, Codex or GitHub Copilot CLI (see [Using a subscription instead of an API key](#using-a-subscription-instead-of-an-api-key)).
- Optional `.env` file in the project root for environment configuration (`OPENAI_API_KEY`, `WORMHOLE_PROVIDER_DEBUG`, etc.).

## Installation (uv only)

1. **Install uv**  
   Follow the official uv installation guide: <https://docs.astral.sh/uv/>.

2. **Clone the repository**

   ```bash
   git clone https://github.com/your-org/wormhole.git
   cd wormhole
   ```

3. **Sync dependencies with uv**
   
   ```bash
   uv sync
   ```
   
   `uv` reads `pyproject.toml` and `uv.lock`, creating an isolated environment pinned to the recorded dependency versions.

4. **Configure credentials**  
   Create a `.env` file or export environment variables so the CLI can load your credentials:
   
   ```bash
   echo "OPENAI_API_KEY=sk-your-key" >> .env
   # Optional: override the default OpenAI model globally
   # echo "OPENAI_MODEL=gpt-6-luna" >> .env
   # Optional additional flags:
   # echo "WORMHOLE_PROVIDER_DEBUG=1" >> .env
   ```
   
   `wormhole.cli` calls `load_dotenv()` on startup, so entries in `.env` automatically populate the environment.

## Usage Overview

Run the CLI through uv so dependencies resolve inside the managed environment:

```bash
# Show help
uv run python -m wormhole.cli --help

# Translate a document
uv run python -m wormhole.cli \
  devloop.pptx \
  --target-language en \
  --source-language es \
  --output devloop_en.pptx \
  --verbose

# Translate an Excel workbook (writes response-matrix_en.xlsx)
uv run python -m wormhole.cli response-matrix.xlsx --target-language en
```

Alternatively, the project exposes a convenience entry point via `main.py`:

```bash
uv run main.py devloop.pptx --target-language en
```

During execution Wormhole prints progress (and, optionally, provider debug output) and writes a summary that includes translated units, skipped elements, batch counts, and elapsed time. The original document remains untouched; the translated file is written to the path you specified or, by default, a sibling file suffixed with the sanitized target language.

Prefer a visual workflow? Launch the Tkinter GUI with `./wormhole.sh --gui` on MacOS and Linux or `./wormhole.ps1 --gui` on Windows; the window maps all core CLI options and still streams debug/verbose logs to the terminal.

![WOrmhole Screen shot](./images/wormhole-gui.png)

## Known limitations for Excel

Wormhole translates the text in worksheet cells of `.xlsx` workbooks, on every sheet (hidden sheets included). Numbers, dates, booleans, formulas and cell formatting are left as they are. Each distinct cell text is translated once and written to every cell that holds it, so labels stay consistent across a column.

Not translated:

- Sheet names (formulas reference them by name).
- Formula cells, including string literals inside formulas.
- Cell comments / notes, data-validation dropdown lists, headers / footers, defined names, chart titles, text boxes and shapes.
- Text-typed cells without any letters, such as `2024-01` or `1.2.3`.
- `.xlsm`, `.xls`, `.xlsb` and `.csv` files are rejected as unsupported.

Things to check in the translated workbook:

- **Formulas that depend on translated text.** A formula such as `=IF(A1="Sí", …)` or a `VLOOKUP` keyed on a text label stops matching once the label is translated. Wormhole does not detect this.
- **Mixed formatting inside a cell.** A cell with, for example, one bold word is translated as plain text; the whole cell then carries the cell-level format.
- **Charts, images, shapes, text boxes and pivot tables.** The workbook is rewritten by `openpyxl`, which only writes back what it models. Shapes and text boxes are dropped; charts and images are usually kept but may be altered; pivot tables and some conditional-formatting or extension features should be verified. Wormhole prints a warning when the source workbook contains any of these.

## Architecture & Technical Details

For a complete technical overview including architecture diagrams, component descriptions, data flow, and design decisions, see [TECHSPEC.md](TECHSPEC.md).

### Launcher scripts (Bash and PowerShell)

If you prefer a one-command launcher that manages the uv environment for you, use the included wrappers:

macOS/Linux (Bash/zsh):

```bash
./wormhole.sh --help
./wormhole.sh input.docx -t ES -s EN -o output_es.docx -v
```

Windows or PowerShell Core:

```powershell
./wormhole.ps1 --help
./wormhole.ps1 input.pptx -t EN -s ES -o output_en.pptx -v
```

Both launchers:

- Run `uv sync` automatically (set `UV_SYNC=0` to skip)
- Forward all CLI arguments to the module (`wormhole.cli`)
- Accept extra uv options via `UV_ARGS` (for example to pin Python):

```bash
UV_ARGS="--python 3.11" ./wormhole.sh --version
```

## Command-Line Reference

| Option | Description | Notes |
| ------ | ----------- | ----- |
| `input_file` | Path to the `.docx`, `.pptx` or `.xlsx` file to translate. | Required positional argument. |
| `-t, --target-language` | Destination language (ISO-639 code or full name). | Required. |
| `-s, --source-language` | Optional source language hint. | Helps segmentation and provider prompts. |
| `-o, --output` | Output file path. | Defaults to appending the target language to the input stem; the input file is never overwritten. |
| `-p, --provider` | Translation provider identifier. | Defaults to `openai`. |
| `-m, --model` | Provider-specific model or engine name. | Overrides provider default (OpenAI reads `OPENAI_MODEL` if set, otherwise `gpt-6-luna`). |
| `-b, --batch-guidance` | Approximate max characters per translation batch. | Integer, default `2000`; sentences are kept intact where possible. |
| `-i, --instructions` | Custom instructions appended to the translation prompt. | Free-form text added to the LLM system prompt for every batch. |
| `-f, --force` | Allow overwriting an existing output file. | Without this flag, the CLI aborts if the output path exists. |
| `--non-interactive` | Disable prompts and automatic pauses. | Suitable for CI; still respects error thresholds. |
| `-v, --verbose` | Print detailed progress information. | Helpful for tracking segmentation and batches. |
| `--debug-provider` | Log full provider request/response payloads to stderr. | Equivalent env vars: `WORMHOLE_PROVIDER_DEBUG=1` or `WORMHOLE_DEBUG_PROVIDER=1`. |
| `--gui` | Launch the Tkinter-based configuration window. | Ideal for interactive runs; CLI-only flags such as `--verbose` still print to the console. |

### Error Handling Notes

- The input document is opened read-only and never overwritten.
- If the output file exists and `--force` is not supplied, Wormhole exits with a friendly message.
- Recoverable errors are retried automatically (up to three times per batch). After repeated failures, you can choose to continue, retry, or abort; in non-interactive mode the CLI continues until policy limits are exceeded.
- Irrecoverable errors (missing files, unsupported types, configuration issues) produce human-readable guidance and exit with a non-zero code.

## Custom Instructions

The `-i` / `--instructions` flag lets you append domain-specific guidance to the translation prompt sent to the LLM on every batch. This is useful when general-purpose translation is not enough and the source material requires specialised handling.

```bash
uv run python -m wormhole.cli contract.docx -t es \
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
wormhole contract.docx -t nl \
  --instructions "$(cat example-custom-instruction.md)"
```

Or paste it directly into the **Custom instructions** field in the GUI before running the translation.

## Working with Providers

The default OpenAI provider reads `OPENAI_API_KEY` from the environment. The adapter can be extended to support alternate providers while keeping the existing CLI contract intact. Provider debugging can be enabled via the `--debug-provider` flag or either `WORMHOLE_PROVIDER_DEBUG=1` or `WORMHOLE_DEBUG_PROVIDER=1` in the environment.

### Using a subscription instead of an API key

If you already pay for Claude, ChatGPT or GitHub Copilot, Wormhole can translate through the matching agent CLI. The CLI uses the login you already performed, so no API key is needed and usage counts against your subscription.

| Provider (`-p`) | CLI required | Sign in once with | Subscription used |
| --- | --- | --- | --- |
| `claude-code` (alias `claude`) | [Claude Code](https://claude.com/claude-code) (`claude`) | `claude`, then `/login` | Claude Pro / Max / Team |
| `codex` (alias `chatgpt`) | [Codex CLI](https://developers.openai.com/codex/cli) (`codex`) | `codex login` | ChatGPT Plus / Pro / Business |
| `copilot` (alias `github-copilot`) | [GitHub Copilot CLI](https://github.com/features/copilot/cli) (`copilot`) | `copilot login` | GitHub Copilot |

```bash
uv run python -m wormhole.cli input.docx -t es -p claude-code
uv run python -m wormhole.cli input.pptx -t fr -p codex
uv run python -m wormhole.cli input.xlsx -t de -p copilot -m claude-haiku-4.5
```

To make one of them the default (also for the GUI), set `LLM_PROVIDER=claude-code`, `codex` or `copilot` in `.env`.

How it works and what to expect:

- Each batch is one stateless, non-interactive CLI run (`claude -p`, `codex exec`, `copilot` prompt mode) in an empty temporary directory, with tools disabled or denied. Nothing from your projects is read and no session is saved.
- Wormhole removes `ANTHROPIC_API_KEY` / `ANTHROPIC_AUTH_TOKEN` (Claude Code) and `OPENAI_API_KEY` / `CODEX_API_KEY` (Codex) from the CLI's environment, because the CLIs would otherwise bill that API key instead of your subscription. An `OPENAI_API_KEY` in `.env` is therefore safe to keep.
- Starting a CLI costs a few seconds per batch. For large documents raise the batch size, e.g. `-b 8000`, to make fewer calls.
- `-m/--model` is passed to the CLI as-is (for example `sonnet`, `gpt-5.2`, `claude-haiku-4.5`); without it the CLI's own default model is used.

Optional environment variables:

| Variable | Purpose |
| --- | --- |
| `WORMHOLE_CLAUDE_MODEL`, `WORMHOLE_CODEX_MODEL`, `WORMHOLE_COPILOT_MODEL` | Default model for that provider when `--model` is not given. |
| `WORMHOLE_CLAUDE_BIN`, `WORMHOLE_CODEX_BIN`, `WORMHOLE_COPILOT_BIN` | Full path to the CLI when it is not on `PATH` (common when launching the GUI from a desktop shortcut). |
| `WORMHOLE_AGENT_TIMEOUT` | Seconds to wait for one batch (default `300`). |

### OpenAI Responses vs Legacy Completions

Wormhole ships with a single OpenAI adapter that understands two transport modes:

- **OpenAI / Azure OpenAI (Responses API)** — the default path, using OpenAI's Responses endpoint (and the Azure equivalent) for JSON-native output.
- **Legacy OpenAI (Completions API)** — an opt-in fallback for deployments that have not enabled the Responses API yet.

Select the correct backend through environment variables:

- `LLM_PROVIDER=openai` (default) uses `OPENAI_API_KEY`.
   - Optionally set `OPENAI_MODEL` to override the default model without passing `--model`.
- `LLM_PROVIDER=azure_openai` switches the same adapter to Azure OpenAI; provide:
  - `AZURE_OPENAI_API_KEY`
  - `AZURE_OPENAI_ENDPOINT`
  - `AZURE_OPENAI_API_VERSION`
  - `AZURE_OPENAI_DEPLOYMENT_NAME`
  - `AZURE_OPENAI_EMBEDDING_MODEL`

Usage examples:

```bash
# Responses API with OpenAI (default provider)
uv run python -m wormhole.cli input.docx -t es

# Responses API with Azure OpenAI
LLM_PROVIDER=azure_openai \
AZURE_OPENAI_API_KEY=... \
AZURE_OPENAI_ENDPOINT=https://your-endpoint.openai.azure.com \
AZURE_OPENAI_API_VERSION=2024-12-01-preview \
AZURE_OPENAI_DEPLOYMENT_NAME=gpt-4o \
uv run python -m wormhole.cli input.docx -t es

# Chat Completions via the legacy adapter
uv run python -m wormhole.cli input.docx -t es --provider legacy-openai
```

Choose the legacy adapter only when your account cannot access the Responses API; it emits the same JSON contract but leverages the Chat Completions endpoint behind the scenes.

## 🐧 Development Environment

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

Your project files are available at `/workspace` with all dependencies pre-configured. No local setup required.

## Principles of Participation

Everyone is invited and welcome to contribute: open issues, propose pull requests, share ideas, or help improve documentation.  
Participation is open to all, regardless of background or viewpoint.  

This project follows the [FOSS Pluralism Manifesto](./FOSS_PLURALISM_MANIFESTO.md),  
which affirms respect for people, freedom to critique ideas, and space for diverse perspectives.  


## License and Copyright

Copyright (c) 2025,2026 Iwan van der Kleijn

This project is licensed under the MIT License. See the [LICENSE](LICENSE) file for details.
