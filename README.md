# OpenIDEA 翻译插件（`boomcactus.translation`）

面向 [OpenIDEA](https://github.com/l0ng-ai/openidea) 的多引擎翻译插件（插件 API `^1.21`，已在 OpenIDEA `0.1.62` 验证；旧版 OpenIDEA 请继续使用 `v0.1.8`），复刻 [YiiGuxing/TranslationPlugin](https://github.com/YiiGuxing/TranslationPlugin) 的功能与默认快捷键。

## 功能特性

- **6 个翻译引擎**：Google Translate、Microsoft Translator（Azure / 免费 Edge 模式）、DeepL（Free / Pro）、有道翻译、百度翻译，以及 OpenAI / 兼容 LLM 的服务商（GPT、DeepSeek、Claude、Gemini、Ollama 等）。
- **智能分词**：翻译前自动拆分 `camelCase`、`PascalCase`、`snake_case`、`SCREAMING_SNAKE_CASE` 和 `kebab-case` 标识符，支持包含式 / 排除式选词模式。
- **翻译并替换**：在一次可撤销的编辑中替换单个或多个选区，并支持命名风格转换（`camelCase`、`PascalCase`、`snake_case`、`SCREAMING_SNAKE_CASE`、`kebab-case` 或原文）。
- **文档与注释翻译**：提取并清理光标处的单行注释（`//`、`///`、`//!`、`#`、`--`）和块注释（`/* ... */`、`/** ... */`、`""" ... """`）。
- **灵活的显示模式**：
  - **居中轻量弹窗**（默认）：在工作台中央弹出轻量 `popup` 弹窗，支持单次 `Esc` 关闭、点击外部关闭、拖拽移动与缩放（记住尺寸），同时保留编辑器原有选区并高亮悬停源文本范围。
  - **行内标注（`inline`）**：在行尾渲染 `→ 译文`，并附原生悬停卡片；对同一范围再次触发可打开完整模态对话框。
  - **翻译对话框（`dialog`）**：模态对话框，内置完整快捷键、语言互换、历史抽屉、生词本开关和 TTS 发音。
- **生词本与历史记录工具窗口**：右侧工具窗口，支持搜索过滤、TTS 发音、删除和 Markdown 导出。
- **设置与引擎配置器**：简洁的两页原生设置（**设置 › 翻译 › 常规 / 引擎**，引擎页按当前所选引擎动态显隐配置项），外加基于下拉菜单的引擎配置对话框（`⚙`），支持操作系统钥匙串密钥管理和连接测试。
- **状态栏小组件**：显示当前启用的引擎和目标语言，并提供快速切换菜单。

## 默认快捷键

| 操作 | Windows / Linux | macOS |
| --- | --- | --- |
| 翻译选区 / 单词（居中弹窗） | `Ctrl+Shift+Y` | `Ctrl+Cmd+U` |
| 在编辑器中翻译并替换 | `Ctrl+Shift+X` | `Ctrl+Cmd+O` |
| 切换翻译引擎 | `Ctrl+Shift+S` | `Ctrl+Cmd+Y` |
| 翻译文档 / 注释 | `Ctrl+Shift+Q` | `Ctrl+Q` |
| 关闭弹窗 / 清除高亮 | `Escape` | `Escape` |

## 权限与能力

本插件运行在 OpenIDEA 的 WebAssembly 沙箱中，仅申请翻译功能所需的能力：

| 能力 | 类型 | 用途 |
| --- | --- | --- |
| `editor.read` | 必需 | 读取当前聚焦编辑器中的选中文本、光标处标识符或注释块。 |
| `editor.write` | 必需 | 为**翻译并替换**应用可撤销的文本编辑。 |
| `project.read` | 必需 | 通过 `decorations` 在项目文件中渲染非破坏性的行内高亮和 Markdown 悬停卡片。 |
| `storage` | 必需 | 在本地持久化当前启用的引擎偏好、生词本条目和翻译历史。 |
| `events` | 可选 | 监听 `settings-changed` 事件，实时同步原生设置更新。 |
| `net:translate.googleapis.com` | 可选 | 向 Google Translate 发送翻译请求。 |
| `net:api.cognitive.microsofttranslator.com` | 可选 | 向 Microsoft Translator（Azure API）发送翻译请求。 |
| `net:edge.microsoft.com` | 可选 | 未设置 Azure 密钥时获取免费 Edge Translator 认证令牌。 |
| `net:api-free.deepl.com` / `net:api.deepl.com` | 可选 | 向 DeepL Free 或 Pro API 发送翻译请求。 |
| `net:openapi.youdao.com` | 可选 | 向有道翻译 API 发送翻译请求。 |
| `net:fanyi-api.baidu.com` | 可选 | 向百度翻译 API 发送翻译请求。 |
| `net:api.openai.com` | 可选 | 向 OpenAI Chat Completions API 发送翻译请求。 |
| `net:ask` | 可选 | 连接自定义 OpenAI 兼容 LLM 端点（如 DeepSeek、Claude 代理、Gemini、Ollama）前提示用户批准。 |
| `secrets` | 可选 | 通过操作系统钥匙串存储并注入 DeepL、Microsoft 和 OpenAI API 密钥（`{{secret:...}}`）。 |
| `clipboard` | 可选 | 将翻译结果和生词本/历史 Markdown 导出复制到系统剪贴板。 |

## 构建与安装

```sh
cargo test
# 需使用支持插件 API 1.21 的 openidea-plugin CLI
openidea-plugin build
openidea-plugin pack . --out dist/boomcactus.translation-0.2.0.oiplugin
# 或直接链接用于本地开发：
openidea-plugin link .
