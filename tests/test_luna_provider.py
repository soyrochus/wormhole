import json
import os
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

from wormhole.providers import OpenAITranslationProvider, LegacyOpenAITranslationProvider
from wormhole.structures import TextSegment


class LunaProviderTests(unittest.TestCase):
    def setUp(self):
        self.payload = json.dumps({"translations": [{"id": "p1", "translated": "Hola"}]})
        self.client = Mock()
        self.client.responses.create.return_value = SimpleNamespace(output_text=self.payload)
        self.client.chat.completions.create.return_value = SimpleNamespace(
            choices=[SimpleNamespace(message=SimpleNamespace(content=self.payload))]
        )
        self.segments = [TextSegment("p1", "u1", "Hello", 0)]

    def check_translation(self, provider, override=None):
        self.assertEqual(provider.translate(self.segments, source_language="en",
                                            target_language="es", model=override), {"p1": "Hola"})

    def test_default_responses_luna(self):
        with patch.dict(os.environ, {"OPENAI_API_KEY": "test-key"}, clear=True):
            with patch("openai.OpenAI", return_value=self.client):
                self.check_translation(OpenAITranslationProvider())
        kwargs = self.client.responses.create.call_args.kwargs
        self.assertEqual(kwargs["model"], "gpt-6-luna")
        self.assertEqual(kwargs["reasoning"], {"effort": "none"})

    def test_explicit_environment_model(self):
        with patch.dict(os.environ, {"OPENAI_API_KEY": "test-key", "OPENAI_MODEL": "gpt-5.2"}, clear=True):
            with patch("openai.OpenAI", return_value=self.client):
                self.check_translation(OpenAITranslationProvider())
        kwargs = self.client.responses.create.call_args.kwargs
        self.assertEqual(kwargs["model"], "gpt-5.2")
        self.assertNotIn("reasoning", kwargs)

    def test_explicit_cli_model_wins(self):
        with patch.dict(os.environ, {"OPENAI_API_KEY": "test-key", "OPENAI_MODEL": "gpt-5.2"}, clear=True):
            with patch("openai.OpenAI", return_value=self.client):
                self.check_translation(OpenAITranslationProvider(), "gpt-6-luna")
        self.assertEqual(self.client.responses.create.call_args.kwargs["model"], "gpt-6-luna")

    def test_legacy_luna_temperature_compatibility(self):
        with patch.dict(os.environ, {"OPENAI_API_KEY": "test-key"}, clear=True):
            with patch("openai.OpenAI", return_value=self.client):
                self.check_translation(LegacyOpenAITranslationProvider())
        kwargs = self.client.chat.completions.create.call_args.kwargs
        self.assertEqual(kwargs["model"], "gpt-6-luna")
        self.assertEqual(kwargs["reasoning_effort"], "none")
        self.assertEqual(kwargs["temperature"], 0)

    def test_azure_deployment_unaffected(self):
        env = {"LLM_PROVIDER": "azure_openai", "AZURE_OPENAI_API_KEY": "test-key",
               "AZURE_OPENAI_ENDPOINT": "https://example.invalid",
               "AZURE_OPENAI_API_VERSION": "test", "AZURE_OPENAI_DEPLOYMENT_NAME": "gpt-6-luna"}
        with patch.dict(os.environ, env, clear=True):
            with patch("openai.AzureOpenAI", return_value=self.client):
                self.check_translation(OpenAITranslationProvider())
        kwargs = self.client.responses.create.call_args.kwargs
        self.assertEqual(kwargs["model"], "gpt-6-luna")
        self.assertNotIn("reasoning", kwargs)
