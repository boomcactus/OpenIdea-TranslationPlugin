use crate::crypto::url_encode;
use crate::engines::{TranslationRequest, TranslationResult};
use openidea_plugin::{Error, HttpRequest, host};
use serde_json::Value;

pub fn translate(req: &TranslationRequest) -> Result<TranslationResult, Error> {
    let sl = map_lang(&req.source_lang);
    let tl = map_lang(&req.target_lang);
    let q = url_encode(&req.text);
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl={sl}&tl={tl}&dt=t&dt=bd&dt=rm&dt=md&q={q}"
    );

    let resp = host::fetch(&HttpRequest::get(&url))?;
    if resp.status >= 400 {
        return Err(Error::Failed(format!("Google Translate HTTP {}", resp.status)));
    }
    parse_response(&req.text, &resp.text())
}

fn map_lang(lang: &str) -> &str {
    match lang {
        "" | "auto" => "auto",
        "zh" | "zh-CN" => "zh-CN",
        "zh-TW" => "zh-TW",
        other => other,
    }
}

pub fn parse_response(source_text: &str, body: &str) -> Result<TranslationResult, Error> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| Error::Failed(format!("Google Translate parse error: {e}")))?;

    let mut translated = String::new();
    let mut phonetic = None;

    if let Some(sentences) = v.get(0).and_then(|s| s.as_array()) {
        for item in sentences {
            if let Some(part) = item.get(0).and_then(|x| x.as_str()) {
                translated.push_str(part);
            }
            if phonetic.is_none() {
                if let Some(p) = item.get(3).and_then(|x| x.as_str()) {
                    if !p.is_empty() {
                        phonetic = Some(p.to_string());
                    }
                }
            }
        }
    }

    let mut definitions = Vec::new();
    let mut alternatives = Vec::new();
    if let Some(dict) = v.get(1).and_then(|d| d.as_array()) {
        for entry in dict {
            let pos = entry.get(0).and_then(|x| x.as_str()).unwrap_or("");
            if let Some(terms) = entry.get(1).and_then(|x| x.as_array()) {
                let words: Vec<&str> = terms.iter().filter_map(|t| t.as_str()).collect();
                if !words.is_empty() {
                    if pos.is_empty() {
                        definitions.push(words.join(", "));
                    } else {
                        definitions.push(format!("[{pos}] {}", words.join(", ")));
                    }
                    for w in words {
                        if w != translated && !alternatives.contains(&w.to_string()) {
                            alternatives.push(w.to_string());
                        }
                    }
                }
            }
        }
    }

    let detected_source_lang = v.get(2).and_then(|x| x.as_str()).map(|s| s.to_string());

    if translated.is_empty() {
        return Err(Error::Failed("Google Translate returned empty translation".into()));
    }

    Ok(TranslationResult {
        engine: "google".into(),
        source_text: source_text.to_string(),
        translated_text: translated,
        detected_source_lang,
        phonetic,
        definitions,
        alternatives,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_google_response() {
        let json = r#"[
            [["你好","hello",null,null,10],[null,null,null,"həˈlō"]],
            [["interjection",["你好","喂"]]],
            "en"
        ]"#;
        let res = parse_response("hello", json).unwrap();
        assert_eq!(res.translated_text, "你好");
        assert_eq!(res.phonetic.as_deref(), Some("həˈlō"));
        assert_eq!(res.detected_source_lang.as_deref(), Some("en"));
        assert_eq!(res.definitions, vec!["[interjection] 你好, 喂"]);
        assert_eq!(res.alternatives, vec!["喂"]);
    }
}
