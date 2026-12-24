use crate::engines::{TranslationRequest, TranslationResult};
use openidea_plugin::{Error, HttpRequest, host};
use serde_json::{Value, json};

pub fn translate(req: &TranslationRequest) -> Result<TranslationResult, Error> {
    let base_url = crate::engines::openai_base_url();
    let model = crate::engines::config_string("openaiModel")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "gpt-4o-mini".into());

    let custom_prompt = crate::engines::config_string("openaiSystemPrompt").unwrap_or_default();
    let system_prompt = if !custom_prompt.trim().is_empty() {
        custom_prompt
    } else {
        format!(
            "You are a professional software engineering translator. Translate the user's text from {} to {}. Return ONLY the translated text without explanations or markdown fences.",
            if req.source_lang == "auto" { "the detected source language" } else { &req.source_lang },
            req.target_lang
        )
    };

    let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let payload = json!({
        "model": model,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": req.text }
        ]
    });

    let body = serde_json::to_vec(&payload).map_err(|e| Error::Failed(e.to_string()))?;
    let mut http_req = HttpRequest::post(&endpoint, body).header("Content-Type", "application/json");
    if host::secret_is_set("openai-api-key") {
        http_req = http_req.header("Authorization", "Bearer {{secret:openai-api-key}}");
    }

    let resp = host::fetch(&http_req).map_err(enhance_openai_fetch_error)?;
    if resp.status >= 400 {
        return Err(Error::Failed(format!("OpenAI/LLM HTTP {}: {}", resp.status, resp.text())));
    }
    parse_response(&req.text, &resp.text())
}

fn enhance_openai_fetch_error(err: Error) -> Error {
    let is_http_denied = match &err {
        Error::Denied(cap) => cap.starts_with("net.http:"),
        Error::Failed(msg) => msg.contains("net.http:"),
        _ => false,
    };
    if is_http_denied {
        Error::Failed(format!(
            "{err}. For non-loopback HTTP endpoints, configure and apply API Base URL in Settings › Translation › Engines, approve the unencrypted connection prompt, and ensure the optional `net.http:setting:openaiBaseUrl` permission is enabled in Settings › Plugins › Translation."
        ))
    } else {
        err
    }
}

pub fn parse_response(source_text: &str, body: &str) -> Result<TranslationResult, Error> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| Error::Failed(format!("OpenAI/LLM parse error: {e}")))?;
    if let Some(err) = v.get("error") {
        let msg = err
            .get("message")
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| err.to_string());
        return Err(Error::Failed(format!("OpenAI/LLM error: {msg}")));
    }
    let content = v
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|a| a.first())
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|s| s.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Failed("OpenAI/LLM missing message content".into()))?;

    Ok(TranslationResult {
        engine: "openai".into(),
        source_text: source_text.to_string(),
        translated_text: content,
        detected_source_lang: None,
        phonetic: None,
        definitions: Vec::new(),
        alternatives: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openai_response() {
        let json = r#"{"choices":[{"message":{"content":"用户配置服务"}}]}"#;
        let res = parse_response("user profile service", json).unwrap();
        assert_eq!(res.translated_text, "用户配置服务");
    }

    #[test]
    fn surfaces_openai_error_object_and_rejects_empty_translation() {
        let err = parse_response("hello", r#"{"error":{"message":"invalid api key"}}"#).unwrap_err();
        assert!(err.to_string().contains("invalid api key"));

        let empty = parse_response("hello", r#"{"choices":[{"message":{"content":"   "}}]}"#).unwrap_err();
        assert!(empty.to_string().contains("missing message content"));
    }

    #[test]
    fn uses_native_openai_base_url_exclusively_and_supports_granted_http_host() {
        use openidea_plugin::{HttpResponse, mock::MockHost};
        use std::sync::{Arc, Mutex};

        let host = MockHost::install().with_capabilities(&["storage", "net.http:llm.example.com"]);
        // Stale value left in plugin storage from v0.2.0 must be ignored.
        host::storage::set("cfg.openaiBaseUrl", "https://stale.example.com/v1").unwrap();
        host.set_setting("openaiBaseUrl", "\"http://llm.example.com/v1/\"");

        let seen_url = Arc::new(Mutex::new(None));
        let seen_ref = Arc::clone(&seen_url);
        host.on_fetch(move |req| {
            *seen_ref.lock().unwrap() = Some(req.url.clone());
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"{"choices":[{"message":{"content":"你好"}}]}"#.as_bytes().to_vec(),
            })
        });

        let req = TranslationRequest {
            text: "hello".into(),
            source_lang: "en".into(),
            target_lang: "zh-CN".into(),
        };
        let res = translate(&req).unwrap();
        assert_eq!(res.translated_text, "你好");
        assert_eq!(
            seen_url.lock().unwrap().as_deref(),
            Some("http://llm.example.com/v1/chat/completions")
        );
    }

    #[test]
    fn explains_how_to_grant_denied_http_endpoint() {
        let err = enhance_openai_fetch_error(Error::Denied("net.http:llm.example.com".into()));
        let msg = err.to_string();
        assert!(msg.contains("net.http:llm.example.com"));
        assert!(msg.contains("Settings › Translation › Engines"));
        assert!(msg.contains("net.http:setting:openaiBaseUrl"));

        let err2 = enhance_openai_fetch_error(Error::Failed(
            "permission net.http:llm.example.com was not granted".into(),
        ));
        assert!(err2.to_string().contains("Settings › Translation › Engines"));

        let other = enhance_openai_fetch_error(Error::Denied("net:api.openai.com".into()));
        assert_eq!(other, Error::Denied("net:api.openai.com".into()));
    }
}
