use crate::engines::{TranslationRequest, TranslationResult};
use openidea_plugin::{Error, HttpRequest, host};
use serde_json::{Value, json};

pub fn translate(req: &TranslationRequest) -> Result<TranslationResult, Error> {
    if !host::secret_is_set("deepl-api-key") {
        return Err(Error::Failed(
            "DeepL API Key is not configured. Please set 'deepl-api-key' in Settings › Plugins › Translation.".into(),
        ));
    }

    let use_pro = crate::engines::config_bool("deeplUsePro").unwrap_or(false);
    let url = if use_pro {
        "https://api.deepl.com/v2/translate"
    } else {
        "https://api-free.deepl.com/v2/translate"
    };

    let mut payload = json!({
        "text": [req.text],
        "target_lang": map_lang(&req.target_lang, false),
    });
    if req.source_lang != "auto" && !req.source_lang.is_empty() {
        payload["source_lang"] = json!(map_lang(&req.source_lang, true));
    }

    let body = serde_json::to_vec(&payload).map_err(|e| Error::Failed(e.to_string()))?;
    let resp = host::fetch(
        &HttpRequest::post(url, body)
            .header("Content-Type", "application/json")
            .header("Authorization", "DeepL-Auth-Key {{secret:deepl-api-key}}"),
    )?;

    if resp.status >= 400 {
        return Err(Error::Failed(format!("DeepL HTTP {}: {}", resp.status, resp.text())));
    }
    parse_response(&req.text, &resp.text())
}

fn map_lang(lang: &str, is_source: bool) -> String {
    match lang {
        "zh" | "zh-CN" => if is_source { "ZH".into() } else { "ZH-HANS".into() },
        "zh-TW" => if is_source { "ZH".into() } else { "ZH-HANT".into() },
        "en" => if is_source { "EN".into() } else { "EN-US".into() },
        other => other.to_uppercase(),
    }
}

pub fn parse_response(source_text: &str, body: &str) -> Result<TranslationResult, Error> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| Error::Failed(format!("DeepL parse error: {e}")))?;
    let first = v
        .get("translations")
        .and_then(|t| t.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| Error::Failed("DeepL returned no translations".into()))?;

    let translated_text = first
        .get("text")
        .and_then(|s| s.as_str())
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| Error::Failed("DeepL missing text".into()))?;
    let detected_source_lang = first
        .get("detected_source_language")
        .and_then(|s| s.as_str())
        .map(|s| s.to_lowercase());

    Ok(TranslationResult {
        engine: "deepl".into(),
        source_text: source_text.to_string(),
        translated_text,
        detected_source_lang,
        phonetic: None,
        definitions: Vec::new(),
        alternatives: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_deepl_response() {
        let json = r#"{"translations":[{"detected_source_language":"EN","text":"你好，世界"}]}"#;
        let res = parse_response("Hello, world", json).unwrap();
        assert_eq!(res.translated_text, "你好，世界");
        assert_eq!(res.detected_source_lang.as_deref(), Some("en"));
    }
}
