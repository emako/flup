# flup · Windows 安装与更新

flup 为当前用户生成单文件 Windows 安装程序，支持离线安装、签名更新、试启动失败回退和卸载。安装端使用原生 Rust，应用通过 [.NET SDK](sdk/Flup/README.md) 确认就绪。当前为开发版。

**[构建、接入与发布指南](windows/README.md)** · [打包配置](samples/probe.toml) · [示例应用](samples/Probe/Program.cs) · [端到端测试](tools/smoke.ps1)

在 Windows x64 开发者 PowerShell 中运行 `./tools/demo.ps1`，然后打开 `target/demo/v1/probe-Setup.exe`。它会安装示例，首次运行时可更新到 1.0.2。保留 `target/demo/updates` 供本地更新使用。示例没有 Authenticode 签名，私钥只供本机测试。

## 架构研究

[打开深色交互手册](index.html)（本地双击 index.html）。右上角切换简体中文、繁體中文、日本語、English，按 Ctrl+K 搜索当前语言。在第 07 章切换六种对话框状态和两档缩放，比较四种语言共 48 张 Windows 离屏实测帧。手册可单文件离线使用，访问外部源码链接需要联网。

[Contributor guide](CONTRIBUTING.md) · [English](docs/en/README.md) · [日本語](docs/ja/README.md)

修改文档后，在 `tools/handbook` 下执行 `npm install` 和 `npm run build` 重新生成。生成器默认使用本机 Chrome，可以通过 `CHROME_PATH` 指定 Chromium 内核浏览器。手册内嵌 [Fluent System Icons](https://github.com/microsoft/fluentui-system-icons) 及其 [MIT 声明](tools/handbook/fluent-icons.LICENSE)。

手册保留初期研究、设计草案和可复现实验。当前实现与草案的差异见[运行说明](windows/README.md)。

**先读结论。** 建议保留 Velopack 的单文件离线安装、外置维护进程、应用 SDK 和静态更新源。flup 的第一版采用稳定 Launcher、不可变版本目录、两份交替写入的启动记录，以及应用就绪后才提交的更新协议。先交付签名 Full 和可靠回退，差分随后按实测收益加入。

## 阅读路线

| 你正在解决的问题 | 文档 |
|---|---|
| 发布目录如何变成 Setup、Full、Delta、Portable、MSI，签名和发布顺序是什么 | [01 · 打包器与二进制布局](docs/01-pack.md) |
| 双击后各进程做了什么，xdialog 如何回退，怎样装运行时、落盘、创建快捷方式、卸载 | [02 · Windows 到底安装了什么](docs/02-windows.md) |
| SDK 如何挑包、校验、换更新器，更新失败会留下什么 | [03 · 从检查更新到切换目录](docs/03-update.md) |
| 自研该拆哪些模块，包格式、签名、目录、更新源怎么定义 | [04 · flup 架构和格式](docs/04-design.md) |
| 怎样交接进程、确认启动、恢复、迁移数据、自更新、验收 | [05 · flup 执行协议和状态机](docs/05-runtime.md) |
| 如何复跑打包和中断测试，哪些是实测结果 | [06 · 实验方法与证据](docs/06-lab.md) |
| xdialog 如何测量文字、布局按钮、计算颜色并提交画面 | [07 · Fluent 自绘实现](docs/07-fluent.md) |
| 如何把线程、帧调度、键鼠、无障碍与安装状态机接起来 | [08 · 安装器 UI 框架](docs/08-framework.md) |

如果准备开始编码，先看 04 的身份、目录和 Full，再看 05 的双槽表和 M0–M2 验收。需要对照上游时从 01–03 的行号链接进入相应调用点。

## 核心库和 Windows 测试

在仓库根目录使用 Rust 2024 edition 工具链。Windows x64 需要 MSVC 和 Windows SDK。

```powershell
cargo test --locked --workspace --release
cargo clippy --locked --workspace --release --all-targets -- -D warnings
./tools/smoke.ps1
```

- [format](src/format.rs) 检查清单、Windows 路径、文件集合和 96 字节 Setup 定位头。Windows 包还会检查 [PE 节和架构](windows/src/pe.rs) 及 [ZIP 条目](windows/src/archive.rs)。
- [trust](src/trust.rs) 按发布者、产品和渠道绑定本地公钥。清单与 feed 分别使用预置的 PKCS#1 DER 公钥。当前仅支持单签名、无属性、分离式 CMS，使用 RSA PKCS#1 v1.5 和 SHA-256。正式模式另调用 [WinVerifyTrust](windows/src/platform.rs) 核对 PE 签名及证书摘要。
- [planner](src/planner.rs) 检查发布序号和过期时间，从已验签的 feed 选择 Full，校验候选清单与回退数据兼容性。调用方负责持久化序号和摘要，再传给 `plan`。
- [state](src/state.rs) 根据两槽原始字节和外部校验结果决定启动、回退、等待、卸载或修复。信封依次为 `FLUPSTA1`、小端 u32 正文长度、正文 SHA-256 和 UTF-8 JSON。回退记录须由维护进程持锁写入、刷盘、回读后才能启动。

[签名更新测试](tests/update.rs) 使用 .NET SignedCms 生成的[固定样本](tests/fixtures)，保留原始清单字节、签名和测试公钥。样本中的文件和 Full 元数据用于验证选择逻辑，不能安装。[恢复测试](tests/recovery.rs) 逐字节截断试用和提交记录，另可运行 `python lab/recovery_test.py` 复核子进程中断模型。

## 对架构影响最大的五个发现

| Velopack 1.3.39-g8d2844f 的行为 | flup 的设计响应 |
|---|---|
| xdialog 4.1.2 在 Windows 10/11 默认走 Fluent 自绘，Direct2D 可用软件渲染。初始化或首帧失败时回退 Win32 TaskDialog | 把 UI 后端和安装事务分开。保留原请求，回退时只重试显示 |
| Setup 内嵌的是同一份 Full。安装时保留原包，并把维护工具放到业务目录之外 | Full 构建一次，同时服务离线安装和在线升级 |
| SDK 下载完就可能替换 Update.exe，主程序仍在运行旧版 | Worker 按版本并存，和业务树一起确认，保留旧工具接受旧协议的能力 |
| 普通更新的第二次改名失败后会尝试恢复，恢复失败保留备份。进程突然退出仍有中断窗口 | 用记录选择已封存的树。已确认的旧树在新版本就绪前保持可用 |
| 原生补丁还原出的 13 个文件逐项一致，ZIP 却少 14 字节 | 发布端签名目标清单，分开检查下载对象和还原文件树 |

### 建议的最短交付路径

```text
开发侧   publish → 校验身份和架构 → 签程序 → 签清单 → Full → 单文件 Setup
发布侧   上传不可变对象 → 回读验证 → 条件发布签名 feed
首装侧   Setup → 校验 → 独立版本树 A → Launcher → 用户态 Shell 集成
更新侧   SDK → Worker → 验证并封存 B → 协商退出 A → trial B
成功     B 发 Ready → 持久化 stable B → 通知 B 正常运行 → 保留 A
中断     Launcher → 读取两槽 → 选择已确认且数据兼容的版本，或引导修复
```

首版范围建议限定在 Windows 10/11、x64、当前用户、本地 NTFS。产品身份和 ABI 先冻结，设计不要求特定业务语言。机器级安装、ARM64、旧安装迁移和 Velopack 二进制兼容都需单独做决定。04、05 中的命令、参数、JSON 和错误码是拟定接口。

## 证据与边界

- 截至 2026-12-28，预览版基线来自 [Velopack 1.3.39-g8d2844f](https://github.com/velopack/velopack/releases/tag/1.3.39-g8d2844f)，[NuGet vpk](https://www.nuget.org/packages/vpk/1.3.39-g8d2844f) 和 [NuGet SDK](https://www.nuget.org/packages/Velopack/1.3.39-g8d2844f) 同版。源码固定到 [8d2844f324a69bd848719ef465b1ae12c5060524](https://github.com/velopack/velopack/tree/8d2844f324a69bd848719ef465b1ae12c5060524)。[官方 Windows 概览](https://docs.velopack.io/packaging/operating-systems/windows) 可辅助理解，涉及具体分支、超时和错误处理时以该提交源码为准。
- 上游使用 [MIT 许可](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/LICENSE)。复用代码时保留相应声明，并单独检查要再分发的依赖和工具。
- Windows 上实际打包和还原了两个测试版本。运行 [repro.ps1](lab/repro.ps1) 可重做。运行 [recovery_test.py](lab/recovery_test.py) 可复核 15 个恢复模型用例。两项都不需要把测试产品装到系统里。
- 未对真实应用执行安装、升级或卸载。代码签名、UAC、进程竞争、物理断电、数据迁移、MSI 和 ARM64 等仍需实机或虚拟机验证。
