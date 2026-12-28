"""Offline DOCX/PPTX integration checks with synthetic input and mocked Responses API."""
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from docx import Document
from pptx import Presentation
from pptx.util import Inches
from wormhole.cli import execute_translation


class CLIIntegrationTests(unittest.TestCase):
    def test_synthetic_documents_translate_with_luna_and_preserve_layout(self):
        requests = []
        def response(**kw):
            requests.append(kw)
            data = json.loads(kw["input"][-1]["content"][0]["text"])
            items = []
            for entry in data["segments"]:
                text = entry["text"]
                for source, target in [
                    ("El presupuesto", "The budget"),
                    (" es de 240 EUR. No aprobamos la compra.", " is 240 EUR. We did not approve the purchase."),
                    ("Elena Ruiz confirmó 17 unidades.", "Elena Ruiz confirmed 17 units."),
                ]:
                    text = text.replace(source, target)
                items.append({"id": entry["id"], "translated": text})
            return SimpleNamespace(output_text=json.dumps({"translations": items}))

        client = SimpleNamespace(responses=SimpleNamespace(create=response))
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            doc = Document()
            paragraph = doc.add_paragraph()
            paragraph.add_run("El presupuesto").bold = True
            paragraph.add_run(" es de 240 EUR. No aprobamos la compra.")
            source_doc = root / "source.docx"
            doc.save(source_doc)
            ppt = Presentation()
            slide = ppt.slides.add_slide(ppt.slide_layouts[6])
            shape = slide.shapes.add_textbox(Inches(1), Inches(1), Inches(7), Inches(1))
            run = shape.text_frame.paragraphs[0].add_run()
            run.text = "Elena Ruiz confirmó 17 unidades."
            run.font.bold = True
            source_slide = root / "source.pptx"
            ppt.save(source_slide)
            with patch.dict(os.environ, {"OPENAI_API_KEY": "test-key"}, clear=True):
                with patch("openai.OpenAI", return_value=client):
                    for source in (source_doc, source_slide):
                        out = source.with_stem("translated")
                        code, summary, msg = execute_translation(
                            input_file=str(source), output_file=str(out), target_language="en",
                            source_language="es", provider=None, model=None, batch_guidance=2000,
                            force_overwrite=False, non_interactive=True, verbose=False,
                            provider_debug=False)
                        self.assertEqual(code, 0, msg)
                        self.assertEqual(summary.translated_units, summary.total_units)
                        self.assertEqual(summary.skipped_units, 0)
                        if source.suffix == ".docx":
                            p = Document(out).paragraphs[0]
                            self.assertEqual(p.text, "The budget is 240 EUR. We did not approve the purchase.")
                            self.assertTrue(p.runs[0].bold)
                        else:
                            box = Presentation(out).slides[0].shapes[0]
                            self.assertEqual(box.text, "Elena Ruiz confirmed 17 units.")
                            self.assertTrue(box.text_frame.paragraphs[0].runs[0].font.bold)
                            self.assertEqual((box.left, box.top, box.width, box.height),
                                             (shape.left, shape.top, shape.width, shape.height))
        self.assertEqual(len(requests), 2)
        self.assertTrue(all(r["model"] == "gpt-6-luna" for r in requests))
