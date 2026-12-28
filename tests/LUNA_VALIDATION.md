# GPT-6 Luna migration — 2026-12-28

Workstation: iwk-HX90. Recreated the project-local virtual environment using
the already-installed CPython 3.13.13 and the unchanged uv.lock. uv pip check
confirmed all 22 installed packages compatible. No Python runtime downloaded.

Offline validation: six unittest tests passed, including synthetic DOCX and PPTX
translation with the mocked Responses API and checks for preserved bold runs,
layout geometry, correct text, and model selection. Explicit environment and CLI
model overrides, legacy adapter parameters, and Azure deployment settings were
also checked. CLI help succeeds.

The first live synthetic DOCX attempt was rejected by the project's configured
OpenAI key (401 invalid_api_key); no successful completion or translation was
established. The existing application's retry behavior made three rejected
requests. The manual smoke test now stops on the first API error. No existing
documents or credentials were submitted to another provider. No successful
model usage was recorded.

Reproduce offline with the chosen Python interpreter:

    python -B -m unittest discover -s tests -v

To run the opt-in paid synthetic DOCX/PPTX/legacy validation with a valid project
key, use:

    PYTHONPATH=. python -B tests/manual_luna_smoke.py --live

Live requests are limited to three, each capped at 600 output tokens without SDK
retries. Do not treat a zero CLI exit status alone as translation success.
