# OpenIDEA Translation Plugin (`boomcactus.translation`)

Multi-engine translation plugin for [OpenIDEA](https://github.com/l0ng-ai/openidea) (Plugin API `^1.18`, compatible with OpenIDEA `0.1.55+`), replicating the capabilities and default shortcuts of [YiiGuxing/TranslationPlugin](https://github.com/YiiGuxing/TranslationPlugin).

## Features

- **6 Translation Engines**: Google Translate, Microsoft Translator (Azure / free Edge mode), DeepL (Free / Pro), Youdao Translate, Baidu Translate, and OpenAI / LLM-compatible providers (GPT, DeepSeek, Claude, Gemini, Ollama, etc.).
- **Smart Word Segmentation**: Automatically splits `camelCase`, `PascalCase`, `snake_case`, `SCREAMING_SNAKE_CASE`, and `kebab-case` identifiers before translating, with Inclusive / Exclusive word selection modes.
- **Translate and Replace**: Replaces single or multiple selections in one undoable edit, with naming style conversion (`camelCase`, `PascalCase`, `snake_case`, `SCREAMING_SNAKE_CASE`, `kebab-case`, or raw).
- **Documentation & Comment Translation**: Extracts and cleans single-line (`//`, `///`, `//!`, `#`, `--`) and block (`/* ... */`, `/** ... */`, `""" ... """`) comments at the cursor.
- **Flexible Display Modes**:
  - **Centered Compact Overlay** (default): Pops up a compact translation bubble in the center of the workbench while highlighting the source range with a native Markdown hover card. Supports switching anchor position (`center` / `top-right` / `bottom-right`).
  - **Inline Annotation (`inline`)**: Renders `→ translation` at the end of the line with a native hover card; press twice on the same range to open the full modal dialog.
  - **Translation Dialog (`dialog`)**: Modal dialog with full internal keyboard shortcuts, language swap, history drawer, wordbook toggle, and TTS pronunciation.
- **Wordbook & History Tool Window**: Right-side tool window with search filtering, TTS pronunciation, deletion, and Markdown export.
- **Settings & Engine Configurator**: Clean two-page native settings (**Settings › Translation › General / Engines**) plus a dropdown-based Engine Configuration dialog (`⚙`) with OS keychain secret management and connection testing.
- **Status Bar Widget**: Displays the active engine and target language with a quick-switch menu.

## Default Shortcuts

| Action | Windows / Linux | macOS |
| --- | --- | --- |
| Translate selection / word (centered popup) | `Ctrl+Shift+Y` | `Ctrl+Meta+U` |
| Translate and replace in editor | `Ctrl+Shift+X` | `Ctrl+Meta+O` |
| Switch translation engine | `Ctrl+Shift+S` | `Ctrl+Meta+Y` |
| Translate documentation / comment | `Ctrl+Shift+Q` | `Ctrl+Q` |
| Close popup / clear highlight | `Escape` | `Escape` |

## Permissions & Capabilities

This plugin runs inside OpenIDEA's WebAssembly sandbox and requests only the capabilities needed for translation features:

| Capability | Kind | Purpose |
| --- | --- | --- |
| `editor.read` | Required | Read selected text, identifier under caret, or comment blocks in the focused editor. |
| `editor.write` | Required | Apply undoable text edits for **Translate and Replace**. |
| `project.read` | Required | Render non-destructive inline highlights and Markdown hover cards in project files via `decorations`. |
| `storage` | Required | Persist active engine preference, Wordbook entries, and translation history locally. |
| `events` | Optional | Observe `settings-changed` events to sync native setting updates live. |
| `net:translate.googleapis.com` | Optional | Send translation requests to Google Translate. |
| `net:api.cognitive.microsofttranslator.com` | Optional | Send translation requests to Microsoft Translator (Azure API). |
| `net:edge.microsoft.com` | Optional | Obtain free Edge Translator auth token when no Azure key is set. |
| `net:api-free.deepl.com` / `net:api.deepl.com` | Optional | Send translation requests to DeepL Free or Pro API. |
| `net:openapi.youdao.com` | Optional | Send translation requests to Youdao Translate API. |
| `net:fanyi-api.baidu.com` | Optional | Send translation requests to Baidu Translate API. |
| `net:api.openai.com` | Optional | Send translation requests to OpenAI Chat Completions API. |
| `net:ask` | Optional | Prompt user approval before connecting to custom OpenAI-compatible LLM endpoints (e.g., DeepSeek, Claude proxy, Gemini, Ollama). |
| `secrets` | Optional | Store and inject DeepL, Microsoft, and OpenAI API keys via OS keychain (`{{secret:...}}`). |
| `clipboard` | Optional | Copy translation results and Wordbook/History Markdown exports to the system clipboard. |

## Build & Install

```sh
cargo test
openidea-plugin build
openidea-plugin pack . --out dist/boomcactus.translation-0.1.8.oiplugin
# Or link directly for local development:
openidea-plugin link .
```
