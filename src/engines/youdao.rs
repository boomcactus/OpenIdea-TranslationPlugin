use crate::crypto::{sha256_hex, url_encode};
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

    let salt = "openidea_salt";
    let curtime = "1700000000";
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
        salt,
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
    if let Some(code) = v.get("errorCode").and_then(|c| c.as_str()) {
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

    #[test]
    fn parses_youdao_response() {
        let json = r#"{"errorCode":"0","translation":["你好"],"basic":{"phonetic":"hə'ləʊ","explains":["int. 喂；哈罗"]}}"#;
        let res = parse_response("hello", json).unwrap();
        assert_eq!(res.translated_text, "你好");
        assert_eq!(res.phonetic.as_deref(), Some("hə'ləʊ"));
        assert_eq!(res.definitions, vec!["int. 喂；哈罗"]);
    }
}
