use openidea_plugin::{Error, host};
use serde::{Deserialize, Serialize};

const HISTORY_KEY: &str = "translation.history";
const WORDBOOK_KEY: &str = "translation.wordbook";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TranslationEntry {
    pub id: String,
    pub source_text: String,
    pub translated_text: String,
    pub source_lang: String,
    pub target_lang: String,
    pub engine: String,
    pub phonetic: Option<String>,
    pub definitions: Vec<String>,
    pub timestamp: u64,
}

fn load_list(key: &str) -> Vec<TranslationEntry> {
    match host::storage::get(key) {
        Ok(Some(json)) => serde_json::from_str(&json).unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn save_list(key: &str, items: &[TranslationEntry]) -> Result<(), Error> {
    let json = serde_json::to_string(items).map_err(|e| Error::Failed(e.to_string()))?;
    host::storage::set(key, &json)
}

pub fn get_history() -> Vec<TranslationEntry> {
    load_list(HISTORY_KEY)
}

pub fn add_history(entry: TranslationEntry, max_size: usize) -> Result<(), Error> {
    let mut items = load_list(HISTORY_KEY);
    items.retain(|e| !(e.source_text == entry.source_text && e.target_lang == entry.target_lang));
    items.insert(0, entry);
    if items.len() > max_size.max(1) {
        items.truncate(max_size.max(1));
    }
    save_list(HISTORY_KEY, &items)
}

pub fn clear_history() -> Result<(), Error> {
    save_list(HISTORY_KEY, &[])
}

pub fn get_wordbook() -> Vec<TranslationEntry> {
    load_list(WORDBOOK_KEY)
}

pub fn is_in_wordbook(source_text: &str, target_lang: &str) -> bool {
    load_list(WORDBOOK_KEY)
        .iter()
        .any(|e| e.source_text == source_text && e.target_lang == target_lang)
}

pub fn toggle_wordbook(entry: TranslationEntry) -> Result<bool, Error> {
    let mut items = load_list(WORDBOOK_KEY);
    if let Some(pos) = items
        .iter()
        .position(|e| e.source_text == entry.source_text && e.target_lang == entry.target_lang)
    {
        items.remove(pos);
        save_list(WORDBOOK_KEY, &items)?;
        Ok(false)
    } else {
        items.insert(0, entry);
        save_list(WORDBOOK_KEY, &items)?;
        Ok(true)
    }
}

pub fn remove_wordbook(id: &str) -> Result<(), Error> {
    let mut items = load_list(WORDBOOK_KEY);
    items.retain(|e| e.id != id);
    save_list(WORDBOOK_KEY, &items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;

    fn sample(id: &str, src: &str) -> TranslationEntry {
        TranslationEntry {
            id: id.into(),
            source_text: src.into(),
            translated_text: format!("t:{src}"),
            source_lang: "en".into(),
            target_lang: "zh-CN".into(),
            engine: "google".into(),
            phonetic: None,
            definitions: vec![],
            timestamp: 1,
        }
    }

    #[test]
    fn history_deduplicates_and_caps() {
        let _host = MockHost::install();
        add_history(sample("1", "alpha"), 2).unwrap();
        add_history(sample("2", "beta"), 2).unwrap();
        add_history(sample("3", "gamma"), 2).unwrap();
        let h = get_history();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].source_text, "gamma");
        assert_eq!(h[1].source_text, "beta");
    }

    #[test]
    fn wordbook_toggles() {
        let _host = MockHost::install();
        let added = toggle_wordbook(sample("1", "hello")).unwrap();
        assert!(added);
        assert!(is_in_wordbook("hello", "zh-CN"));
        let added_again = toggle_wordbook(sample("1", "hello")).unwrap();
        assert!(!added_again);
        assert!(!is_in_wordbook("hello", "zh-CN"));
    }
}
