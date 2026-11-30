use crate::crypto::{md5_hex, random_u64, url_encode};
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

    let salt = random_u64().to_string();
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
        url_encode(&salt),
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
    if let Some(code) = v.get("error_code").and_then(crate::engines::json_value_as_string) {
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
    use openidea_plugin::{HttpResponse, mock::MockHost};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    fn parse_form(body: &[u8]) -> HashMap<String, String> {
        let s = std::str::from_utf8(body).unwrap();
        s.split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn parses_baidu_response() {
        let json = r#"{"from":"en","to":"zh","trans_result":[{"src":"apple","dst":"苹果"}]}"#;
        let res = parse_response("apple", json).unwrap();
        assert_eq!(res.translated_text, "苹果");
        assert_eq!(res.detected_source_lang.as_deref(), Some("en"));
    }

    #[test]
    fn parses_baidu_numeric_and_string_error_codes() {
        let err_num = parse_response("apple", r#"{"error_code":52003,"error_msg":"UNAUTHORIZED USER"}"#).unwrap_err();
        assert!(err_num.to_string().contains("52003"));
        let err_str = parse_response("apple", r#"{"error_code":"54001","error_msg":"Invalid Sign"}"#).unwrap_err();
        assert!(err_str.to_string().contains("54001"));
    }

    #[test]
    fn sends_fresh_salt_and_matching_md5_sign_per_request() {
        let host = MockHost::install().with_capabilities(&["net:fanyi-api.baidu.com"]);
        host.set_setting("baiduAppId", "\"baidu_id\"");
        host.set_setting("baiduAppSecret", "\"baidu_secret\"");

        let seen: Arc<Mutex<Vec<HashMap<String, String>>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_ref = Arc::clone(&seen);
        host.on_fetch(move |http_req| {
            seen_ref.lock().unwrap().push(parse_form(http_req.body.as_deref().unwrap_or(&[])));
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"{"from":"en","to":"zh","trans_result":[{"src":"apple","dst":"苹果"}]}"#
                    .as_bytes()
                    .to_vec(),
            })
        });

        let req = TranslationRequest {
            text: "apple".into(),
            source_lang: "en".into(),
            target_lang: "zh-CN".into(),
        };
        translate(&req).unwrap();
        translate(&req).unwrap();

        let captured = seen.lock().unwrap();
        assert_eq!(captured.len(), 2);
        for form in captured.iter() {
            let salt = &form["salt"];
            assert_ne!(salt, "1435660288");
            let expected_sign = md5_hex(format!("baidu_idapple{salt}baidu_secret").as_bytes());
            assert_eq!(&form["sign"], &expected_sign);
        }
        assert_ne!(captured[0]["salt"], captured[1]["salt"]);
    }
}
