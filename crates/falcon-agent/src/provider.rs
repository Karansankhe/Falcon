//! Model providers. Three wire formats cover every supported service, and none
//! needs native computer-use or tool-calling support.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    Gemini,
    OpenAi,
    Anthropic,
}

#[derive(Debug, Clone)]
pub struct Provider {
    pub name: String,
    pub wire: Wire,
    pub model: String,
    pub base_url: String,
    key: Option<String>,
}

/// name, wire format, default base URL, key variable (None: no key needed).
pub const PROVIDERS: &[(&str, Wire, &str, Option<&str>)] = &[
    (
        "gemini",
        Wire::Gemini,
        "https://generativelanguage.googleapis.com",
        Some("GEMINI_API_KEY"),
    ),
    (
        "openai",
        Wire::OpenAi,
        "https://api.openai.com/v1",
        Some("OPENAI_API_KEY"),
    ),
    (
        "anthropic",
        Wire::Anthropic,
        "https://api.anthropic.com",
        Some("ANTHROPIC_API_KEY"),
    ),
    (
        "openrouter",
        Wire::OpenAi,
        "https://openrouter.ai/api/v1",
        Some("OPENROUTER_API_KEY"),
    ),
    (
        "deepseek",
        Wire::OpenAi,
        "https://api.deepseek.com",
        Some("DEEPSEEK_API_KEY"),
    ),
    ("ollama", Wire::OpenAi, "http://127.0.0.1:11434/v1", None),
    ("lmstudio", Wire::OpenAi, "http://127.0.0.1:1234/v1", None),
    ("vllm", Wire::OpenAi, "http://127.0.0.1:8000/v1", None),
    ("openai-compatible", Wire::OpenAi, "", None),
];

impl Provider {
    /// `spec` is `provider:model`. `lookup` returns a stored key or an
    /// environment value by variable name. `FALCON_BASE_URL` overrides the URL.
    pub fn new(spec: &str, lookup: &dyn Fn(&str) -> Option<String>) -> Result<Provider, String> {
        let (name, model) = spec
            .split_once(':')
            .filter(|(_, m)| !m.is_empty())
            .ok_or("write the model as provider:model, e.g. gemini:gemini-3.8-flash")?;
        let &(_, wire, url, variable) = PROVIDERS
            .iter()
            .find(|p| p.0 == name)
            .ok_or_else(|| format!("unknown provider `{name}`"))?;
        let base_url = lookup("FALCON_BASE_URL").unwrap_or_else(|| url.to_string());
        if base_url.is_empty() {
            return Err("set FALCON_BASE_URL for openai-compatible".into());
        }
        let key = match variable {
            Some(v) => Some(
                lookup(v)
                    .or_else(|| {
                        (name == "gemini")
                            .then(|| lookup("GOOGLE_API_KEY"))
                            .flatten()
                    })
                    .ok_or_else(|| format!("no API key: set {v} or save one in Settings"))?,
            ),
            None => lookup("FALCON_API_KEY"),
        };
        Ok(Provider {
            name: name.into(),
            wire,
            model: model.into(),
            base_url: base_url.trim_end_matches('/').into(),
            key,
        })
    }

    fn request(&self, system: &str, text: &str, media: Option<(&str, &[u8])>) -> (String, Value) {
        let media = media.map(|(mime, bytes)| (mime, STANDARD.encode(bytes)));
        match self.wire {
            Wire::Gemini => {
                let mut parts = vec![json!({ "text": text })];
                if let Some((mime, data)) = media {
                    parts.push(json!({ "inlineData": { "mimeType": mime, "data": data } }));
                }
                (
                    format!(
                        "{}/v1beta/models/{}:generateContent",
                        self.base_url, self.model
                    ),
                    json!({
                        "systemInstruction": { "parts": [{ "text": system }] },
                        "contents": [{ "role": "user", "parts": parts }],
                    }),
                )
            }
            Wire::OpenAi => {
                let mut content = vec![json!({ "type": "text", "text": text })];
                if let Some((mime, data)) = media {
                    let url = format!("data:{mime};base64,{data}");
                    content.push(json!({ "type": "image_url", "image_url": { "url": url } }));
                }
                (
                    format!("{}/chat/completions", self.base_url),
                    json!({ "model": self.model, "messages": [
                        { "role": "system", "content": system },
                        { "role": "user", "content": content },
                    ] }),
                )
            }
            Wire::Anthropic => {
                let mut content = vec![json!({ "type": "text", "text": text })];
                if let Some((mime, data)) = media {
                    content.push(json!({ "type": "image",
                        "source": { "type": "base64", "media_type": mime, "data": data } }));
                }
                (
                    format!("{}/v1/messages", self.base_url),
                    json!({ "model": self.model, "max_tokens": 2048, "system": system,
                        "messages": [{ "role": "user", "content": content }] }),
                )
            }
        }
    }

    fn reply(&self, body: &Value) -> Option<String> {
        let joined = |parts: &Value| -> Option<String> {
            let text: String = parts
                .as_array()?
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect();
            (!text.is_empty()).then_some(text)
        };
        match self.wire {
            Wire::Gemini => joined(&body["candidates"][0]["content"]["parts"]),
            Wire::OpenAi => body["choices"][0]["message"]["content"]
                .as_str()
                .map(Into::into),
            Wire::Anthropic => joined(&body["content"]),
        }
    }

    /// Send one turn, retrying rate limits and server errors.
    pub fn complete(
        &self,
        system: &str,
        text: &str,
        media: Option<(&str, &[u8])>,
    ) -> Result<String, String> {
        let (url, body) = self.request(system, text, media);
        let local = url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost");
        let mut config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60)))
            .http_status_as_error(false)
            .max_redirects(0);
        if local {
            config = config.proxy(None);
        }
        let agent: ureq::Agent = config.build().into();
        let mut last = String::new();
        for attempt in 0..3u64 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_secs(attempt * 4));
            }
            let mut request = agent.post(&url);
            if let Some(key) = &self.key {
                request = match self.wire {
                    Wire::Gemini => request.header("x-goog-api-key", key),
                    Wire::OpenAi => request.header("authorization", &format!("Bearer {key}")),
                    Wire::Anthropic => request
                        .header("x-api-key", key)
                        .header("anthropic-version", "2023-06-01"),
                };
            }
            match request.send_json(&body) {
                Ok(mut response) => {
                    let status = response.status().as_u16();
                    let value: Value = response.body_mut().read_json().unwrap_or(Value::Null);
                    if status == 200 {
                        return self
                            .reply(&value)
                            .ok_or_else(|| format!("{} returned no text", self.name));
                    }
                    let message = value["error"]["message"].as_str().unwrap_or("no details");
                    last = format!("{} error {status}: {message}", self.name);
                    if !matches!(status, 429 | 500 | 502 | 503 | 529) {
                        break;
                    }
                }
                Err(e) => last = format!("cannot reach {}: {e}", self.name),
            }
        }
        Err(last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_provider_builds_a_request_and_reads_its_reply() {
        let lookup = |v: &str| (v != "FALCON_BASE_URL").then(|| "k".to_string());
        for &(name, wire, url, _) in PROVIDERS.iter().filter(|p| !p.2.is_empty()) {
            let p = Provider::new(&format!("{name}:m"), &lookup).unwrap();
            let (to, body) = p.request("s", "t", Some(("image/png", b"x")));
            assert!(to.starts_with(url), "{to}");
            assert!(
                body.to_string().contains("eA=="),
                "image missing for {name}"
            );
            let reply = match wire {
                Wire::Gemini => json!({"candidates":[{"content":{"parts":[{"text":"ok"}]}}]}),
                Wire::OpenAi => json!({"choices":[{"message":{"content":"ok"}}]}),
                Wire::Anthropic => json!({"content":[{"type":"text","text":"ok"}]}),
            };
            assert_eq!(p.reply(&reply).as_deref(), Some("ok"));
        }
        assert!(Provider::new("openai:m", &|_| None).is_err());
        assert!(Provider::new("ollama:m", &|_| None).is_ok());
    }
}
