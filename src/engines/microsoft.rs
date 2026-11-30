use crate::crypto::url_encode;
use crate::engines::{TranslationRequest, TranslationResult};
use openidea_plugin::{Error, HttpRequest, host};
use serde_json::{Value, json};

pub fn translate(req: &TranslationRequest) -> Result<TranslationResult, Error> {
    let tl = url_encode(map_lang(&req.target_lang));
    let sl = if req.source_lang == "auto" || req.source_lang.is_empty() {
        String::new()
    } else {
        format!("&from={}", url_encode(map_lang(&req.source_lang)))
    };

    let body = serde_json::to_vec(&json!([{ "Text": req.text }]))
        .map_err(|e| Error::Failed(e.to_string()))?;

    let use_azure = host::secret_is_set("microsoft-api-key");
    let resp = if use_azure {
        let region = crate::engines::config_string("microsoftRegion")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "global".into());
        let url = format!(
            "https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&to={tl}{sl}"
        );
        host::fetch(
            &HttpRequest::post(&url, body)
                .header("Content-Type", "application/json")
                .header("Ocp-Apim-Subscription-Key", "{{secret:microsoft-api-key}}")
                .header("Ocp-Apim-Subscription-Region", &region),
        )?
    } else {
        let token_resp = host::fetch(&HttpRequest::get("https://edge.microsoft.com/translate/auth"))?;
        if token_resp.status >= 400 {
            return Err(Error::Failed(format!(
                "Microsoft Edge auth HTTP {}",
                token_resp.status
            )));
        }
        let token = token_resp.text().trim().to_string();
        let url = format!(
            "https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&to={tl}{sl}"
        );
        host::fetch(
            &HttpRequest::post(&url, body)
                .header("Content-Type", "application/json")
                .header("Authorization", &format!("Bearer {token}")),
        )?
    };

    if resp.status >= 400 {
        return Err(Error::Failed(format!(
            "Microsoft Translator HTTP {}: {}",
            resp.status,
            resp.text()
        )));
    }

    parse_response(&req.text, &resp.text())
}

fn map_lang(lang: &str) -> &str {
    match lang {
        "zh-CN" | "zh" => "zh-Hans",
        "zh-TW" => "zh-Hant",
        other => other,
    }
}

pub fn parse_response(source_text: &str, body: &str) -> Result<TranslationResult, Error> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| Error::Failed(format!("Microsoft Translator parse error: {e}")))?;

    let first = v
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| Error::Failed("Microsoft Translator empty response".into()))?;

    let translated_text = first
        .get("translations")
        .and_then(|t| t.as_array())
        .and_then(|a| a.first())
        .and_then(|item| item.get("text"))
        .and_then(|s| s.as_str())
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| Error::Failed("Microsoft Translator missing text".into()))?;

    let detected_source_lang = first
        .get("detectedLanguage")
        .and_then(|d| d.get("language"))
        .and_then(|s| s.as_str())
        .map(|s| s.to_string());

    Ok(TranslationResult {
        engine: "microsoft".into(),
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
    fn parses_microsoft_response() {
        let json = r#"[{"detectedLanguage":{"language":"en","score":1.0},"translations":[{"text":"世界","to":"zh-Hans"}]}]"#;
        let res = parse_response("world", json).unwrap();
        assert_eq!(res.translated_text, "世界");
        assert_eq!(res.detected_source_lang.as_deref(), Some("en"));
    }
}
