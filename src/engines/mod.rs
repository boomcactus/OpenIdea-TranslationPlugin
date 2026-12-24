pub mod baidu;
pub mod deepl;
pub mod google;
pub mod microsoft;
pub mod openai;
pub mod youdao;

use openidea_plugin::{Error, host};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineKind {
    Google,
    Microsoft,
    Deepl,
    Youdao,
    Baidu,
    Openai,
}

impl EngineKind {
    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "microsoft" => Self::Microsoft,
            "deepl" => Self::Deepl,
            "youdao" => Self::Youdao,
            "baidu" => Self::Baidu,
            "openai" => Self::Openai,
            _ => Self::Google,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Microsoft => "microsoft",
            Self::Deepl => "deepl",
            Self::Youdao => "youdao",
            Self::Baidu => "baidu",
            Self::Openai => "openai",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Google => "Google Translate",
            Self::Microsoft => "Microsoft Translator",
            Self::Deepl => "DeepL",
            Self::Youdao => "Youdao Translate",
            Self::Baidu => "Baidu Translate",
            Self::Openai => "OpenAI / LLM",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Google,
            Self::Microsoft,
            Self::Deepl,
            Self::Youdao,
            Self::Baidu,
            Self::Openai,
        ]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationRequest {
    pub text: String,
    pub source_lang: String,
    pub target_lang: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TranslationResult {
    pub engine: String,
    pub source_text: String,
    pub translated_text: String,
    pub detected_source_lang: Option<String>,
    pub phonetic: Option<String>,
    pub definitions: Vec<String>,
    pub alternatives: Vec<String>,
}

pub fn translate(engine: EngineKind, req: &TranslationRequest) -> Result<TranslationResult, Error> {
    if req.text.trim().is_empty() {
        return Err(Error::Invalid("text is empty".into()));
    }
    match engine {
        EngineKind::Google => google::translate(req),
        EngineKind::Microsoft => microsoft::translate(req),
        EngineKind::Deepl => deepl::translate(req),
        EngineKind::Youdao => youdao::translate(req),
        EngineKind::Baidu => baidu::translate(req),
        EngineKind::Openai => openai::translate(req),
    }
}

pub fn json_value_as_string(v: &serde_json::Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        Some(s.to_string())
    } else if let Some(n) = v.as_i64() {
        Some(n.to_string())
    } else {
        v.as_u64().map(|n| n.to_string())
    }
}

pub fn active_engine() -> EngineKind {
    if let Ok(Some(saved)) = host::storage::get("translation.active_engine") {
        return EngineKind::from_str(&saved);
    }
    host::setting_string("engine")
        .map(|s| EngineKind::from_str(&s))
        .unwrap_or(EngineKind::Google)
}

pub fn set_active_engine(engine: EngineKind) -> Result<(), Error> {
    host::storage::set("translation.active_engine", engine.as_str())
}

pub const DEFAULT_OPENAI_BASE_URL: &str = "https://api.openai.com/v1";

pub fn openai_base_url() -> String {
    host::setting_string("openaiBaseUrl")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_OPENAI_BASE_URL.into())
}

pub fn config_string(key: &str) -> Option<String> {
    if let Ok(Some(v)) = host::storage::get(&format!("cfg.{key}")) {
        return Some(v);
    }
    host::setting_string(key)
}

pub fn set_config_string(key: &str, value: &str) -> Result<(), Error> {
    host::storage::set(&format!("cfg.{key}"), value)
}

pub fn config_bool(key: &str) -> Option<bool> {
    if let Ok(Some(v)) = host::storage::get(&format!("cfg.{key}")) {
        return match v.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        };
    }
    host::setting_bool(key)
}

pub fn set_config_bool(key: &str, value: bool) -> Result<(), Error> {
    host::storage::set(&format!("cfg.{key}"), if value { "true" } else { "false" })
}

pub fn sync_native_settings() {
    if let Some(engine) = host::setting_string("engine") {
        let prev = host::storage::get("native.engine").ok().flatten();
        if prev.as_deref() != Some(engine.as_str()) {
            let _ = host::storage::set("native.engine", &engine);
            let _ = set_active_engine(EngineKind::from_str(&engine));
        }
    }
    for key in [
        "microsoftRegion",
        "youdaoAppId",
        "youdaoAppSecret",
        "baiduAppId",
        "baiduAppSecret",
        "openaiModel",
        "openaiSystemPrompt",
    ] {
        if let Some(val) = host::setting_string(key) {
            let prev = host::storage::get(&format!("native.{key}")).ok().flatten();
            if prev.as_deref() != Some(val.as_str()) {
                let _ = host::storage::set(&format!("native.{key}"), &val);
                let _ = set_config_string(key, &val);
            }
        }
    }
    if let Some(pro) = host::setting_bool("deeplUsePro") {
        let val = if pro { "true" } else { "false" };
        let prev = host::storage::get("native.deeplUsePro").ok().flatten();
        if prev.as_deref() != Some(val) {
            let _ = host::storage::set("native.deeplUsePro", val);
            let _ = set_config_bool("deeplUsePro", pro);
        }
    }
}
