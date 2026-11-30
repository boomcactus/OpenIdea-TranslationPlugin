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
| Clear highlight / close overlay | `Escape` | `Escape` |

## Build & Install

```sh
cargo test
openidea-plugin build
openidea-plugin pack . --out dist/boomcactus.translation-0.1.7.oiplugin
# Or link directly for local development:
openidea-plugin link .
```
