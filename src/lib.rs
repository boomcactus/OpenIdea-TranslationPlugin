pub mod crypto;
pub mod engines;
pub mod storage;
pub mod text;

use engines::{EngineKind, TranslationRequest, TranslationResult};
use openidea_plugin::{
    Context, DecorationColors, Error, Event, EventKind, Invocation, NotificationLevel, PickItem,
    Plugin, Range, StatusItem, StatusMenuEntry, StyledDecoration, TextEdit, host, register_plugin,
    views::{View, ViewEvent, Viewport, Views},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use storage::TranslationEntry;
use text::{
    CaseStyle, contains_cjk, extract_comment_with_range, extract_word_at, split_identifier,
    to_case_style,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct OverlayTarget {
    path: String,
    version: u64,
    range: Range,
}

#[derive(Default)]
pub struct TranslationPlugin {
    seq: u64,
    prefill_seq: u64,
    last_overlay_payload: Option<String>,
    last_overlay_target: Option<OverlayTarget>,
    last_dialog_text: Option<String>,
    last_inline_target: Option<(String, Range)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SecretUpdate {
    name: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EngineConfigInput {
    engine: String,
    activate: Option<bool>,
    deepl_use_pro: Option<bool>,
    microsoft_region: Option<String>,
    youdao_app_id: Option<String>,
    youdao_app_secret: Option<String>,
    baidu_app_id: Option<String>,
    baidu_app_secret: Option<String>,
    openai_model: Option<String>,
    openai_system_prompt: Option<String>,
    secret_key: Option<SecretUpdate>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
enum WebMessage {
    Ready,
    Translate {
        text: String,
        source_lang: Option<String>,
        target_lang: Option<String>,
        engine: Option<String>,
    },
    ToggleWordbook {
        entry: TranslationEntry,
    },
    RemoveWordbook {
        id: String,
    },
    ClearHistory,
    Copy {
        text: String,
    },
    SetEngine {
        engine: String,
    },
    OpenDialog {
        text: Option<String>,
    },
    CloseOverlay,
    OpenSettings,
    ReplaceInEditor {
        text: String,
    },
    SaveEngineConfig {
        config: EngineConfigInput,
    },
    ClearSecret {
        name: String,
    },
    TestEngine {
        config: EngineConfigInput,
    },
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiResultPayload {
    result: TranslationResult,
    source_lang: String,
    target_lang: String,
    in_wordbook: bool,
    timestamp: u64,
}

impl TranslationPlugin {
    fn next_id(&mut self) -> String {
        self.seq += 1;
        format!("tr-{}", self.seq)
    }

    fn effective_langs(&self, text: &str, src_override: Option<&str>, dst_override: Option<&str>) -> (String, String) {
        let src = src_override
            .map(String::from)
            .or_else(|| host::setting_string("sourceLang"))
            .unwrap_or_else(|| "auto".into());
        let mut dst = dst_override
            .map(String::from)
            .or_else(|| host::setting_string("targetLang"))
            .unwrap_or_else(|| "zh-CN".into());

        let auto_swap = host::setting_bool("autoSwapChineseEnglish").unwrap_or(true);
        if auto_swap && dst_override.is_none() && (dst == "zh-CN" || dst == "zh-TW") && contains_cjk(text) {
            dst = "en".into();
        }
        (src, dst)
    }

    fn prepare_query_text(&self, raw: &str) -> String {
        let keep_format = host::setting_bool("keepFormat").unwrap_or(true);
        if keep_format && !raw.contains(char::is_whitespace) && !contains_cjk(raw) {
            split_identifier(raw)
        } else {
            raw.trim().to_string()
        }
    }

    fn execute_translation(
        &mut self,
        raw_text: &str,
        src_override: Option<&str>,
        dst_override: Option<&str>,
        engine_override: Option<&str>,
    ) -> Result<UiResultPayload, Error> {
        let query = self.prepare_query_text(raw_text);
        let (source_lang, target_lang) = self.effective_langs(&query, src_override, dst_override);
        let engine = engine_override
            .map(EngineKind::from_str)
            .unwrap_or_else(engines::active_engine);

        let req = TranslationRequest {
            text: query,
            source_lang: source_lang.clone(),
            target_lang: target_lang.clone(),
        };
        let result = engines::translate(engine, &req)?;

        let id = self.next_id();
        let entry = TranslationEntry {
            id,
            source_text: result.source_text.clone(),
            translated_text: result.translated_text.clone(),
            source_lang: result.detected_source_lang.clone().unwrap_or_else(|| source_lang.clone()),
            target_lang: target_lang.clone(),
            engine: result.engine.clone(),
            phonetic: result.phonetic.clone(),
            definitions: result.definitions.clone(),
            timestamp: self.seq,
        };

        let max_hist = host::setting_number("maxHistorySize")
            .map(|n| n.max(1.0) as usize)
            .unwrap_or(100);
        let _ = storage::add_history(entry, max_hist);

        let in_wordbook = storage::is_in_wordbook(&result.source_text, &target_lang);
        Ok(UiResultPayload {
            result,
            source_lang,
            target_lang,
            in_wordbook,
            timestamp: self.seq,
        })
    }

    fn update_status_bar(&self) {
        let engine = engines::active_engine();
        let target = host::setting_string("targetLang").unwrap_or_else(|| "zh-CN".into());
        let item = StatusItem {
            text: format!("{} ({})", engine.display_name(), target),
            tooltip: Some("Click to switch translation engine".into()),
            command: Some("switch-engine".into()),
        };

        let mut menu: Vec<StatusMenuEntry> = vec![StatusMenuEntry::Header("Translation Engines".into())];
        for &kind in EngineKind::all() {
            let prefix = if kind == engine { "✓ " } else { "   " };
            menu.push(
                StatusMenuEntry::action(format!("{prefix}{}", kind.display_name()), "switch-engine")
                    .with_argument(kind.as_str()),
            );
        }
        menu.push(StatusMenuEntry::Separator);
        menu.push(StatusMenuEntry::action("Open Translation Dialog", "show-dialog"));
        menu.push(StatusMenuEntry::action("Open Wordbook & History", "open-wordbook"));
        menu.push(StatusMenuEntry::action("Configure Translation Engines", "open-settings"));

        let _ = host::set_status_item_menu("engine", &item, &menu);
    }

    fn extract_editor_targets(ctx: &Invocation, inclusive: bool) -> Result<Vec<(String, Range)>, Error> {
        let editor = ctx.editor().ok_or_else(|| Error::NotFound("no active editor".into()))?;
        let doc = editor.document()?;
        let selections = editor.selections()?;

        let mut targets = Vec::new();
        for sel in selections {
            if !sel.is_empty() {
                if let Some(slice) = doc.text_in(sel) {
                    if !slice.trim().is_empty() {
                        targets.push((slice.to_string(), sel));
                    }
                }
            } else if let Some((word, range)) = extract_word_at(&doc.text, sel.start, inclusive) {
                targets.push((word, range));
            }
        }

        targets.sort_by_key(|(_, r)| (r.start.line, r.start.character, r.end.line, r.end.character));
        let mut deduped: Vec<(String, Range)> = Vec::with_capacity(targets.len());
        for (text, range) in targets {
            let overlaps = deduped.last().is_some_and(|(_, prev)| {
                range.start.line < prev.end.line
                    || (range.start.line == prev.end.line && range.start.character < prev.end.character)
                    || *prev == range
            });
            if !overlaps {
                deduped.push((text, range));
            }
        }
        Ok(deduped)
    }

    fn run_quick_translate(&mut self, ctx: &Invocation, inclusive: bool) -> Result<Option<String>, Error> {
        let Some(editor) = ctx.editor() else {
            return self.open_dialog_with_text(None);
        };
        let doc = editor.document()?;
        let selections = editor.selections()?;
        let Some(first) = selections.first().copied() else {
            return self.open_dialog_with_text(None);
        };

        let (raw_text, range) = if !first.is_empty() {
            let txt = doc.text_in(first).map(|s| s.trim().to_string()).unwrap_or_default();
            (txt, first)
        } else {
            extract_word_at(&doc.text, first.start, inclusive)
                .unwrap_or_else(|| (String::new(), first))
        };

        if raw_text.is_empty() {
            return self.open_dialog_with_text(None);
        }

        let path = editor.path();
        let mode = host::setting_string("displayMode").unwrap_or_else(|| "overlay".into());
        if mode == "inline" && self.last_inline_target.as_ref() == Some(&(path.clone(), range)) {
            return self.open_dialog_with_text(Some(raw_text));
        }

        let payload = self.execute_translation(&raw_text, None, None, None)?;
        self.present_editor_translation(&path, doc.version, range, &payload)?;
        Ok(None)
    }

    fn present_editor_translation(
        &mut self,
        path: &str,
        version: u64,
        range: Range,
        payload: &UiResultPayload,
    ) -> Result<(), Error> {
        let mode = host::setting_string("displayMode").unwrap_or_else(|| "overlay".into());
        match mode.as_str() {
            "dialog" => {
                self.open_dialog_with_text(Some(payload.result.source_text.clone()))?;
            }
            "inline" => {
                self.last_overlay_target = None;
                self.last_overlay_payload = None;
                if self.apply_inline_decoration(path, range, payload, true).is_ok() {
                    self.last_inline_target = Some((path.to_string(), range));
                    let _ = host::set_context("translationActive", true);
                } else {
                    self.open_dialog_with_text(Some(payload.result.source_text.clone()))?;
                }
            }
            _ => {
                let _ = self.apply_inline_decoration(path, range, payload, false);
                self.show_overlay(
                    OverlayTarget {
                        path: path.to_string(),
                        version,
                        range,
                    },
                    payload,
                )?;
            }
        }
        Ok(())
    }

    fn apply_inline_decoration(
        &self,
        path: &str,
        range: Range,
        payload: &UiResultPayload,
        show_after: bool,
    ) -> Result<(), Error> {
        let after = if show_after {
            Some(format!("  → {}", format_inline_preview(&payload.result.translated_text)))
        } else {
            None
        };
        let markdown = format_markdown_hover(payload);
        let item = StyledDecoration {
            range,
            style: "highlight".into(),
            hover: Some(payload.result.translated_text.clone()),
            after,
            markdown_hover: Some(markdown),
            colors: Some(DecorationColors {
                foreground: Some("#58a6ff".into()),
                background: Some("#3574f02e".into()),
            }),
        };
        let _ = host::clear_decorations("translation");
        host::set_styled_decorations(path, "translation", &[item])
    }

    fn clear_overlay_state(&mut self) {
        self.last_inline_target = None;
        self.last_overlay_target = None;
        self.last_overlay_payload = None;
        let _ = host::clear_decorations("translation");
    }

    fn show_overlay(&mut self, target: OverlayTarget, payload: &UiResultPayload) -> Result<(), Error> {
        let msg = json!({
            "op": "result",
            "payload": payload,
            "engine": engines::active_engine().as_str(),
        })
        .to_string();
        self.last_inline_target = None;
        self.last_overlay_target = Some(target);
        self.last_overlay_payload = Some(msg.clone());
        let _ = host::set_context("translationActive", true);
        host::reveal_view("quick-translation")?;
        let _ = host::post_view_message("quick-translation", &msg);
        Ok(())
    }

    fn dialog_config() -> (String, String, String) {
        let engine = engines::active_engine().as_str().to_string();
        let source_lang = host::setting_string("sourceLang").unwrap_or_else(|| "auto".into());
        let target_lang = host::setting_string("targetLang").unwrap_or_else(|| "zh-CN".into());
        (engine, source_lang, target_lang)
    }

    fn open_dialog_with_text(&mut self, text: Option<String>) -> Result<Option<String>, Error> {
        self.last_dialog_text = text;
        if self.last_dialog_text.is_some() {
            self.prefill_seq += 1;
        }
        let _ = host::set_context("translationActive", false);
        self.clear_overlay_state();
        host::reveal_view("translation-dialog")?;
        if let Some(ref t) = self.last_dialog_text {
            let (engine, source_lang, target_lang) = Self::dialog_config();
            let _ = host::post_view_message(
                "translation-dialog",
                &json!({
                    "op": "prefill",
                    "text": t,
                    "prefillSeq": self.prefill_seq,
                    "engine": engine,
                    "sourceLang": source_lang,
                    "targetLang": target_lang,
                })
                .to_string(),
            );
        }
        Ok(None)
    }

    fn run_replace_with_translation(&mut self, ctx: &Invocation) -> Result<Option<String>, Error> {
        let editor = ctx.editor().ok_or_else(|| Error::NotFound("no active editor".into()))?;
        let doc = editor.document()?;
        let inclusive = host::setting_string("wordSelectionMode").as_deref() != Some("exclusive");
        let targets = Self::extract_editor_targets(ctx, inclusive)?;
        if targets.is_empty() {
            return Err(Error::Invalid("no text selected or under cursor".into()));
        }

        let mut translated_items = Vec::with_capacity(targets.len());
        for (raw, range) in targets {
            let res = self.execute_translation(&raw, None, None, None)?;
            translated_items.push((range, res.result.translated_text));
        }

        let configured_style = host::setting_string("replaceCaseStyle").unwrap_or_else(|| "ask".into());
        let style = if configured_style == "ask" {
            let multi_sample = translated_items.iter().map(|(_, t)| t.as_str()).find(|s| {
                !contains_cjk(s)
                    && s.split(|c: char| !c.is_alphanumeric())
                        .filter(|w| !w.is_empty())
                        .count()
                        > 1
            });
            if let Some(sample) = multi_sample {
                let items = vec![
                    PickItem::new("camelCase", &to_case_style(sample, CaseStyle::Camel)).description("camelCase"),
                    PickItem::new("PascalCase", &to_case_style(sample, CaseStyle::Pascal)).description("PascalCase"),
                    PickItem::new("snake_case", &to_case_style(sample, CaseStyle::Snake)).description("snake_case"),
                    PickItem::new("SCREAMING_SNAKE_CASE", &to_case_style(sample, CaseStyle::ScreamingSnake))
                        .description("SCREAMING_SNAKE_CASE"),
                    PickItem::new("kebab-case", &to_case_style(sample, CaseStyle::Kebab)).description("kebab-case"),
                    PickItem::new("raw", sample).description("Original translation"),
                ];
                let chosen = host::pick("Replace with Translation", &items)?
                    .ok_or(Error::Cancelled)?;
                CaseStyle::from_str(&chosen).unwrap_or(CaseStyle::Raw)
            } else {
                CaseStyle::Raw
            }
        } else {
            CaseStyle::from_str(&configured_style).unwrap_or(CaseStyle::Raw)
        };

        let edits: Vec<TextEdit> = translated_items
            .into_iter()
            .map(|(range, text)| TextEdit {
                range,
                text: to_case_style(&text, style),
            })
            .collect();

        editor.apply_edits(doc.version, &edits)?;
        Ok(None)
    }

    fn run_translate_doc(&mut self, ctx: &Invocation) -> Result<Option<String>, Error> {
        let editor = ctx.editor().ok_or_else(|| Error::NotFound("no active editor".into()))?;
        let doc = editor.document()?;
        let selections = editor.selections()?;
        let pos = selections.first().map(|r| r.start).unwrap_or_default();

        let (text, range) = if let Some(first) = selections.first().filter(|r| !r.is_empty()) {
            (doc.text_in(*first).map(str::to_string), *first)
        } else {
            match extract_comment_with_range(&doc.text, pos) {
                Some((t, r)) => (Some(t), r),
                None => (None, Range::new(pos, pos)),
            }
        };
        let text = text.ok_or_else(|| Error::Invalid("no documentation or comment found at cursor".into()))?;

        let path = editor.path();
        let mode = host::setting_string("displayMode").unwrap_or_else(|| "overlay".into());
        if mode == "inline" && self.last_inline_target.as_ref() == Some(&(path.clone(), range)) {
            return self.open_dialog_with_text(Some(text));
        }

        let payload = self.execute_translation(&text, None, None, None)?;
        self.present_editor_translation(&path, doc.version, range, &payload)?;
        Ok(None)
    }

    fn run_switch_engine(&mut self, arg: Option<&str>) -> Result<Option<String>, Error> {
        let chosen = if let Some(id) = arg {
            EngineKind::from_str(id)
        } else {
            let current = engines::active_engine();
            let items: Vec<PickItem> = EngineKind::all()
                .iter()
                .map(|&k| {
                    let label = if k == current {
                        format!("{} (Active)", k.display_name())
                    } else {
                        k.display_name().to_string()
                    };
                    PickItem::new(k.as_str(), &label)
                })
                .collect();
            let key = host::pick("Switch Translation Engine", &items)?
                .ok_or(Error::Cancelled)?;
            EngineKind::from_str(&key)
        };

        engines::set_active_engine(chosen)?;
        self.update_status_bar();
        host::notify(
            NotificationLevel::Info,
            "Translation",
            &format!("Switched engine to {}", chosen.display_name()),
        );
        Ok(None)
    }

    fn push_wordbook_state(&self) {
        let msg = json!({
            "op": "state",
            "wordbook": storage::get_wordbook(),
            "history": storage::get_history(),
        })
        .to_string();
        let _ = host::post_view_message("wordbook-view", &msg);
    }

    fn settings_snapshot() -> serde_json::Value {
        let openai_base_url = engines::openai_base_url();
        let (openai_key_status, openai_key_bound_base_url) =
            match engines::openai_key_status(&openai_base_url) {
                engines::OpenaiKeyStatus::Unset => ("unset", None),
                engines::OpenaiKeyStatus::Bound(url) => ("bound", Some(url)),
                engines::OpenaiKeyStatus::Mismatch(url) => ("mismatch", Some(url)),
                engines::OpenaiKeyStatus::Unbound => ("unbound", None),
            };
        json!({
            "activeEngine": engines::active_engine().as_str(),
            "deeplUsePro": engines::config_bool("deeplUsePro").unwrap_or(false),
            "microsoftRegion": engines::config_string("microsoftRegion").unwrap_or_else(|| "global".into()),
            "youdaoAppId": engines::config_string("youdaoAppId").unwrap_or_default(),
            "youdaoAppSecret": engines::config_string("youdaoAppSecret").unwrap_or_default(),
            "baiduAppId": engines::config_string("baiduAppId").unwrap_or_default(),
            "baiduAppSecret": engines::config_string("baiduAppSecret").unwrap_or_default(),
            "openaiBaseUrl": openai_base_url,
            "openaiModel": engines::config_string("openaiModel").unwrap_or_else(|| "gpt-4o-mini".into()),
            "openaiSystemPrompt": engines::config_string("openaiSystemPrompt").unwrap_or_default(),
            "secrets": {
                "deepl": host::secret_is_set("deepl-api-key"),
                "microsoft": host::secret_is_set("microsoft-api-key"),
                "openai": openai_key_status == "bound",
            },
            "openaiKeyStatus": openai_key_status,
            "openaiKeyBoundBaseUrl": openai_key_bound_base_url,
        })
    }

    fn apply_engine_config(&mut self, cfg: EngineConfigInput) -> Result<(), Error> {
        if let Some(pro) = cfg.deepl_use_pro {
            engines::set_config_bool("deeplUsePro", pro)?;
        }
        if let Some(ref v) = cfg.microsoft_region {
            engines::set_config_string("microsoftRegion", v)?;
        }
        if let Some(ref v) = cfg.youdao_app_id {
            engines::set_config_string("youdaoAppId", v)?;
        }
        if let Some(ref v) = cfg.youdao_app_secret {
            engines::set_config_string("youdaoAppSecret", v)?;
        }
        if let Some(ref v) = cfg.baidu_app_id {
            engines::set_config_string("baiduAppId", v)?;
        }
        if let Some(ref v) = cfg.baidu_app_secret {
            engines::set_config_string("baiduAppSecret", v)?;
        }
        if let Some(ref v) = cfg.openai_model {
            engines::set_config_string("openaiModel", v)?;
        }
        if let Some(ref v) = cfg.openai_system_prompt {
            engines::set_config_string("openaiSystemPrompt", v)?;
        }
        if let Some(sec) = cfg.secret_key {
            let value = sec.value.trim();
            if !value.is_empty() {
                if sec.name == engines::OPENAI_API_KEY_SECRET {
                    engines::set_openai_secret(value)?;
                } else {
                    host::secret_set(&sec.name, value)?;
                }
            }
        }
        if cfg.activate.unwrap_or(false) {
            let kind = EngineKind::from_str(&cfg.engine);
            engines::set_active_engine(kind)?;
            self.update_status_bar();
        }
        Ok(())
    }
}

impl Plugin for TranslationPlugin {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        let _ = host::subscribe(EventKind::SettingsChanged);
        engines::sync_native_settings();
        self.update_status_bar();
        Ok(())
    }

    fn run_command(&mut self, id: &str, ctx: &Invocation, arg: Option<&str>) -> Result<Option<String>, Error> {
        match id {
            "translate" => {
                let inclusive = host::setting_string("wordSelectionMode").as_deref() != Some("exclusive");
                self.run_quick_translate(ctx, inclusive)
            }
            "inclusive-translate" => self.run_quick_translate(ctx, true),
            "exclusive-translate" => self.run_quick_translate(ctx, false),
            "show-dialog" => {
                let inclusive = host::setting_string("wordSelectionMode").as_deref() != Some("exclusive");
                let prefill = Self::extract_editor_targets(ctx, inclusive)
                    .ok()
                    .and_then(|t| t.into_iter().next().map(|(w, _)| w));
                self.open_dialog_with_text(prefill)
            }
            "replace-with-translation" => self.run_replace_with_translation(ctx),
            "translate-doc" => self.run_translate_doc(ctx),
            "switch-engine" => self.run_switch_engine(arg),
            "open-wordbook" => {
                host::reveal_view("wordbook-view")?;
                self.push_wordbook_state();
                Ok(None)
            }
            "open-settings" => {
                host::reveal_view("engine-settings-dialog")?;
                let _ = host::post_view_message(
                    "engine-settings-dialog",
                    &json!({ "op": "settingsState", "state": Self::settings_snapshot() }).to_string(),
                );
                Ok(None)
            }
            "close-overlay" => {
                host::set_context("translationActive", false)?;
                self.clear_overlay_state();
                let _ = host::post_view_message("quick-translation", &json!({ "op": "close" }).to_string());
                Ok(None)
            }
            _ => Err(Error::NotFound(format!("command {id}"))),
        }
    }

    fn handle_events(&mut self, events: &[Event], _ctx: &Invocation) {
        for ev in events {
            if matches!(ev, Event::Other { kind, .. } if kind == EventKind::SettingsChanged.name()) {
                engines::sync_native_settings();
                self.update_status_bar();
            }
        }
    }
}

impl Views for TranslationPlugin {
    fn render(&mut self, _view: &str, _viewport: Option<Viewport>, _ctx: &Invocation) -> Result<View, Error> {
        Ok(View::message(""))
    }

    fn handle(&mut self, view: &str, event: ViewEvent, ctx: &Invocation) -> Result<(), Error> {
        if event.closed() {
            if view == "quick-translation" {
                let _ = host::set_context("translationActive", false);
                self.clear_overlay_state();
            }
            return Ok(());
        }

        let ViewEvent::Message(raw) = event else {
            return Ok(());
        };
        let Ok(msg) = serde_json::from_str::<WebMessage>(&raw) else {
            return Ok(());
        };

        match msg {
            WebMessage::Ready => {
                if view == "quick-translation" {
                    if let Some(ref payload) = self.last_overlay_payload {
                        let _ = host::post_view_message(view, payload);
                    }
                } else if view == "wordbook-view" {
                    self.push_wordbook_state();
                } else if view == "engine-settings-dialog" {
                    let _ = host::post_view_message(
                        view,
                        &json!({ "op": "settingsState", "state": Self::settings_snapshot() }).to_string(),
                    );
                } else if view == "translation-dialog" {
                    let (engine, source_lang, target_lang) = Self::dialog_config();
                    let init = json!({
                        "op": "init",
                        "engine": engine,
                        "sourceLang": source_lang,
                        "targetLang": target_lang,
                        "prefill": self.last_dialog_text,
                        "prefillSeq": self.prefill_seq,
                        "history": storage::get_history(),
                    })
                    .to_string();
                    let _ = host::post_view_message(view, &init);
                }
            }
            WebMessage::Translate {
                text,
                source_lang,
                target_lang,
                engine,
            } => {
                match self.execute_translation(
                    &text,
                    source_lang.as_deref(),
                    target_lang.as_deref(),
                    engine.as_deref(),
                ) {
                    Ok(payload) => {
                        let reply = json!({
                            "op": "result",
                            "payload": payload,
                            "history": storage::get_history(),
                        })
                        .to_string();
                        let _ = host::post_view_message(view, &reply);
                        self.push_wordbook_state();
                    }
                    Err(e) => {
                        let reply = json!({
                            "op": "error",
                            "message": e.to_string(),
                        })
                        .to_string();
                        let _ = host::post_view_message(view, &reply);
                    }
                }
            }
            WebMessage::ToggleWordbook { entry } => {
                let in_wordbook = storage::toggle_wordbook(entry)?;
                let _ = host::post_view_message(
                    view,
                    &json!({ "op": "wordbookToggled", "inWordbook": in_wordbook }).to_string(),
                );
                self.push_wordbook_state();
            }
            WebMessage::RemoveWordbook { id } => {
                storage::remove_wordbook(&id)?;
                self.push_wordbook_state();
            }
            WebMessage::ClearHistory => {
                storage::clear_history()?;
                self.push_wordbook_state();
                let _ = host::post_view_message(
                    "translation-dialog",
                    &json!({ "op": "historyUpdated", "history": [] }).to_string(),
                );
            }
            WebMessage::Copy { text } => {
                host::copy_to_clipboard(&text)?;
                host::notify(NotificationLevel::Info, "Translation", "Copied to clipboard");
            }
            WebMessage::SetEngine { engine } => {
                let kind = EngineKind::from_str(&engine);
                engines::set_active_engine(kind)?;
                self.update_status_bar();
            }
            WebMessage::OpenDialog { text } => {
                self.open_dialog_with_text(text)?;
            }
            WebMessage::CloseOverlay => {
                let _ = host::set_context("translationActive", false);
                self.clear_overlay_state();
                let _ = host::post_view_message("quick-translation", &json!({ "op": "close" }).to_string());
            }
            WebMessage::OpenSettings => {
                host::reveal_view("engine-settings-dialog")?;
                let _ = host::post_view_message(
                    "engine-settings-dialog",
                    &json!({ "op": "settingsState", "state": Self::settings_snapshot() }).to_string(),
                );
            }
            WebMessage::SaveEngineConfig { config } => {
                let engine_name = EngineKind::from_str(&config.engine).display_name();
                match self.apply_engine_config(config) {
                    Ok(()) => {
                        let _ = host::post_view_message(
                            view,
                            &json!({
                                "op": "settingsSaved",
                                "state": Self::settings_snapshot(),
                                "message": format!("已保存并应用 {engine_name} 配置")
                            })
                            .to_string(),
                        );
                    }
                    Err(e) => {
                        let _ = host::post_view_message(
                            view,
                            &json!({ "op": "testResult", "ok": false, "message": e.to_string() }).to_string(),
                        );
                    }
                }
            }
            WebMessage::ClearSecret { name } => {
                match host::secret_delete(&name) {
                    Ok(()) => {
                        if name == engines::OPENAI_API_KEY_SECRET {
                            let _ = engines::clear_openai_key_binding();
                        }
                        let _ = host::post_view_message(
                            view,
                            &json!({
                                "op": "settingsSaved",
                                "state": Self::settings_snapshot(),
                                "message": "已清除钥匙串密钥"
                            })
                            .to_string(),
                        );
                    }
                    Err(e) => {
                        let _ = host::post_view_message(
                            view,
                            &json!({ "op": "testResult", "ok": false, "message": e.to_string() }).to_string(),
                        );
                    }
                }
            }
            WebMessage::TestEngine { config } => {
                let engine = EngineKind::from_str(&config.engine);
                if let Err(e) = self.apply_engine_config(config) {
                    let _ = host::post_view_message(
                        view,
                        &json!({ "op": "testResult", "ok": false, "message": e.to_string() }).to_string(),
                    );
                    return Ok(());
                }
                let req = TranslationRequest {
                    text: "hello".into(),
                    source_lang: "en".into(),
                    target_lang: "zh-CN".into(),
                };
                match engines::translate(engine, &req) {
                    Ok(res) => {
                        let _ = host::post_view_message(
                            view,
                            &json!({
                                "op": "testResult",
                                "ok": true,
                                "state": Self::settings_snapshot(),
                                "message": format!("测试成功 ({}): hello → {}", engine.display_name(), res.translated_text)
                            })
                            .to_string(),
                        );
                    }
                    Err(e) => {
                        let _ = host::post_view_message(
                            view,
                            &json!({
                                "op": "testResult",
                                "ok": false,
                                "state": Self::settings_snapshot(),
                                "message": format!("测试失败: {e}")
                            })
                            .to_string(),
                        );
                    }
                }
            }
            WebMessage::ReplaceInEditor { text } => {
                let Some(target) = self.last_overlay_target.as_ref() else {
                    return Err(Error::NotFound("no active overlay translation target".into()));
                };
                let editor = ctx
                    .editor()
                    .ok_or_else(|| Error::NotFound("no active editor".into()))?;
                let doc = editor.document()?;
                if editor.path() != target.path || doc.version != target.version {
                    return Err(Error::Stale);
                }
                editor.apply_edits(
                    target.version,
                    &[TextEdit {
                        range: target.range,
                        text,
                    }],
                )?;
                self.last_overlay_target = None;
                let _ = host::post_view_message(view, &json!({ "op": "close" }).to_string());
            }
        }
        Ok(())
    }
}

register_plugin!(TranslationPlugin, views);

fn format_inline_preview(translated: &str) -> String {
    let compact: String = translated
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut chars = compact.chars();
    let head: String = chars.by_ref().take(80).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn format_markdown_hover(payload: &UiResultPayload) -> String {
    let r = &payload.result;
    let mut md = format!("**{}**", r.source_text);
    if let Some(ref ph) = r.phonetic {
        md.push_str(&format!(" `/{ph}/`"));
    }
    md.push_str(&format!("\n\n{}\n", r.translated_text));
    if !r.definitions.is_empty() {
        md.push('\n');
        for def in &r.definitions {
            md.push_str(&format!("- {def}\n"));
        }
    }
    md.push_str(&format!(
        "\n*{} ({} → {})*",
        r.engine,
        r.detected_source_lang.as_deref().unwrap_or(&payload.source_lang),
        payload.target_lang
    ));
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::{ContextValue, HttpResponse, mock::MockHost};

    #[test]
    fn switches_engine_and_updates_status_bar() {
        let host = MockHost::install();
        let mut plugin = TranslationPlugin::default();
        plugin.activate(&Context::default()).unwrap();

        plugin.run_command("switch-engine", &host.invocation(), Some("deepl")).unwrap();
        assert_eq!(engines::active_engine(), EngineKind::Deepl);
        let items = host.status_items();
        let item = items.get("engine").expect("status item");
        assert!(item.text.contains("DeepL"));
    }

    #[test]
    fn translates_and_replaces_camel_case_with_mock_http() {
        let host = MockHost::install().with_capabilities(&[
            "editor.read",
            "editor.write",
            "storage",
            "net:translate.googleapis.com",
        ]);
        host.set_setting("replaceCaseStyle", "\"camelCase\"");
        host.open_editor("/proj/main.rs", "rust", "let x = 用户信息;", &[(0, 8, 0, 12)]);
        host.on_fetch(|_req| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"[[["user profile","用户信息",null,null,10]],[],"zh-CN"]"#
                    .as_bytes()
                    .to_vec(),
            })
        });

        let mut plugin = TranslationPlugin::default();
        plugin
            .run_command("replace-with-translation", &host.invocation(), None)
            .unwrap();
        assert_eq!(host.editor_text(), "let x = userProfile;");
    }

    #[test]
    fn translates_comment_block_to_centered_overlay_and_inline_mode() {
        let host = MockHost::install().with_capabilities(&[
            "project.read",
            "editor.read",
            "editor.write",
            "storage",
            "net:translate.googleapis.com",
        ]);
        host.set_project_root(Some("/proj"));
        host.open_editor(
            "/proj/main.rs",
            "rust",
            "/// Fetch user profile\nfn get() {}",
            &[(0, 5, 0, 5)],
        );
        host.on_fetch(|_req| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"[[["获取用户信息","Fetch user profile",null,null,10]],[],"en"]"#
                    .as_bytes()
                    .to_vec(),
            })
        });

        let mut plugin = TranslationPlugin::default();
        // Default "overlay" mode opens the centered popup dialog + word highlight without line-end clutter
        plugin.run_command("translate-doc", &host.invocation(), None).unwrap();
        assert!(plugin.last_overlay_payload.is_some());
        assert!(host.revealed_views().contains(&"quick-translation".to_string()));
        assert_eq!(host.context_keys().get("translationActive"), Some(&ContextValue::Flag(true)));
        let decos = host.styled_decorations();
        let items = decos.get(&("translation".into(), "/proj/main.rs".into())).unwrap();
        assert_eq!(items[0].after, None);
        assert!(items[0].markdown_hover.as_deref().unwrap().contains("获取用户信息"));

        // Closing the popup via close-overlay clears highlight and asks the dialog to close
        plugin.run_command("close-overlay", &host.invocation(), None).unwrap();
        assert_eq!(host.context_keys().get("translationActive"), Some(&ContextValue::Flag(false)));
        assert!(host.styled_decorations().is_empty());
        assert!(
            host.view_messages()
                .iter()
                .any(|(v, m)| v == "quick-translation" && m.contains(r#""op":"close""#))
        );

        // Re-opening and receiving ViewEvent::Closed clears translationActive and decorations
        plugin.run_command("translate-doc", &host.invocation(), None).unwrap();
        assert_eq!(host.context_keys().get("translationActive"), Some(&ContextValue::Flag(true)));
        plugin
            .handle(
                "quick-translation",
                ViewEvent::Other {
                    kind: "closed".into(),
                    data: String::new(),
                },
                &host.invocation(),
            )
            .unwrap();
        assert_eq!(host.context_keys().get("translationActive"), Some(&ContextValue::Flag(false)));
        assert!(host.styled_decorations().is_empty());
        assert!(plugin.last_overlay_target.is_none());

        // Switching to "inline" mode shows line-end translation and opens dialog on second press
        host.set_setting("displayMode", "\"inline\"");
        plugin.run_command("translate-doc", &host.invocation(), None).unwrap();
        let decos = host.styled_decorations();
        let items = decos.get(&("translation".into(), "/proj/main.rs".into())).unwrap();
        assert_eq!(items[0].after.as_deref(), Some("  → 获取用户信息"));
        plugin.run_command("translate-doc", &host.invocation(), None).unwrap();
        assert!(host.revealed_views().contains(&"translation-dialog".to_string()));
    }

    #[test]
    fn handles_dialog_translate_and_wordbook_messages() {
        let host = MockHost::install().with_capabilities(&[
            "editor.read",
            "editor.write",
            "storage",
            "net:translate.googleapis.com",
        ]);
        host.on_fetch(|_req| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"[[["你好","hello",null,null,10]],[],"en"]"#
                    .as_bytes()
                    .to_vec(),
            })
        });

        let mut plugin = TranslationPlugin::default();
        let inv = host.invocation();
        plugin
            .handle(
                "translation-dialog",
                ViewEvent::Message(
                    r#"{"op":"translate","text":"hello","sourceLang":"auto","targetLang":"zh-CN"}"#
                        .into(),
                ),
                &inv,
            )
            .unwrap();

        let msgs = host.view_messages();
        assert!(msgs.iter().any(|(v, m)| v == "translation-dialog" && m.contains("你好")));
        assert_eq!(storage::get_history().len(), 1);
    }

    #[test]
    fn saves_engine_config_and_secrets_from_settings_dialog() {
        let host = MockHost::install().with_capabilities(&["storage", "secrets"]);
        host.declare_secret("deepl-api-key");

        let mut plugin = TranslationPlugin::default();
        let inv = host.invocation();
        plugin
            .handle(
                "engine-settings-dialog",
                ViewEvent::Message(
                    r#"{"op":"saveEngineConfig","config":{"engine":"deepl","activate":true,"deeplUsePro":true,"secretKey":{"name":"deepl-api-key","value":"secret-123"}}}"#
                        .into(),
                ),
                &inv,
            )
            .unwrap();

        assert_eq!(engines::active_engine(), EngineKind::Deepl);
        assert_eq!(engines::config_bool("deeplUsePro"), Some(true));
        assert!(host::secret_is_set("deepl-api-key"));

        plugin
            .handle(
                "engine-settings-dialog",
                ViewEvent::Message(r#"{"op":"clearSecret","name":"deepl-api-key"}"#.into()),
                &inv,
            )
            .unwrap();
        assert!(!host::secret_is_set("deepl-api-key"));
    }

    #[test]
    fn overlay_replace_only_updates_translated_target_range_with_multiple_selections() {
        let host = MockHost::install().with_capabilities(&[
            "editor.read",
            "editor.write",
            "storage",
            "net:translate.googleapis.com",
        ]);
        host.open_editor(
            "/proj/main.rs",
            "rust",
            "用户信息 订单信息",
            &[(0, 0, 0, 4), (0, 5, 0, 9)],
        );
        host.on_fetch(|_req| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"[[["userProfile","用户信息",null,null,10]],[],"zh-CN"]"#
                    .as_bytes()
                    .to_vec(),
            })
        });

        let mut plugin = TranslationPlugin::default();
        let inv = host.invocation();
        plugin.run_command("translate", &inv, None).unwrap();

        plugin
            .handle(
                "quick-translation",
                ViewEvent::Message(r#"{"op":"replaceInEditor","text":"userProfile"}"#.into()),
                &inv,
            )
            .unwrap();
        assert_eq!(host.editor_text(), "userProfile 订单信息");
        assert!(
            host.view_messages()
                .iter()
                .any(|(v, m)| v == "quick-translation" && m.contains(r#""op":"close""#))
        );

        plugin
            .handle("quick-translation", ViewEvent::Message(r#"{"op":"closeOverlay"}"#.into()), &inv)
            .unwrap();

        let err = plugin
            .handle(
                "quick-translation",
                ViewEvent::Message(r#"{"op":"replaceInEditor","text":"userProfile"}"#.into()),
                &inv,
            )
            .unwrap_err();
        assert!(matches!(err, Error::NotFound(_)));
        assert_eq!(host.editor_text(), "userProfile 订单信息");
    }

    #[test]
    fn overlay_replace_rejects_stale_version_or_switched_file() {
        let host = MockHost::install().with_capabilities(&[
            "editor.read",
            "editor.write",
            "storage",
            "net:translate.googleapis.com",
        ]);
        host.open_editor("/proj/a.rs", "rust", "用户信息", &[(0, 0, 0, 4)]);
        host.on_fetch(|_req| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"[[["userProfile","用户信息",null,null,10]],[],"zh-CN"]"#
                    .as_bytes()
                    .to_vec(),
            })
        });

        let mut plugin = TranslationPlugin::default();
        plugin.run_command("translate", &host.invocation(), None).unwrap();

        // Simulate user editing the document before clicking Replace in overlay.
        let editor = host.invocation().editor().unwrap();
        let doc = editor.document().unwrap();
        editor
            .apply_edits(
                doc.version,
                &[TextEdit {
                    range: Range::new(openidea_plugin::Position::default(), openidea_plugin::Position::default()),
                    text: "// ".into(),
                }],
            )
            .unwrap();

        let err = plugin
            .handle(
                "quick-translation",
                ViewEvent::Message(r#"{"op":"replaceInEditor","text":"userProfile"}"#.into()),
                &host.invocation(),
            )
            .unwrap_err();
        assert_eq!(err, Error::Stale);
        assert_eq!(host.editor_text(), "// 用户信息");

        // Switching to a different file with version=1 must also be rejected.
        host.open_editor("/proj/b.rs", "rust", "订单信息", &[(0, 0, 0, 4)]);
        let err = plugin
            .handle(
                "quick-translation",
                ViewEvent::Message(r#"{"op":"replaceInEditor","text":"userProfile"}"#.into()),
                &host.invocation(),
            )
            .unwrap_err();
        assert_eq!(err, Error::Stale);
        assert_eq!(host.editor_text(), "订单信息");
        assert!(
            !host
                .view_messages()
                .iter()
                .any(|(v, m)| v == "quick-translation" && m.contains(r#""op":"close""#))
        );
    }

    #[test]
    fn replace_with_translation_translates_multiple_selections_individually() {
        let host = MockHost::install().with_capabilities(&[
            "editor.read",
            "editor.write",
            "storage",
            "net:translate.googleapis.com",
        ]);
        host.set_setting("replaceCaseStyle", "\"camelCase\"");
        host.open_editor(
            "/proj/main.rs",
            "rust",
            "用户信息 订单信息",
            &[(0, 0, 0, 4), (0, 5, 0, 9)],
        );
        host.on_fetch(|req| {
            let body = if req.url.contains("%E8%AE%A2%E5%8D%95") {
                r#"[[["order profile","订单信息",null,null,10]],[],"zh-CN"]"#
            } else {
                r#"[[["user profile","用户信息",null,null,10]],[],"zh-CN"]"#
            };
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: body.as_bytes().to_vec(),
            })
        });

        let mut plugin = TranslationPlugin::default();
        plugin
            .run_command("replace-with-translation", &host.invocation(), None)
            .unwrap();
        assert_eq!(host.editor_text(), "userProfile orderProfile");
    }

    #[test]
    fn dialog_youdao_translate_uses_current_utc_timestamp_and_nonce() {
        let host = MockHost::install().with_capabilities(&[
            "storage",
            "net:openapi.youdao.com",
        ]);
        host.set_setting("engine", "\"youdao\"");
        host.set_setting("youdaoAppId", "\"app123\"");
        host.set_setting("youdaoAppSecret", "\"sec456\"");
        engines::sync_native_settings();

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        host.on_fetch(move |req| {
            let body = std::str::from_utf8(req.body.as_deref().unwrap_or(&[])).unwrap();
            let curtime: u64 = body
                .split('&')
                .find_map(|p| p.strip_prefix("curtime="))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            if now.abs_diff(curtime) > 300 {
                return Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"errorCode":"206"}"#.to_vec(),
                });
            }
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"{"errorCode":"0","translation":["你好"]}"#.as_bytes().to_vec(),
            })
        });

        let mut plugin = TranslationPlugin::default();
        plugin
            .handle(
                "translation-dialog",
                ViewEvent::Message(
                    r#"{"op":"translate","text":"hello","sourceLang":"en","targetLang":"zh-CN","engine":"youdao"}"#.into(),
                ),
                &host.invocation(),
            )
            .unwrap();

        let msgs = host.view_messages();
        assert!(msgs.iter().any(|(v, m)| v == "translation-dialog" && m.contains("你好")));
        assert!(!msgs.iter().any(|(_, m)| m.contains("errorCode: 206")));
    }

    #[test]
    fn deduplicates_multiple_cursors_in_same_word_during_replace() {
        let host = MockHost::install().with_capabilities(&[
            "editor.read",
            "editor.write",
            "storage",
            "net:translate.googleapis.com",
        ]);
        host.set_setting("replaceCaseStyle", "\"camelCase\"");
        // Two cursors inside the exact same word `用户信息`
        host.open_editor(
            "/proj/main.rs",
            "rust",
            "let x = 用户信息;",
            &[(0, 9, 0, 9), (0, 11, 0, 11)],
        );
        host.on_fetch(|_req| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"[[["user profile","用户信息",null,null,10]],[],"zh-CN"]"#
                    .as_bytes()
                    .to_vec(),
            })
        });

        let mut plugin = TranslationPlugin::default();
        plugin
            .run_command("replace-with-translation", &host.invocation(), None)
            .unwrap();
        assert_eq!(host.editor_text(), "let x = userProfile;");
    }

    #[test]
    fn activate_subscribes_settings_changed_when_events_capability_granted() {
        let host = MockHost::install().with_capabilities(&["storage", "events"]);
        let mut plugin = TranslationPlugin::default();
        plugin.activate(&Context::default()).unwrap();

        host.set_setting("engine", "\"deepl\"");
        host.set_setting("targetLang", "\"en\"");
        plugin.handle_events(
            &[Event::Other {
                kind: EventKind::SettingsChanged.name().to_string(),
                data: serde_json::json!(["engine", "targetLang"]).to_string(),
            }],
            &host.invocation(),
        );

        assert_eq!(engines::active_engine(), EngineKind::Deepl);
        let items = host.status_items();
        let status = items.get("engine").unwrap();
        assert!(status.text.contains("DeepL") && status.text.contains("en"));
    }

    #[test]
    fn openai_base_url_uses_native_setting_as_single_source_of_truth() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        host.set_setting("openaiBaseUrl", "\"http://llm.example.com/v1\"");
        engines::sync_native_settings();

        assert_eq!(host::storage::get("cfg.openaiBaseUrl").unwrap(), None);
        assert_eq!(host::storage::get("native.openaiBaseUrl").unwrap(), None);

        let mut plugin = TranslationPlugin::default();
        let inv = host.invocation();
        plugin
            .handle(
                "engine-settings-dialog",
                ViewEvent::Message(
                    r#"{"op":"saveEngineConfig","config":{"engine":"openai","activate":true,"openaiBaseUrl":"https://ignored.example.com/v1","openaiModel":"qwen2.5"}}"#
                        .into(),
                ),
                &inv,
            )
            .unwrap();

        assert_eq!(host::storage::get("cfg.openaiBaseUrl").unwrap(), None);
        assert_eq!(engines::config_string("openaiModel").as_deref(), Some("qwen2.5"));
        let snapshot = TranslationPlugin::settings_snapshot();
        assert_eq!(snapshot["openaiBaseUrl"], "http://llm.example.com/v1");
    }

    #[test]
    fn show_dialog_prefill_includes_active_engine_and_languages() {
        let host = MockHost::install().with_capabilities(&["editor.read", "storage"]);
        host.set_setting("engine", "\"openai\"");
        host.set_setting("sourceLang", "\"en\"");
        host.set_setting("targetLang", "\"ja\"");
        engines::sync_native_settings();
        host.open_editor("/proj/main.rs", "rust", "hello world", &[(0, 0, 0, 5)]);

        let mut plugin = TranslationPlugin::default();
        let inv = host.invocation();
        plugin.run_command("show-dialog", &inv, None).unwrap();

        let prefill_msg = host
            .view_messages()
            .into_iter()
            .filter(|(v, _)| v == "translation-dialog")
            .map(|(_, m)| serde_json::from_str::<serde_json::Value>(&m).unwrap())
            .find(|v| v["op"] == "prefill")
            .expect("prefill message");
        assert_eq!(prefill_msg["text"], "hello");
        assert_eq!(prefill_msg["engine"], "openai");
        assert_eq!(prefill_msg["sourceLang"], "en");
        assert_eq!(prefill_msg["targetLang"], "ja");
        let seq1 = prefill_msg["prefillSeq"].as_u64().unwrap();
        assert!(seq1 >= 1);

        plugin
            .handle("translation-dialog", ViewEvent::Message(r#"{"op":"ready"}"#.into()), &inv)
            .unwrap();
        let init_msg = host
            .view_messages()
            .into_iter()
            .filter(|(v, _)| v == "translation-dialog")
            .map(|(_, m)| serde_json::from_str::<serde_json::Value>(&m).unwrap())
            .find(|v| v["op"] == "init")
            .expect("init message");
        assert_eq!(init_msg["engine"], "openai");
        assert_eq!(init_msg["sourceLang"], "en");
        assert_eq!(init_msg["targetLang"], "ja");
        assert_eq!(init_msg["prefill"], "hello");
        assert_eq!(init_msg["prefillSeq"].as_u64(), Some(seq1));

        // Reopening after switching engine must carry the updated config and a higher prefillSeq.
        engines::set_active_engine(EngineKind::Deepl).unwrap();
        host.set_setting("targetLang", "\"zh-TW\"");
        plugin.run_command("show-dialog", &inv, None).unwrap();
        let latest_prefill = host
            .view_messages()
            .into_iter()
            .filter(|(v, _)| v == "translation-dialog")
            .map(|(_, m)| serde_json::from_str::<serde_json::Value>(&m).unwrap())
            .filter(|v| v["op"] == "prefill")
            .last()
            .expect("second prefill message");
        assert_eq!(latest_prefill["engine"], "deepl");
        assert_eq!(latest_prefill["sourceLang"], "en");
        assert_eq!(latest_prefill["targetLang"], "zh-TW");
        assert!(latest_prefill["prefillSeq"].as_u64().unwrap() > seq1);
    }

    #[test]
    fn test_engine_does_not_leak_openai_key_after_endpoint_change_or_reset() {
        use std::sync::{Arc, Mutex};

        let host = MockHost::install().with_capabilities(&[
            "storage",
            "secrets",
            "net:endpoint-a.example.com",
            "net:endpoint-b.example.com",
            "net:api.openai.com",
        ]);
        host.declare_secret("openai-api-key");

        let seen = Arc::new(Mutex::new(Vec::<(String, Option<String>)>::new()));
        let seen_ref = Arc::clone(&seen);
        host.on_fetch(move |req| {
            let auth = req
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                .map(|(_, v)| v.clone());
            seen_ref.lock().unwrap().push((req.url.clone(), auth));
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: r#"{"choices":[{"message":{"content":"你好"}}]}"#.as_bytes().to_vec(),
            })
        });

        let mut plugin = TranslationPlugin::default();
        let inv = host.invocation();

        // Save key while pointing to endpoint A.
        host.set_setting("openaiBaseUrl", "\"https://endpoint-a.example.com/v1/\"");
        plugin
            .handle(
                "engine-settings-dialog",
                ViewEvent::Message(
                    r#"{"op":"saveEngineConfig","config":{"engine":"openai","activate":true,"secretKey":{"name":"openai-api-key","value":"sk-dummy-a"}}}"#
                        .into(),
                ),
                &inv,
            )
            .unwrap();
        let snap_a = TranslationPlugin::settings_snapshot();
        assert_eq!(snap_a["secrets"]["openai"], true);
        assert_eq!(snap_a["openaiKeyStatus"], "bound");
        assert_eq!(snap_a["openaiKeyBoundBaseUrl"], "https://endpoint-a.example.com/v1");

        // Switch only native API Base URL to keyless endpoint B and run Test Connection with empty key.
        host.set_setting("openaiBaseUrl", "\"https://endpoint-b.example.com/v1\"");
        let snap_b = TranslationPlugin::settings_snapshot();
        assert_eq!(snap_b["secrets"]["openai"], false);
        assert_eq!(snap_b["openaiKeyStatus"], "mismatch");
        assert_eq!(snap_b["openaiKeyBoundBaseUrl"], "https://endpoint-a.example.com/v1");

        plugin
            .handle(
                "engine-settings-dialog",
                ViewEvent::Message(
                    r#"{"op":"testEngine","config":{"engine":"openai","activate":false,"openaiModel":"gpt-4o-mini"}}"#
                        .into(),
                ),
                &inv,
            )
            .unwrap();

        // Reset native API Base URL to default (empty string) and run Test Connection again.
        host.set_setting("openaiBaseUrl", "\"\"");
        assert_eq!(TranslationPlugin::settings_snapshot()["openaiKeyStatus"], "mismatch");
        plugin
            .handle(
                "engine-settings-dialog",
                ViewEvent::Message(
                    r#"{"op":"testEngine","config":{"engine":"openai","activate":false,"openaiModel":"gpt-4o-mini"}}"#
                        .into(),
                ),
                &inv,
            )
            .unwrap();

        let requests = seen.lock().unwrap().clone();
        assert_eq!(
            requests,
            vec![
                ("https://endpoint-b.example.com/v1/chat/completions".into(), None),
                ("https://api.openai.com/v1/chat/completions".into(), None),
            ]
        );

        // Explicitly rebinding a key on the default URL works, and clearing removes the binding.
        plugin
            .handle(
                "engine-settings-dialog",
                ViewEvent::Message(
                    r#"{"op":"testEngine","config":{"engine":"openai","activate":false,"secretKey":{"name":"openai-api-key","value":"sk-default"}}}"#
                        .into(),
                ),
                &inv,
            )
            .unwrap();
        assert_eq!(
            seen.lock().unwrap().last().cloned(),
            Some((
                "https://api.openai.com/v1/chat/completions".into(),
                Some("Bearer sk-default".into())
            ))
        );
        assert_eq!(TranslationPlugin::settings_snapshot()["openaiKeyStatus"], "bound");

        plugin
            .handle(
                "engine-settings-dialog",
                ViewEvent::Message(r#"{"op":"clearSecret","name":"openai-api-key"}"#.into()),
                &inv,
            )
            .unwrap();
        assert_eq!(TranslationPlugin::settings_snapshot()["openaiKeyStatus"], "unset");
        assert_eq!(engines::openai_key_bound_base_url(), None);

        // Unbound legacy key on default URL must show as unbound and omit Authorization in Test Connection.
        host.set_secret("openai-api-key", "sk-legacy");
        let snap_legacy = TranslationPlugin::settings_snapshot();
        assert_eq!(snap_legacy["secrets"]["openai"], false);
        assert_eq!(snap_legacy["openaiKeyStatus"], "unbound");
        plugin
            .handle(
                "engine-settings-dialog",
                ViewEvent::Message(
                    r#"{"op":"testEngine","config":{"engine":"openai","activate":false,"openaiModel":"gpt-4o-mini"}}"#
                        .into(),
                ),
                &inv,
            )
            .unwrap();
        assert_eq!(
            seen.lock().unwrap().last().cloned(),
            Some(("https://api.openai.com/v1/chat/completions".into(), None))
        );
    }
}
