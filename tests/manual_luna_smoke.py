"""Opt-in live translation smoke test. Never sends existing user documents.

From the repo using the chosen interpreter:
  PYTHONPATH=. OPENAI_MODEL=gpt-6-luna python -B tests/manual_luna_smoke.py --live
"""
import argparse
import json
import os
import re
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from unittest.mock import patch

from docx import Document
from dotenv import load_dotenv
from openai import APIError, OpenAI
from pptx import Presentation
from pptx.util import Inches
from wormhole.cli import main
from wormhole.providers import OpenAITranslationProvider


def run():
    parser = argparse.ArgumentParser()
    parser.add_argument("--live", action="store_true", required=True)
    parser.parse_args()
    load_dotenv(Path.cwd() / ".env")
    assert (os.getenv("OPENAI_MODEL") or OpenAITranslationProvider.DEFAULT_MODEL) == "gpt-6-luna"
    assert (os.getenv("LLM_PROVIDER") or "openai") == "openai"
    client = OpenAI(api_key=os.environ["OPENAI_API_KEY"], max_retries=0, timeout=60)
    assert client.base_url.host == "api.openai.com"
    calls = []

    def reserve(kw):
        assert kw["model"] == "gpt-6-luna"
        assert len(calls) < 3 and len(json.dumps(kw, ensure_ascii=False)) < 6000
        calls.append({"model": kw["model"]})

    def responses(**kw):
        reserve(kw)
        try:
            result = client.responses.create(**kw, max_output_tokens=600)
        except APIError as exc:
            raise SystemExit(f"API request failed: {type(exc).__name__}, status {getattr(exc, 'status_code', None)}; no retry") from None
        u = result.usage
        calls[-1].update(endpoint="responses", input=u.input_tokens, output=u.output_tokens, total=u.total_tokens)
        assert result.status == "completed"
        return result

    def legacy(**kw):
        reserve(kw)
        try:
            result = client.chat.completions.create(**kw, max_completion_tokens=600)
        except APIError as exc:
            raise SystemExit(f"API request failed: {type(exc).__name__}, status {getattr(exc, 'status_code', None)}; no retry") from None
        u = result.usage
        calls[-1].update(endpoint="chat", input=u.prompt_tokens, output=u.completion_tokens, total=u.total_tokens)
        assert result.choices[0].finish_reason == "stop"
        return result

    bounded = SimpleNamespace(
        responses=SimpleNamespace(create=responses),
        chat=SimpleNamespace(completions=SimpleNamespace(create=legacy)),
    )
    try:
        with TemporaryDirectory(prefix="wormhole-luna-") as tmp:
            root = Path(tmp)
            doc = Document()
            p = doc.add_paragraph()
            p.add_run("El presupuesto").bold = True
            p.add_run(" es de 240 EUR. No aprobamos la compra.")
            source = root / "source.docx"
            doc.save(source)
            ppt = Presentation()
            slide = ppt.slides.add_slide(ppt.slide_layouts[6])
            shape = slide.shapes.add_textbox(Inches(1), Inches(1), Inches(7), Inches(1))
            run = shape.text_frame.paragraphs[0].add_run()
            run.text = "Elena Ruiz confirmó 17 unidades."
            run.font.bold = True
            slide_source = root / "source.pptx"
            ppt.save(slide_source)
            with patch("openai.OpenAI", return_value=bounded):
                for label, src, flags in [
                    ("default-docx", source, []),
                    ("default-pptx", slide_source, []),
                    ("legacy-docx", source, ["--provider", "legacy-openai"]),
                ]:
                    out = root / (label + src.suffix)
                    code = main([str(src), "-o", str(out), "-s", "es", "-t", "en", "--non-interactive", *flags])
                    assert code == 0 and out.is_file(), f"{label} failure"
                    if src.suffix == ".docx":
                        result = Document(out).paragraphs[0]
                        text = result.text
                        assert len(result.runs) == 2 and result.runs[0].bold is True
                        assert "240" in text and "budget" in text.lower() and bool(re.search(r"not (?:yet )?approv|didn.t approve|was not approved", text, re.I)), text
                    else:
                        result = Presentation(out).slides[0].shapes[0]
                        text = result.text
                        assert (result.left, result.top, result.width, result.height) == (shape.left, shape.top, shape.width, shape.height)
                        assert result.text_frame.paragraphs[0].runs[0].font.bold is True
                        assert "Elena Ruiz" in text and "17" in text and "unit" in text.lower(), text
                    print("PASS", label, text, flush=True)
            assert Document(source).paragraphs[0].text == "El presupuesto es de 240 EUR. No aprobamos la compra."
    finally:
        print("API usage:", json.dumps(calls), flush=True)


if __name__ == "__main__":
    run()
