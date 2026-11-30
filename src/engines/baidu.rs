use crate::crypto::{md5_hex, url_encode};
use crate::engines::{TranslationRequest, TranslationResult};
use openidea_plugin::{Error, HttpRequest, host};
use serde_json::Value;

pub fn translate(req: &TranslationRequest) -> Result<TranslationResult, Error> {
    let app_id = crate::engines::config_string("baiduAppId").unwrap_or_default();
    let app_secret = crate::engines::config_string("baiduAppSecret").unwrap_or_default();
    if app_id.trim().is_empty() || app_secret.trim().is_empty() {
        return Err(Error::Failed(
            "Baidu App ID and App Secret must be configured in Settings › Plugins › Translation › Engines.".into(),
        ));
    }

    let salt = "1435660288";
    let sign_raw = format!("{app_id}{}{salt}{app_secret}", req.text);
    let sign = md5_hex(sign_raw.as_bytes());
    let from = map_lang(&req.source_lang);
    let to = map_lang(&req.target_lang);

    let form = format!(
        "q={}&from={}&to={}&appid={}&salt={}&sign={}",
        url_encode(&req.text),
        url_encode(from),
        url_encode(to),
        url_encode(&app_id),
        salt,
        sign,
    );

    let resp = host::fetch(
        &HttpRequest::post("https://fanyi-api.baidu.com/api/trans/vip/translate", form.into_bytes())
            .header("Content-Type", "application/x-www-form-urlencoded"),
    )?;

    if resp.status >= 400 {
        return Err(Error::Failed(format!("Baidu HTTP {}", resp.status)));
    }
    parse_response(&req.text, &resp.text())
}

fn map_lang(lang: &str) -> &str {
    match lang {
        "" | "auto" => "auto",
        "zh-CN" | "zh" => "zh",
        "zh-TW" => "cht",
        "ja" => "jp",
        "ko" => "kor",
        "fr" => "fra",
        "es" => "spa",
        other => other,
    }
}

pub fn parse_response(source_text: &str, body: &str) -> Result<TranslationResult, Error> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| Error::Failed(format!("Baidu parse error: {e}")))?;
    if let Some(code) = v.get("error_code").and_then(|c| c.as_str()) {
        let msg = v.get("error_msg").and_then(|m| m.as_str()).unwrap_or("");
        return Err(Error::Failed(format!("Baidu API error {code}: {msg}")));
    }

    let translated_text = v
        .get("trans_result")
        .and_then(|r| r.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|item| item.get("dst").and_then(|d| d.as_str()))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Failed("Baidu returned empty translation".into()))?;

    let detected_source_lang = v.get("from").and_then(|s| s.as_str()).map(|s| s.to_string());

    Ok(TranslationResult {
        engine: "baidu".into(),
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
    fn parses_baidu_response() {
        let json = r#"{"from":"en","to":"zh","trans_result":[{"src":"apple","dst":"苹果"}]}"#;
        let res = parse_response("apple", json).unwrap();
        assert_eq!(res.translated_text, "苹果");
        assert_eq!(res.detected_source_lang.as_deref(), Some("en"));
    }
}
