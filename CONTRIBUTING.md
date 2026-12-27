# flup handbook contributions

The repository currently contains implementation research, a proposed Windows installer architecture and reproducible probes. The shipped reader is [index.html](index.html). Edit its sources and regenerate it locally.

## Read or share

Open the HTML in a browser. The language picker keeps the current section and test settings. To link directly to a language and chapter, use a URL ending in `index.html?lang=en#c7`, `?lang=ja#c8`, `?lang=zh-CN#xdialog` or `?lang=zh-TW#lab`. Without a query parameter the reader prefers the stored choice, then Simplified Chinese. No translation service, server or network connection is required to read it.

## Edit content

| Area | Sources |
|---|---|
| Simplified Chinese | [README](README.md) and numbered Markdown files in [docs](docs/) |
| Traditional Chinese | Build-time OpenCC Taiwan conversion plus [terminology overrides](tools/handbook/zh-TW.json). Preserve literal fixture paths and code identifiers. |
| English | [docs/en](docs/en/) |
| Japanese | [docs/ja](docs/ja/) |
| Interface and controls | [ui.json](tools/handbook/ui.json), [page.html](tools/handbook/page.html), [main.js](tools/handbook/main.js), [style.css](tools/handbook/style.css) |
| Frame probe | [Rust source](lab/fluent/src/main.rs) and [captured data](lab/fluent/frames.json) |

Keep chapter filenames, heading levels and order, Mermaid block count, table structure and pinned source destinations aligned. The special heading in chapter 02 starts with `xdialog ` in every language. Chapter 07 hosts the captured frames. A translation-only change may update a single edition. For technical changes, separate upstream behavior, measurements and proposals. Include a source permalink or reproducible fixture. Label untested platform assumptions. Use UI keys for translatable text, never for action dispatch.

## Build and check

Use Node.js 20 or later and Chrome. Set `CHROME_PATH` to another Chromium executable if needed. From the repository root on Windows:

```powershell
Set-Location tools/handbook
npm ci --ignore-scripts
npm run build
npm test
```

The build renders Mermaid locally. Browser tests run offline on the output file and cover language switching, source link parity, diagram and table counts, fragment IDs, preview states, search, backend routing, flows and page overflow. Review long translations at 320 px and 1440 px, including keyboard operation and the frame inspector. Do not change experimental data to make a failing check pass.

## Reproduce the native evidence

From the repository root on Windows with Rust and the MSVC build tools:

```powershell
cargo run --locked --manifest-path lab/fluent/Cargo.toml
python lab/recovery_test.py
```

The first command replaces the tracked frame data. Run it when changing fixtures, then rebuild the reader. It uses xdialog 4.1.2 test hooks with Direct2D and WIC, never the production installer. Fonts can change layout across machines. Include OS, fonts, scale and sample text when reporting differences. The [Velopack lab](docs/en/06-lab.md) is independent. There is no need to install the sample application.

## 日本語

[日本語版](docs/ja/)の各章と [UI の訳文](tools/handbook/ui.json) を編集できます。見出しの順番、図表、ソースのリンクを原文と照合してください。上の手順で再生成し、言語切り替えと長い文の折り返しを確認してください。描画の差を報告する際には、フォント、倍率、文言、OS を添えてください。

## 中文

章节源文件和界面译文分开维护。技术结论应区分上游代码、实测结果与设计提案。繁體中文由 OpenCC 在建置時產生，請在術語表中修訂用詞，並檢查實際畫面。不要直接修改產生的 HTML。
