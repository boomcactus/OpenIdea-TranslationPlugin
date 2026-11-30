use crate::crypto::{generate_nonce, sha256_hex, url_encode, utc_timestamp_secs};
use crate::engines::{TranslationRequest, TranslationResult};
use openidea_plugin::{Error, HttpRequest, host};
use serde_json::Value;

pub fn translate(req: &TranslationRequest) -> Result<TranslationResult, Error> {
    let app_id = crate::engines::config_string("youdaoAppId").unwrap_or_default();
    let app_secret = crate::engines::config_string("youdaoAppSecret").unwrap_or_default();
    if app_id.trim().is_empty() || app_secret.trim().is_empty() {
        return Err(Error::Failed(
            "Youdao App ID and App Secret must be configured in Settings › Plugins › Translation › Engines.".into(),
        ));
    }

    let salt = generate_nonce();
    let curtime = utc_timestamp_secs().to_string();
    let input = truncate_input(&req.text);
    let sign_str = format!("{app_id}{input}{salt}{curtime}{app_secret}");
    let sign = sha256_hex(sign_str.as_bytes());

    let from = map_lang(&req.source_lang);
    let to = map_lang(&req.target_lang);
    let form = format!(
        "q={}&from={}&to={}&appKey={}&salt={}&sign={}&signType=v3&curtime={}",
        url_encode(&req.text),
        url_encode(from),
        url_encode(to),
        url_encode(&app_id),
        url_encode(&salt),
        sign,
        curtime,
    );

    let resp = host::fetch(
        &HttpRequest::post("https://openapi.youdao.com/api", form.into_bytes())
            .header("Content-Type", "application/x-www-form-urlencoded"),
    )?;

    if resp.status >= 400 {
        return Err(Error::Failed(format!("Youdao HTTP {}", resp.status)));
    }
    parse_response(&req.text, &resp.text())
}

fn truncate_input(q: &str) -> String {
    let chars: Vec<char> = q.chars().collect();
    if chars.len() <= 20 {
        q.to_string()
    } else {
        let head: String = chars[..10].iter().collect();
        let tail: String = chars[chars.len() - 10..].iter().collect();
        format!("{head}{}{tail}", chars.len())
    }
}

fn map_lang(lang: &str) -> &str {
    match lang {
        "" | "auto" => "auto",
        "zh-CN" | "zh" => "zh-CHS",
        "zh-TW" => "zh-CHT",
        other => other,
    }
}

pub fn parse_response(source_text: &str, body: &str) -> Result<TranslationResult, Error> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| Error::Failed(format!("Youdao parse error: {e}")))?;
    if let Some(code) = v.get("errorCode").and_then(crate::engines::json_value_as_string) {
        if code != "0" {
            return Err(Error::Failed(format!("Youdao API errorCode: {code}")));
        }
    }

    let translated_text = v
        .get("translation")
        .and_then(|t| t.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("\n"))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Failed("Youdao returned empty translation".into()))?;

    let phonetic = v
        .get("basic")
        .and_then(|b| b.get("phonetic"))
        .and_then(|p| p.as_str())
        .map(|s| s.to_string());

    let definitions = v
        .get("basic")
        .and_then(|b| b.get("explains"))
        .and_then(|e| e.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();

    Ok(TranslationResult {
        engine: "youdao".into(),
        source_text: source_text.to_string(),
        translated_text,
        detected_source_lang: None,
        phonetic,
        definitions,
        alternatives: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::{HttpResponse, mock::MockHost};
    use std::collections::{HashMap, HashSet};
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn parse_form(body: &[u8]) -> HashMap<String, String> {
        let s = std::str::from_utf8(body).unwrap();
        s.split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn parses_youdao_response() {
        let json = r#"{"errorCode":"0","translation":["你好"],"basic":{"phonetic":"hə'ləʊ","explains":["int. 喂；哈罗"]}}"#;
        let res = parse_response("hello", json).unwrap();
        assert_eq!(res.translated_text, "你好");
        assert_eq!(res.phonetic.as_deref(), Some("hə'ləʊ"));
        assert_eq!(res.definitions, vec!["int. 喂；哈罗"]);
    }

    #[test]
    fn sends_dynamic_curtime_and_fresh_salt_with_matching_v3_signature_across_calls() {
        let host = MockHost::install().with_capabilities(&["net:openapi.youdao.com"]);
        host.set_setting("youdaoAppId", "\"test_app_id\"");
        host.set_setting("youdaoAppSecret", "\"test_app_secret\"");

        let seen_requests: Arc<Mutex<Vec<HashMap<String, String>>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_nonces: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
        let reqs_ref = Arc::clone(&seen_requests);
        let nonces_ref = Arc::clone(&seen_nonces);

        host.on_fetch(move |http_req| {
            let form = parse_form(http_req.body.as_deref().unwrap_or(&[]));
            let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
            let curtime: u64 = form.get("curtime").and_then(|v| v.parse().ok()).unwrap_or(0);
            let salt = form.get("salt").cloned().unwrap_or_default();

            // Simulate Youdao server-side timestamp tolerance and replay check.
            if now_secs.abs_diff(curtime) > 300 {
                return Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"errorCode":"206"}"#.to_vec(),
                });
            }
            if !nonces_ref.lock().unwrap().insert(salt.clone()) {
                return Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"errorCode":"202"}"#.to_vec(),
                });
            }

            reqs_ref.lock().unwrap().push(form);
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"{"errorCode":"0","translation":["你好"]}"#.as_bytes().to_vec(),
            })
        });

        let req_short = TranslationRequest {
            text: "hello".into(),
            source_lang: "en".into(),
            target_lang: "zh-CN".into(),
        };
        let req_long = TranslationRequest {
            text: "This sentence exceeds twenty chars cleanly".into(),
            source_lang: "en".into(),
            target_lang: "zh-CN".into(),
        };

        let r1 = translate(&req_short).unwrap();
        let r2 = translate(&req_long).unwrap();
        assert_eq!(r1.translated_text, "你好");
        assert_eq!(r2.translated_text, "你好");

        let captured = seen_requests.lock().unwrap();
        assert_eq!(captured.len(), 2);

        let inputs = ["hello", "This sente42rs cleanly"];
        for (form, expected_input) in captured.iter().zip(inputs.iter()) {
            assert_eq!(form.get("appKey").map(String::as_str), Some("test_app_id"));
            assert_eq!(form.get("signType").map(String::as_str), Some("v3"));
            let salt = form.get("salt").unwrap();
            let curtime = form.get("curtime").unwrap();
            assert_ne!(salt, "openidea_salt");
            assert_ne!(curtime, "1700000000");

            let expected_sign = sha256_hex(
                format!("test_app_id{expected_input}{salt}{curtime}test_app_secret").as_bytes(),
            );
            assert_eq!(form.get("sign"), Some(&expected_sign));
        }

        assert_ne!(captured[0]["salt"], captured[1]["salt"]);
        assert_ne!(captured[0]["sign"], captured[1]["sign"]);
    }
}
