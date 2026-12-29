use super::{Settings, parse_reply};
use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    Client, Url,
    header::{HeaderMap, HeaderValue},
};
use serde_json::{Value, json};
use std::time::Duration;

pub struct Http {
    client: Client,
    url: Url,
    pub model: String,
    legacy: bool,
    azure: bool,
}

impl Http {
    pub fn new(s: &Settings, override_model: Option<&str>, legacy: bool) -> Result<Self> {
        Self::with_timeout(s, override_model, legacy, Duration::from_secs(300))
    }

    fn with_timeout(
        s: &Settings,
        override_model: Option<&str>,
        legacy: bool,
        timeout: Duration,
    ) -> Result<Self> {
        let azure = matches!(
            s.get("LLM_PROVIDER")
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
                .replace('_', "-")
                .as_str(),
            "azure-openai" | "azure-open-ai"
        );
        let need = |key: &str| s.get(key).with_context(|| format!("Missing {key}"));
        let (endpoint, model, header, token) = if azure {
            (
                need("AZURE_OPENAI_ENDPOINT")?,
                need("AZURE_OPENAI_DEPLOYMENT_NAME")?,
                "api-key",
                need("AZURE_OPENAI_API_KEY")?.to_owned(),
            )
        } else {
            (
                s.get("OPENAI_BASE_URL")
                    .unwrap_or("https://api.openai.com/v1"),
                s.get("OPENAI_MODEL").unwrap_or("gpt-6-luna"),
                "authorization",
                format!("Bearer {}", need("OPENAI_API_KEY")?),
            )
        };
        let model = override_model.unwrap_or(model).to_owned();
        s.confirm(if azure {
            "AZURE_OPENAI_ENDPOINT"
        } else {
            "OPENAI_BASE_URL"
        })?;
        let mut url = Url::parse(endpoint).context("Invalid provider endpoint")?;
        let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        ensure!(
            (url.scheme() == "https" || (url.scheme() == "http" && local))
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "Provider URL must use HTTPS or loopback HTTP and contain no credentials or query"
        );
        {
            let mut path = url
                .path_segments_mut()
                .map_err(|_| anyhow::anyhow!("Invalid endpoint path"))?;
            path.pop_if_empty();
            if azure {
                path.push("openai");
                if legacy {
                    path.push("deployments").push(&model);
                }
            }
            if legacy {
                path.push("chat").push("completions");
            } else {
                path.push("responses");
            }
        }
        if azure {
            url.query_pairs_mut()
                .append_pair("api-version", need("AZURE_OPENAI_API_VERSION")?);
        }
        let mut headers = HeaderMap::new();
        let mut secret = HeaderValue::from_str(&token).context("Invalid API key format")?;
        secret.set_sensitive(true);
        headers.insert(header, secret);
        let mut builder = Client::builder();
        if local {
            // Keep local tests and local inference independent of proxy settings.
            builder = builder.no_proxy();
        }
        let client = builder
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(timeout)
            .build()?;
        Ok(Self {
            client,
            url,
            model,
            legacy,
            azure,
        })
    }
    fn request(&self, system: &str, payload: &str) -> Value {
        let mut request = if self.legacy {
            json!({"model":self.model,"temperature":0,"messages":[
                {"role":"system","content":system},{"role":"user","content":payload}]})
        } else {
            json!({"model":self.model,"input":[
                {"role":"system","content":[{"type":"input_text","text":system}]},
                {"role":"user","content":[{"type":"input_text","text":payload}]}]})
        };
        if !self.azure && self.model == "gpt-6-luna" {
            if self.legacy {
                request["reasoning_effort"] = json!("none")
            } else {
                request["reasoning"] = json!({"effort":"none"})
            }
        }
        request
    }
    pub async fn send(&self, system: &str, payload: &str) -> Result<Value> {
        let request = self.request(system, payload);
        let response = self
            .client
            .post(self.url.clone())
            .json(&request)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    anyhow::anyhow!("Provider timed out")
                } else {
                    anyhow::anyhow!("Could not reach provider")
                }
            })?;
        ensure!(
            response.status().is_success(),
            "Provider returned HTTP {}",
            response.status()
        );
        let reply = response
            .json::<Value>()
            .await
            .map_err(|_| anyhow::anyhow!("Invalid provider response"))?;
        extract(&reply, self.legacy)
    }
}

fn unwrap_value(v: &Value) -> &Value {
    v.get("value").unwrap_or(v)
}
fn extract(v: &Value, legacy: bool) -> Result<Value> {
    if legacy {
        for choice in v["choices"].as_array().into_iter().flatten() {
            ensure!(
                choice["finish_reason"].is_null() || choice["finish_reason"] == "stop",
                "Incomplete Chat Completions output"
            );
            let content = unwrap_value(&choice["message"]["content"]);
            if let Some(parts) = content.as_array() {
                let text = parts
                    .iter()
                    .filter_map(|p| unwrap_value(&p["text"]).as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                if !text.is_empty() {
                    return parse_reply(&text);
                }
            }
            if let Some(s) = content.as_str().or_else(|| choice["text"].as_str()) {
                return parse_reply(s);
            }
        }
    } else {
        ensure!(v["status"] != "incomplete", "Incomplete Responses output");
        for item in v["output"].as_array().into_iter().flatten() {
            for part in item["content"].as_array().into_iter().flatten() {
                let structured = unwrap_value(&part["json"]);
                if structured.is_object() || structured.is_array() {
                    return Ok(structured.clone());
                }
                if let Some(s) = unwrap_value(&part["text"]).as_str()
                    && let Ok(value) = parse_reply(s)
                {
                    return Ok(value);
                }
            }
        }
        if let Some(s) = unwrap_value(&v["output_text"]).as_str() {
            return parse_reply(s);
        }
    }
    bail!("Empty or unrecognised provider reply")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn stalled_http_response_times_out() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.server_addr());
        let settings = Settings::from_pairs([
            ("OPENAI_API_KEY", "offline"),
            ("OPENAI_BASE_URL", base.as_str()),
        ]);
        let backend =
            Http::with_timeout(&settings, None, false, Duration::from_millis(300)).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let result = runtime.block_on(backend.send("test", "{}"));
        assert!(result.unwrap_err().to_string().contains("timed out"));
        // Accepting the request without replying also verifies that the timeout
        // belongs to the provider, rather than a connection error.
        assert!(server.try_recv().unwrap().is_some());
    }

    /// A separately gated, bounded version of the legacy Luna smoke check.
    /// No path, recording or document is read by this test.
    #[test]
    #[ignore = "paid live check, requires WORMHOLE_LIVE_LUNA=yes and OPENAI_API_KEY"]
    fn live_luna() -> Result<()> {
        ensure!(
            env::var("WORMHOLE_LIVE_LUNA").as_deref() == Ok("yes"),
            "Live check disabled"
        );
        ensure!(
            env::var("LLM_PROVIDER").unwrap_or_else(|_| "openai".into()) == "openai"
                && env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-6-luna".into()) == "gpt-6-luna"
                && env::var("OPENAI_BASE_URL")
                    .unwrap_or_else(|_| "https://api.openai.com/v1".into())
                    == "https://api.openai.com/v1",
            "Live test requires the default OpenAI endpoint and model"
        );
        let key = env::var("OPENAI_API_KEY")?;
        let settings = Settings::from_pairs([("OPENAI_API_KEY", key.as_str())]);
        let word = r#"<run id="a">El presupuesto</run><run id="b"> es de 240 EUR. No aprobamos la compra.</run>"#;
        let slide = "Elena Ruiz confirmó 17 unidades.";
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        for (legacy, input) in [(false, word), (false, slide), (true, word)] {
            let backend = Http::new(&settings, None, legacy)?;
            let payload = json!({"target_language":"en","source_language":"es","segments":[{"id":"x","text":input}]});
            let mut request = backend.request(super::super::PROMPT, &payload.to_string());
            request[if legacy {
                "max_completion_tokens"
            } else {
                "max_output_tokens"
            }] = json!(600);
            ensure!(
                request.to_string().len() < 6000,
                "Oversized smoke test request"
            );
            let reply = rt.block_on(async {
                backend
                    .client
                    .post(backend.url)
                    .json(&request)
                    .timeout(Duration::from_secs(60))
                    .send()
                    .await?
                    .error_for_status()?
                    .json::<Value>()
                    .await
            })?;
            ensure!(
                if legacy {
                    reply["choices"][0]["finish_reason"] == "stop"
                } else {
                    reply["status"] == "completed"
                },
                "Incomplete response"
            );
            let data = extract(&reply, legacy)?;
            let result = &data["translations"][0];
            ensure!(result["id"] == "x", "Segment ID missing");
            let text = result["translated"]
                .as_str()
                .context("Translation missing")?
                .to_lowercase();
            if input == word {
                ensure!(
                    text.contains("budget")
                        && text.contains("240")
                        && text.contains("approv")
                        && (text.contains("not") || text.contains("n't"))
                        && text.contains("id=\"a\"")
                        && text.contains("id=\"b\""),
                    "Check the amount, run IDs and negation"
                );
            } else {
                ensure!(
                    text.contains("elena ruiz") && text.contains("17") && text.contains("unit"),
                    "Check name and quantity"
                );
            }
            eprintln!(
                "Verified synthetic text. Tokens used: {}",
                reply["usage"]["total_tokens"]
            );
        }
        Ok(())
    }
}
