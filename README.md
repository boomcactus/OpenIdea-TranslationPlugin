# OpenIDEA Translation Plugin (`boomcactus.translation`)

Multi-engine translation plugin for [OpenIDEA](https://github.com/l0ng-ai/openidea) (Plugin API `^1.21`, verified on OpenIDEA `0.1.62`; older OpenIDEA versions can stay on `v0.1.8`), replicating the features and default shortcuts of [YiiGuxing/TranslationPlugin](https://github.com/YiiGuxing/TranslationPlugin).

## Features

- **6 Translation Engines**: Google Translate, Microsoft Translator (Azure / free Edge mode), DeepL (Free / Pro), Youdao Translate, Baidu Translate, and OpenAI / LLM-compatible providers (GPT, DeepSeek, Claude, Gemini, Ollama, etc.).
- **Smart Word Segmentation**: Automatically splits `camelCase`, `PascalCase`, `snake_case`, `SCREAMING_SNAKE_CASE`, and `kebab-case` identifiers before translating, with Inclusive / Exclusive word selection modes.
- **Translate and Replace**: Replaces single or multiple selections in one undoable edit, with naming style conversion (`camelCase`, `PascalCase`, `snake_case`, `SCREAMING_SNAKE_CASE`, `kebab-case`, or raw).
- **Documentation & Comment Translation**: Extracts and cleans single-line (`//`, `///`, `//!`, `#`, `--`) and block (`/* ... */`, `/** ... */`, `""" ... """`) comments at the cursor.
- **Flexible Display Modes**:
  - **Centered Lightweight Popup** (default): Opens a lightweight `popup` dialog in the center of the workbench with single-`Esc` close, click-outside dismissal, drag-to-move, and resize (size remembered), while keeping the editor selection intact and highlighting the source range with a native Markdown hover card.
  - **Inline Annotation (`inline`)**: Renders `→ translation` at the end of the line with a native hover card; trigger again on the same range to open the full modal dialog.
  - **Translation Dialog (`dialog`)**: Modal dialog with full internal keyboard shortcuts, language swap, history drawer, wordbook toggle, and TTS pronunciation.
- **Wordbook & History Tool Window**: Right-side tool window with search filtering, TTS pronunciation, deletion, and Markdown export.
- **Settings & Engine Configurator**: Clean two-page native settings (**Settings › Translation › General / Engines**, where the Engines page dynamically shows fields for the selected engine), plus a dropdown-based Engine Configuration dialog (`⚙`) with OS keychain secret management and connection testing.
- **Status Bar Widget**: Displays the active engine and target language with a quick-switch menu.

## Default Shortcuts

| Action | Windows / Linux | macOS |
| --- | --- | --- |
| Translate selection / word (centered popup) | `Ctrl+Shift+Y` | `Ctrl+Cmd+U` |
| Translate and replace in editor | `Ctrl+Shift+X` | `Ctrl+Cmd+O` |
| Switch translation engine | `Ctrl+Shift+S` | `Ctrl+Cmd+Y` |
| Translate documentation / comment | `Ctrl+Shift+Q` | `Ctrl+Q` |
| Close popup / clear highlight | `Escape` | `Escape` |

## Permissions & Capabilities

This plugin runs inside OpenIDEA's WebAssembly sandbox and requests only the capabilities needed for translation features:

| Capability | Kind | Purpose |
| --- | --- | --- |
| `editor.read` | Required | Read selected text, identifiers under the caret, or comment blocks in the focused editor. |
| `editor.write` | Required | Apply undoable text edits for **Translate and Replace**. |
| `project.read` | Required | Render non-destructive inline highlights and Markdown hover cards in project files via `decorations`. |
| `storage` | Required | Persist the active engine preference, wordbook entries, and translation history locally. |
| `events` | Optional | Observe `settings-changed` events to sync native setting updates live. |
| `net:translate.googleapis.com` | Optional | Send translation requests to Google Translate. |
| `net:api.cognitive.microsofttranslator.com` | Optional | Send translation requests to Microsoft Translator (Azure API). |
| `net:edge.microsoft.com` | Optional | Obtain a free Edge Translator auth token when no Azure key is configured. |
| `net:api-free.deepl.com` / `net:api.deepl.com` | Optional | Send translation requests to the DeepL Free or Pro API. |
| `net:openapi.youdao.com` | Optional | Send translation requests to the Youdao Translate API. |
| `net:fanyi-api.baidu.com` | Optional | Send translation requests to the Baidu Translate API. |
| `net:api.openai.com` | Optional | Send translation requests to the OpenAI Chat Completions API. |
| `net:setting:openaiBaseUrl` | Optional | Connect to custom HTTPS (or loopback HTTP) OpenAI-compatible endpoints configured and approved under **Settings › Translation › Engines › API Base URL**. |
| `net.http:setting:openaiBaseUrl` | Optional | Connect to non-loopback plain HTTP OpenAI-compatible endpoints configured and approved under **Settings › Translation › Engines › API Base URL** (prompts with an unencrypted connection warning). |
| `net:ask` | Optional | Prompt for user approval before connecting to other undeclared HTTPS hosts (does not cover non-loopback plain HTTP). |
| `secrets` | Optional | Store and inject DeepL, Microsoft, and OpenAI API keys via the OS keychain (`{{secret:...}}`). |
| `clipboard` | Optional | Copy translation results and Wordbook/History Markdown exports to the system clipboard. |

## Custom HTTP/HTTPS Endpoints & Upgrade Notes (0.2.1)

- Starting with `0.2.1`, `openaiBaseUrl` uses OpenIDEA native Settings (**Settings › Translation › Engines › API Base URL**) as its single source of truth and is read-only inside the quick engine configuration dialog (`⚙`).
- To use a non-loopback plain `http://` endpoint (e.g., `http://llm.example.com/v1`), first enable `net.http:setting:openaiBaseUrl` in **Settings › Plugins › Translation**, then enter and apply the URL under **Settings › Translation › Engines › API Base URL** and confirm the unencrypted HTTP connection prompt.
- **Breaking change**: Users upgrading from `0.2.0` who previously configured a custom `API Base URL` only inside the `⚙` engine configuration dialog must re-enter it under **Settings › Translation › Engines › API Base URL**.

## Build & Install

```sh
cargo test
# Requires an openidea-plugin CLI supporting Plugin API 1.21
openidea-plugin build
openidea-plugin pack . --out dist/boomcactus.translation-0.2.1.oiplugin
# Or link directly for local development:
openidea-plugin link .
```
