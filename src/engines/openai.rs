use crate::engines::{TranslationRequest, TranslationResult};
use openidea_plugin::{Error, HttpRequest, host};
use serde_json::{Value, json};

pub fn translate(req: &TranslationRequest) -> Result<TranslationResult, Error> {
    let base_url = crate::engines::config_string("openaiBaseUrl")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "https://api.openai.com/v1".into());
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

    let resp = host::fetch(&http_req)?;
    if resp.status >= 400 {
        return Err(Error::Failed(format!("OpenAI/LLM HTTP {}: {}", resp.status, resp.text())));
    }
    parse_response(&req.text, &resp.text())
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
}
