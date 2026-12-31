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
pub const OPENAI_API_KEY_SECRET: &str = "openai-api-key";
const OPENAI_KEY_BASE_URL_STORAGE_KEY: &str = "openai.api_key_base_url";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenaiKeyStatus {
    Unset,
    Bound(String),
    Mismatch(String),
    Unbound,
}

pub fn normalize_openai_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return DEFAULT_OPENAI_BASE_URL.into();
    }

    let Some((scheme_raw, rest)) = trimmed.split_once("://") else {
        return trimmed.to_string();
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path_and_more) = rest.split_at(authority_end);

    let (userinfo_prefix, host_port) = match authority.rsplit_once('@') {
        Some((user, hp)) => (Some(user), hp),
        None => (None, authority),
    };

    let (host_lower, port) = if host_port.starts_with('[') {
        if let Some(close) = host_port.find(']') {
            let host = host_port[..=close].to_ascii_lowercase();
            let after = &host_port[close + 1..];
            (host, after.strip_prefix(':'))
        } else {
            (host_port.to_ascii_lowercase(), None)
        }
    } else if let Some((h, p)) = host_port.rsplit_once(':') {
        if p.chars().all(|c| c.is_ascii_digit()) {
            (h.to_ascii_lowercase(), Some(p))
        } else {
            (host_port.to_ascii_lowercase(), None)
        }
    } else {
        (host_port.to_ascii_lowercase(), None)
    };

    let default_port = match scheme.as_str() {
        "https" => Some("443"),
        "http" => Some("80"),
        _ => None,
    };
    let normalized_port = match port {
        Some("") => None,
        Some(p) if Some(p) == default_port => None,
        Some(p) => Some(p),
        None => None,
    };

    let mut out = String::with_capacity(trimmed.len());
    out.push_str(&scheme);
    out.push_str("://");
    if let Some(user) = userinfo_prefix {
        out.push_str(user);
        out.push('@');
    }
    out.push_str(&host_lower);
    if let Some(p) = normalized_port {
        out.push(':');
        out.push_str(p);
    }
    out.push_str(path_and_more);
    out
}

pub fn openai_base_url() -> String {
    host::setting_string("openaiBaseUrl")
        .map(|s| normalize_openai_base_url(&s))
        .unwrap_or_else(|| DEFAULT_OPENAI_BASE_URL.into())
}

pub fn openai_key_bound_base_url() -> Option<String> {
    host::storage::get(OPENAI_KEY_BASE_URL_STORAGE_KEY)
        .ok()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .map(|s| normalize_openai_base_url(&s))
}

pub fn openai_key_status(base_url: &str) -> OpenaiKeyStatus {
    if !host::secret_is_set(OPENAI_API_KEY_SECRET) {
        return OpenaiKeyStatus::Unset;
    }
    let target = normalize_openai_base_url(base_url);
    match openai_key_bound_base_url() {
        Some(bound) if bound == target => OpenaiKeyStatus::Bound(bound),
        Some(bound) => OpenaiKeyStatus::Mismatch(bound),
        None => OpenaiKeyStatus::Unbound,
    }
}

pub fn openai_key_is_bound_to(base_url: &str) -> bool {
    matches!(openai_key_status(base_url), OpenaiKeyStatus::Bound(_))
}

pub fn clear_openai_key_binding() -> Result<(), Error> {
    host::storage::delete(OPENAI_KEY_BASE_URL_STORAGE_KEY)
}

pub fn set_openai_secret(value: &str) -> Result<(), Error> {
    let bound_url = openai_base_url();
    // Fail-closed: drop any previous binding before replacing the keychain secret so a
    // partial failure can never associate a new credential with a previous endpoint.
    clear_openai_key_binding()?;
    host::secret_set(OPENAI_API_KEY_SECRET, value)?;
    host::storage::set(OPENAI_KEY_BASE_URL_STORAGE_KEY, &bound_url)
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
