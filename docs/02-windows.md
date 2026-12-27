# 02 · 从双击 Setup 到卸载的 Windows 调用链

[总览](../README.md) · [构建与产物](01-pack.md) · [SDK 与更新](03-update.md)

本篇锁定 Velopack 预览版 1.3.39-g8d2844f 的 Windows EXE 路径，MSI 只说明会影响代码分支的地方。下文用 R 表示安装根，P 表示 Locator 最终选择的包目录。示例取自[本地实验](06-lab.md)。源码分支与实测结果分开标明。

## 1. 谁负责启动谁

```mermaid
sequenceDiagram
  participant S as Setup.exe
  participant D as 安装目录
  participant W as Windows Shell
  participant A as 主程序
  participant U as Update.exe
  S->>S: mmap 自身，读取内嵌 Full 的 nuspec
  S->>S: 依赖、磁盘、系统、架构、覆盖判断
  S->>D: 写 Update、可选 Stub、原包与 current
  S->>W: 创建声明的快捷方式
  S->>A: --veloapp-install 1.0.1
  A-->>S: 快速退出
  S->>W: HKCU 卸载项
  opt 非静默
    S->>A: VELOPACK_FIRSTRUN=true
  end
  W->>A: 新建 lnk 默认指向 current 主程序
  Note over U,A: 另一条入口是根 Stub 调 Update.exe start
  A->>U: apply --waitPid ... --package ...
  U->>D: 解压到临时目录，切换 current
  U->>A: VELOPACK_RESTART=true（选择重启时）
```

默认有三种安装维护用 PE。Setup 是一次性安装器，Update 是留在应用之外的维护工具，Stub 是转发启动参数的小程序。主程序中的 SDK 还负责快速钩子与检查更新。四者可来自不同版本，升级协议必须兼顾旧调用方。入口见 [setup.rs L100–206](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L100-L206)、[stub.rs L19–54](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/stub.rs#L19-L54)、[update.rs L20–73](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L20-L73)、[VelopackApp.cs L172–252](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L172-L252)。

### xdialog 4.1.2 如何在 Fluent 与 Win32 TaskDialog 之间选择

在 Windows 10/11 上，Setup 和 Update 默认让 **xdialog 4.1.2 优先自绘 Fluent 对话框**，事件循环、窗口或首帧无法建立时，再走系统 Win32 TaskDialog。这里有两个不同层次的回退。图形硬件无法加速时 Direct2D 仍可能用软件绘制 Fluent。自绘路径无法工作时，才需要切换对话框后端。

**DX11 在哪一层？** 常说的“DX11 版 TaskDialog”容易让人以为程序先调用 `D3D11CreateDevice` 或检查 Feature Level 11。该版本实际创建 `ID2D1HwndRenderTarget`，再取得 `ID2D1DeviceContext`。布局和控件由 xdialog 自绘，文本用 DirectWrite，外观参考 WinUI 3 ContentDialog。显式的系统 `TaskDialogIndirect` 属于另一条路径。对 flup 来说，单独测试 DX11 支持会把可用的软件绘制路径也排除掉。[绘图接口](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/mod.rs#L1-L45) · [窗口目标](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L1-L55) · [微软的 HWND 渲染目标说明](https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-id2d1factory-createhwndrendertarget%28constd2d1_render_target_properties_constd2d1_hwnd_render_target_properties_id2d1hwndrendertarget%29)

| 调用条件 | 路由结果 | 后续行为 |
|---|---|---|
| Windows 10/11，默认 Auto，硬件可用 | Fluent 自绘，Direct2D 默认目标 | 使用系统主题和强调色 |
| 默认 Auto，远程桌面、虚拟机或没有硬件加速 | 仍尝试 Fluent，允许 Direct2D 软件渲染 | 只有自绘初始化或首次显示失败才走系统弹窗 |
| 默认 Auto，无法建立事件循环 | 安装 Win32 TaskDialogManager | 业务线程继续执行 |
| 默认 Auto，文本系统、窗口、绘图表面或首帧失败 | 保留请求与回调，转交 Win32 | 本会话后续新消息框和进度框也走 Win32 |
| 低于 Windows 10，或版本查询失败 | 直接选择 Win32 | 不进入 Fluent 尝试阶段 |
| 显式选择 Fluent | 自绘，关闭自动回退 | 窗口创建失败向调用者报告错误 |
| MSI 的 EarlyBootstrap | 调用 init_win32_direct | 该自定义动作直接用 Win32，不代表整个 MSI 界面由 xdialog 绘制 |

**从入口跟到第一帧**

1. 预览版从 xdialog 3.1.9 升到 4.1.2。`Cargo.toml` 打开 `win32-direct`，`Cargo.lock` 固定实际版本。这个 feature 提供直接调用能力。Setup、Update 的入口仍是 `XDialogBuilder::new().run_result(real_main)`。默认使用 Auto 和 SystemDefault，主线程服务事件循环，业务入口在工作线程执行。[依赖声明](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/Cargo.toml#L70-L76) · [版本锁](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/Cargo.lock#L5998-L6002) · [Setup](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L60-L70) · [Update](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L135-L145) · [Builder](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/builder.rs#L3-L48)
2. `resolve_here` 通过 `RtlGetVersion` 查询并缓存系统主版本，10 及以上选择 `(Fluent, true)`。这里的 true 表示允许回退。显式 Fluent 为 false。若安装包只在某台机器上表现不同，可检查是否设置了诊断变量 `XDIALOG_BACKEND`。[系统版本](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/platform_win.rs#L97-L110) · [路由与事件循环失败分支](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/mod.rs#L32-L120)
3. `Runtime::show → try_show` 负责新窗口和首帧。请求在成功打开前仍完整，失败或捕获构建时的 panic 后，Auto 把会话后端设为 Win32，重投当前请求。窗口已显示后发生设备丢失时，`present_retrying` 先释放设备资源，重建渲染目标再试一次。不能把首次显示的回退保证推广到任意运行中绘制故障。[首帧契约](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L1-L19) · [失败后切换](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L299-L345) · [设备重建](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L45-L81)
4. Win32 后端为对话框创建独立线程，解析 Common Controls v6 的 `TaskDialogIndirect`，必要时激活 v6 上下文。Win32 调用仍可能失败，错误必须能到达上层。[TaskDialog 管理](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/win32.rs#L1-L46) · [激活和查找](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/win32.rs#L232-L272) · [系统调用](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/win32.rs#L350-L397)

**哪些窗口走这条路径**

- `l18n` 把标题、主指令、正文、图标和按钮映射为 `XDialogOptions`，消息调用 `show_message`，进度调用 `show_progress_ex`。静默进度直接返回 Noop，进度框创建失败也返回 Noop。不要把进度窗口消失当作安装失败。[消息接口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/l18n/src/dialogs.rs#L24-L57) · [进度接口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/l18n/src/progress.rs#L67-L101)
- Setup 无启动图片时复用 xdialog 进度框，有图片时另走 `SplashWindow::run`。MSI 的 `EarlyBootstrap` 在 WiX DLL 内直接初始化 Win32。预览版还会从 Setup/Update 自身 PE 的第 1 号图标组与 RT_ICON 资源重建 ICO，交给通用对话框。[安装进度分流](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/splash.rs#L53-L82) · [MSI 入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/wix-dll/src/lib.rs#L51-L60) · [应用图标](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/app_icon.rs#L8-L79)
- xdialog 自绘控件会读取系统色板。缺失色板时默认蓝色在深色模式取 L2 `#4CC2FF`，浅色取 D1 `#0067C0`，深色基底 `#202020`。交互手册采用相同深色缺省值，用浏览器模拟路由，不会探测本机图形设备。[Fluent 色板](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L18-L24) · [取色与混合](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L78-L138)

**flup 实现建议**。先把消息、确认、进度抽象成同一份请求。后端切换只重投 UI 请求，绝不能重跑安装事务。首帧确认前保留按钮回调和当前进度，回退后沿用原请求 ID，避免一次确认被消费两次。日志记录所选后端、回退阶段、错误码和是否已显示首帧。[上游故障注入用例](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/tests/fallback.rs#L1-L80)

## 2. 从 PE 进入包

1. `main → real_main → main_inner`。由对话框基础设施包裹，正常返回映射为退出码 0，错误映射为 1。`--silent` 禁用对话，另有 `--verbose`、`--log`、`--installto`，`--` 后保留应用参数。预览版显式使用 OsString 解析分隔符后的参数。调试构建有额外入口。Setup 自己先检查 Windows 7 SP1 门槛，这与应用的最低版本检查分开。[setup.rs L60–188](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L60-L188)
2. `header_offset_and_length` 从静态占位区读取偏移、长度。发布构建打开正在运行的 EXE，mmap 后取指定区间，交给 `load_bundle_from_memory`。这解释了为什么不必先把第二份 ZIP 写入系统临时目录。偏移与长度能定位签名之前的有效负载。名称中的 bundle signature 是定位魔数。[setup.rs L19–58](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L19-L58)、[setup.rs L189–210](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L189-L210)、[bundle.rs L39–90](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L39-L90)
3. 此版还可从 PE 证书表读取渠道标签。读取 PE32/PE32+ 数据目录第 5 项，按证书长度和 8 字节对齐遍历。这个分支读取元数据，不能据此推出执行了发布者信任验证。安装时尝试修改**落盘的** `current\sq.version`，在钩子和首次启动之前生效，失败只告警。之前复制好的 Full 仍是原始字节。[setup.rs L211–299](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L211-L299)、[install.rs L215–231](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L215-L231)
4. `BundleZip.read_manifest` 从 nuspec 读取身份和入口。该解析器检查 id 非空、版本不等于 0.0.0，Windows 还要求 mainExe 非空。标题为空时取 id。重点检查 `id/version/title/authors/mainExe`、`machineArchitecture`、`osMinVersion`、`runtimeDependencies`、`channel`、`shortcutLocations/shortcutAumid`。实现时区分安装根的稳定身份、屏显标题和用户实际运行的文件名。[bundle.rs L201–219](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L201-L219)、[bundle.rs L443–525](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L443-L525)

## 3. 首装前置条件，顺序有意义

| 次序 | 源码行为 | 可观察的结果 |
|---|---|---|
| 1 | 先处理运行时依赖 | 即使后面发现安装盘空间不足，也可能已经安装了系统依赖 |
| 2 | 优先用传入的目录，否则 `LocalAppData\{id}`，先创建目录 | 失败也可能留下空目录 |
| 3 | `compressed + extracted + 50,000,000` 字节，与 `GetDiskFreeSpaceExW` 返回的总空闲空间比较 | API 调用成功才进入不足分支。这是估算，未计所有文件系统开销 |
| 4 | 应用最低 OS，再判断 CPU | 未提供值时跳过相应检查 |
| 5 | 非空且没有 `.dead` 标志的目录触发覆盖决策，尝试识别已安装版本 | 取消返回 Ok，不能只凭退出码断言已安装 |
| 6 | 同意后停止根下进程，整根改名，重建空根，构造 Locator，取得锁 | 锁在改名之后取得，无法覆盖整段前置流程 |

目录判空见 [util_common.rs L65–73](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_common.rs#L65-L73)。依据见 [install.rs L16–128](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L16-L128)、[bundle.rs L79–93](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L79-L93)。CPU 检查按系统架构走表，x86 系统接受 x86，x64 接受 x86/x64，ARM64 接受 x86/ARM64，另在判定 Windows 11 时接受 x64。无法识别的系统或目标架构在该函数中放行。版本字符串转换和底层比较要一起看，特别是 build 参数与实际掩码。[util.rs L258–327](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/util.rs#L258-L327)、[util.rs L341–370](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/util.rs#L341-L370)

预览版为 x86/x64 自带的安装和维护程序增加 Windows 7 导入兼容处理，不能据此推断业务运行时也支持旧系统。[兼容处理范围](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/win7-shims/src/lib.rs#L1-L25)

### 依赖安装并不属于应用回滚范围

- 逗号列表逐项 trim，按 WebView2、预定义 .NET Framework、VC++、可解析的现代 .NET 分类。这里没有匹配项的 token 不会加入检测列表。每类实现 `is_installed / get_download_url / get_exe_name / install`。Framework 看注册表 Release，VC++ 查询已安装程序，现代 .NET 枚举对应架构和 runtime 类型下的版本目录，匹配相同 major/minor 且 build 足够。[runtimes.rs L109–165](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L109-L165)、[runtimes.rs L197–246](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L197-L246)、[runtimes.rs L459–484](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L459-L484)、[runtimes.rs L559–622](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L559-L622)
- 汇总缺失项，一次询问，逐个下载和执行。下载目标在用户 Downloads，存在同名文件则跳过下载。通用安装器参数含 `/norestart`，静默带 `/q`，交互用 `/passive /showrmui`。通用映射中 0、1638 成功，3010 需要重启，1602、1618、5100 走错误。不同运行时可覆盖实现。[prerequisite.rs L12–74](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/prerequisite.rs#L12-L74)、[runtimes.rs L83–107](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L83-L107)
- `Ok(false)` 可能来自取消或需要重启，Setup 的 install 分支将它转换为 `Ok(())`，apply 将其转换为错误。自动部署应复查安装状态。flup 建议为重启、取消、安装失败分配不同退出码，依赖使用私有缓存并重新验证，失败不能修改活动版本。[install.rs L28–36](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L28-L36)、[apply_windows_impl.rs L124–141](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L124-L141)

## 4. Full 里的文件去了哪里

```text
%LOCALAPPDATA%\FlupProbe\                 R
  FlupProbe.exe                           根 Stub，来自 FlupProbe_ExecutionStub.exe
  Update.exe                              来自 lib/app/Squirrel.exe
  current\
    Probe.exe                             清单 mainExe
    Probe.dll、Velopack.dll、其他业务资源
    sq.version                            安装态 XML
  packages\                               P，默认值
    FlupProbe-1.0.1-full.nupkg            原始嵌入包
    .velopack_lock                        锁文件，是否持锁看句柄
    .betaId                               SDK 需要时创建
    VelopackTemp\tmp_<随机串>\            apply 暂存和备份
```

- 路径集中于 [locator.rs L194–239](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L194-L239)、[locator.rs L337–389](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L337-L389)。`get_ideal_local_nupkg_path` 按 id、版本重建本地包名。默认包目录与 current 同级，正常切换无需动 Update.exe 所在根。
- `install_impl` 先找以 Squirrel.exe 结尾的条目，单独提取为 Update.exe。按后缀处理所有 Stub，去掉 `_ExecutionStub` 后放在根，提取失败只告警。接着建 P，复制整个原包，再解压业务内容。进度消息为 5、10、10 到 90 的映射、100。**100 之后才写卸载项**。[install.rs L189–257](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L189-L257)、[bundle.rs L273–298](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L273-L298)
- Windows 为兼容旧包先写 nuspec 到 `sq.version`。通用解压循环按 `lib/<一层目录>/` 去前缀，跳过目录、选中的 updater 和 Stub。现代包若还带 `lib/app/sq.version`，也会经过正常解压路径。链接描述项延迟到目标文件就位之后处理。[bundle.rs L300–395](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L300-L395)
- 主程序存在性检查在解压后。然后生成快捷方式、执行安装钩子、登记卸载项、非静默时带原始应用参数拉起主程序。交互首次启动用环境变量，静默安装仍有安装钩子。[install.rs L225–256](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L225-L256)

预览版新增 `--noStub`，构建端可省去根启动器，但仍有 Update.exe 和业务入口。解压时还细分了 sq.version 写入错误与缺少 nuspec，写入被拒绝或文件被占用时保留原始错误，更容易定位问题。[可选启动器](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L106-L119) · [落盘错误分类](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L313-L325)

### 覆盖安装的回滚边界

旧根通过 `with_extension(random_string(16))` 生成旁路目录。`install_impl` 成功后尽力删除旧根，返回错误时若有旧根则尝试停新进程、删除新根、把旧根改回。恢复步骤的错误被忽略。旧根刚改名到进入 `install_impl` 前，建空目录、取锁等的提前返回并未被此恢复分支包住。全新安装无旧根，且没有统一撤销注册表、快捷方式和第三方运行时的事务。进程中断也不会执行函数末尾的恢复。[install.rs L103–168](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L103-L168)

## 5. 定位、锁与可写性

| 调用方 | 推断方法 | 容易误判的地方 |
|---|---|---|
| .NET 主程序 | 先看上一级 Update.exe 和同目录 sq.version。兼容 app-版本，另有嵌套在 current 下的处理 | 直接运行 publish 目录通常没有安装身份，不能据 AssemblyVersion 推断安装版 |
| 原生 Update | 可按自身路径、显式 root 或当前应用上下文定位 | rootDir 和 packageDir 可能不同。命令行显式参数必须保留到提权子进程 |
| 常规更新 | R 可写时使用 R 下 P，受限时可落到用户 LocalAppData 下的 packages 和 Update.exe | P 与 R 可能跨卷，不能把任意 P 当作可改名进 R 的 staging |
| portable / MSI | 根标志分别为 `.portable` 和 `.msi-installed` | portable 跳过部分 Shell 集成，MSI 走独立卸载所有权 |

参见 [WindowsVelopackLocator.cs L59–162](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L59-L162)、[locator.rs L133–184](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L133-L184)、[locator.rs L380–472](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L380-L472)、[update.rs L166–187](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L166-L187)。Windows 日志默认查 `%LOCALAPPDATA%\velopack\velopack_{id}.log`，未解析身份查通用日志，原生端另有临时目录回退。[logging.rs L56–80](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/logging.rs#L56-L80)、[WindowsVelopackLocator.cs L164–176](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L164-L176)

.NET 下载用 `FileShare.None` 打开 `P\.velopack_lock` 并调用文件锁；Rust 端用 `share_mode(0)` 独占打开同一路径。依赖句柄生命周期，不依据文件是否存在判断忙闲。下载、安装和 apply 各有自己的作用域，下载结束到 apply 启动之间会释放锁。不能从这里推出普通启动与卸载也持同一把锁。[UpdateManager.cs L533–545](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L533-L545)、[LockFile.cs L118–135](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/LockFile.cs#L118-L135)、[lockfile.rs L110–131](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/lockfile.rs#L110-L131)、[locator.rs L349–356](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L349-L356)

## 6. Shell、主程序与维护工具

### 两条启动路径

1. 新建的 lnk 把 target 和 icon 指向 `R\current\<mainExe>`，working directory 为 current，另写 AppUserModelID。按 `next_locations - prev_locations` 计算要补建的位置，尽量保留用户删除的选择。扫描现有链接，目标失效时修正，图标和 AUMID 同步，标题变更还会选择重命名候选。[shortcuts.rs L81–184](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/shortcuts.rs#L81-L184)、[shortcuts.rs L196–242](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/shortcuts.rs#L196-L242)
2. 生成 Stub 时，用户也可直接运行 `R\<PackTitle 或 PackId>.exe`。根启动器[优先用 PackTitle，无标题才取 PackId](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L409-L414)。Stub 在同目录查 Update.exe，转发 `start -- <原参数>`，允许前台切换并退出。Update 尝试定位，失败可读本地 Full 的清单，有旧 app-* 目录时另走迁移并用 PostOnly 模式。有正常安装时取主程序或显式 exe，设 current 为 cwd 后 spawn。[stub.rs L19–54](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/stub.rs#L19-L54)、[start_windows_impl.rs L61–133](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/start_windows_impl.rs#L61-L133)、[start_windows_impl.rs L136–174](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/start_windows_impl.rs#L136-L174)

[官方 Windows 说明](https://docs.velopack.io/packaging/operating-systems/windows) 介绍了根级稳定入口。排查某个快捷方式绕过 Stub 时，优先核对这个版本的实际 lnk target。对于希望每次启动都能修复中断事务的 flup，应让所有受管入口都指向稳定 Launcher。

### 钩子是短命主程序进程

| 事件 | 参数或环境 | 版本与超时 | 失败效果 |
|---|---|---|---|
| 安装 | `--veloapp-install <v>` | 新版，30 秒 | 显示警告后继续 |
| 更新前 | `--veloapp-obsolete <v>` | 旧版，15 秒 | 调用方忽略返回值 |
| 更新后 | `--veloapp-updated <v>` | 新版，15 秒 | 调用方忽略返回值 |
| 卸载 | `--veloapp-uninstall <v>` | 旧版，原生调用传 60 秒 | 继续清理 |
| 首次运行 | `VELOPACK_FIRSTRUN=true` | 正常进程 | SDK 处理后继续正常启动 |
| 更新后重启 | `VELOPACK_RESTART=true` | 正常进程 | 抑制本次自动应用，含失败时尝试的重启 |

`run_hook` 用主程序路径和 current 工作目录，退出码 0 视为成功，超时尝试终止。在启动成功并走完等待分支后还会清理根下残留进程。因此回调里别启动长期后台进程。SDK 入口先匹配参数、解析版本、回调、退出；必须早于单实例锁、UI、数据库打开。C# 回调注释中的卸载时间与这里的调用实参有差异。[util.rs L19–62](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/util.rs#L19-L62)、[install.rs L244–255](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L244-L255)、[apply_windows_impl.rs L162–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L162-L172)、[apply_windows_impl.rs L184–189](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L184-L189)、[uninstall.rs L18–28](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/uninstall.rs#L18-L28)、[VelopackApp.cs L153–222](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L153-L222)、[VelopackApp.cs L227–286](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L227-L286)

### 卸载登记与删除顺序

`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\<id>` 记录 DisplayName、DisplayVersion、DisplayIcon、InstallDate、InstallLocation、Publisher、EstimatedSize、Language、NoModify、NoRepair。卸载指令为带引号的 Update 路径加 `--uninstall`，静默指令再加 `--silent`。预览版的 EXE 和 MSI 更新登记均保留完整 SemVer，包括预发布标识与构建元数据。更新时 ID 改变会尝试移除旧项；MSI 已有独立登记时只更新相应显示版本。[registry.rs L7–108](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/registry.rs#L7-L108)

`Update.exe uninstall` 或兼容别名 → 定位 → MSI 拒绝并提示走 msiexec → 停进程 → 卸载钩子 → 移除根关联快捷方式 → 尝试清空根与 `%TEMP%\velopack_<id>` → 删除卸载登记 → 关闭进度 → 如需自删除，启动延迟清理进程。预览版用 cmd 启动本地回环 ping 做约 3 秒延迟，标准输入输出和错误句柄均重定向至空设备，避免依赖控制台输入。多项失败仅记录或忽略，成功返回不能保证磁盘已空。[update.rs L313–318](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L313-L318)、[uninstall.rs L6–52](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/uninstall.rs#L6-L52)、[self_delete.rs L8–30](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/self_delete.rs#L8-L30)

这解释了为什么业务数据不能放在安装根内。flup 的卸载应对清单所有权、路径和重解析点逐项复核，自删除由根外受信辅助进程等待句柄后执行，避免把动态路径插入命令解释器。
