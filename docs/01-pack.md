# 01 · 从发布目录到 Windows 安装包和更新源

[总览](../README.md) · [Windows 安装与卸载](02-windows.md) · [SDK 与更新](03-update.md) · [本地实验](06-lab.md)

依据 [Velopack 1.3.39-g8d2844f 预览版发布记录](https://github.com/velopack/velopack/releases/tag/1.3.39-g8d2844f)，下文源码和测试样本全部固定在提交 `8d2844f324a69bd848719ef465b1ae12c5060524`。本章主要分析 Windows 主机上的 Release 版 vpk、Rust Setup 和 Update、C# SDK。本章的历史样本只做只读检查。预览版实际打包与上游回归测试的范围见 [实验记录](06-lab.md)。

**打包器只生成一次 Full。** 各分支共用预处理和可选内部签名完成后的应用目录。Full 是带清单的 ZIP，Setup 原样携带 Full，Delta 来自两份 Full 解开后的文件树。Portable 和 MSI 分别从应用目录另行排布。这个区别决定了哪些产物可以重复使用、哪些文件的摘要应该一致。[构建调度](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L111-L192) · [Windows 产物生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L222-L321) · [差分生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L60-L130)

## 1. 构建依赖和输入约束

下图表示数据依赖。调度器在 Windows 上允许 Portable 与 Full、Setup 与 Delta 的任务重叠。不能据此推断每个阶段必然并行。MSI 位于 Setup 任务内，关闭安装包分支也会跳过 MSI。[调度和汇合](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L113-L191) · [MSI 分支条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L252-L282)

```text
发布目录 + 参数 → 校验、定位入口 → 拷贝至临时目录、注入辅助文件 → 内部签名
    ├─→ Portable.zip
    ├─→ MSI 文件树 → WiX → 外部签名
    └─→ Full.nupkg
          ├─→ Setup 模板 + Full → 外部签名
          └─→ 与上一版 Full 比较 → Delta.nupkg
全部任务完成 → 逐个移动到输出目录 → assets.<channel>.json → 扫描所有 nupkg 重写更新索引
```

1. **输入是已发布的目录。** `--packId`、`--packVersion`、`--packDir` 标识应用、版本、目录。校验 NuGet ID、语义版本、通道、RID 和正则。Windows 入口候选为 `--mainExe` 或包 ID，再尝试追加 `.exe`，找到后写成相对路径并统一斜线。显式入口选项另有 `.exe` 扩展名校验。[CLI 参数](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/PackCommand.cs#L64-L108) · [公共校验](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackOptionsValidator.cs#L9-L22) · [Windows 校验](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackOptionsValidator.cs#L10-L27) · [入口搜索](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L83-L109) · [Windows 候选路径](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L401-L407)
2. **读取构建历史。** 通道默认 `win`，显式通道转小写。枚举输出目录第一层 `*.nupkg`，从包内清单取通道并分组。若通道内已有大于等于目标版本的资产，进入确认逻辑，未确认则失败。基包取同通道中严格小于目标的最高 Full。这个筛选函数没有按包 ID 或 CPU 再过滤。干净的 CI 输出目录里没有基包，就不会自动生成增量。[初始化](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L42-L74) · [通道默认值](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/DefaultName.cs#L60-L71) · [扫描和选基包](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L24-L70) · [Delta 条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L165-L178)
3. **检查应用接入。** 默认尝试加载 .NET 程序集，用 IL 搜索 `VelopackApp.Run`，先搜入口，再搜模块其余方法。只在其他方法找到会告警，完成扫描仍未找到会抛错，拿不到托管程序集可直接返回。还尝试比较 SDK 与工具版本。该步骤不运行应用，亦无法证明启动时该调用一定执行。[检查入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L47-L54) · [检查和异常分支](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CompatUtil.cs#L25-L79) · [IL 搜索](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CompatUtil.cs#L81-L140)
4. **复制和改写。** Windows 递归复制到临时目录，对目标路径应用内建过滤规则（createdump、vshost、nupkg）与 `--exclude` 正则，后者 CLI 默认匹配 PDB，自定义值会替换此默认值。写入 `sq.version` 并选取更新器。删除暂存根目录中内容含 `clickonce` 的 `*.application`，按需改写更新器图标，再将它以 `Squirrel.exe` 存入暂存目录。默认还从模板生成 `<标题或ID>_ExecutionStub.exe` 并复制主程序资源。[默认规则](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L31-L34) · [复制逻辑](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L309-L351) · [CLI 默认值](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/PackCommand.cs#L105-L120) · [Windows 预处理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L56-L122) · [启动器资源](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L323-L337) · [启动器命名](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L409-L414)
5. **构建开关。** `--delta` 默认 `BestSpeed`，设为 `None` 可跳过。`--noPortable` 和 `--noInst` 分别关闭便携包和安装包，验证器禁止同时关闭两项。Windows 主机上 `--msi` 可追加生成 MSI。新增的 `--noStub` 只跳过根目录启动器，保留主程序和更新器。[打包选项](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/PackCommand.cs#L92-L120) · [互斥约束](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackOptionsValidator.cs#L19-L22) · [Windows 专有参数](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/WindowsPackCommand.cs#L98-L111)

**容易忽略的顺序问题。** 若进入预处理时 RID 未指定架构，生成 `sq.version`、选 Update 和可选 Stub 的时间都早于从主程序 PE 推断 CPU。Release 版辅助文件查找器在缺少架构时退回 x86。根目录 nuspec、Setup 模板与 WiX 原生模块则在推断后生成或选择。例如主程序是 x64 时，包内可能出现 x86 更新器、未写 `machineArchitecture` 的 `sq.version` 和声明 x64 的根清单。打包时显式传 `--runtime win-x64` 可让各阶段使用同一目标架构。[调用次序](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L66-L121) · [Update 选择](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/HelperFile.cs#L9-L31) · [Setup 和 Stub 选择](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/HelperFile.cs#L91-L127) · [根清单生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L286-L304) · [显式架构测试](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Pack.Tests/WindowsPackTests.cs#L432-L475) · [PE 推断](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L388-L399) · [WiX 模块选择](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/HelperFile.cs#L51-L64)

## 2. 一份应用目录对应的分发产物

以下为假设应用 ID `Acme`、标题 `Acme Desk`、主程序 `Client.exe`、版本 `2.0.0` 的命名示例。nupkg 的版本经过 `ToNormalizedString()`，仅 Windows 默认通道省略其中的通道后缀。其余三个交付文件都带通道，默认命名不带版本。[命名规则](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/DefaultName.cs#L5-L71)

| 用途 | 默认通道 | 自定义通道名示例 |
|---|---|---|
| 全量更新和安装载荷 | `Acme-2.0.0-full.nupkg` | `Acme-2.0.0-beta-x64-full.nupkg` |
| 差分更新 | `Acme-2.0.0-delta.nupkg` | `Acme-2.0.0-beta-x64-delta.nupkg` |
| 单文件安装器 | `Acme-win-Setup.exe` | `Acme-beta-x64-Setup.exe` |
| 便携版 | `Acme-win-Portable.zip` | `Acme-beta-x64-Portable.zip` |
| Windows Installer | `Acme-win.msi` | `Acme-beta-x64.msi` |

### Full 内部布局

```text
Acme-2.0.0-full.nupkg
├── Acme.nuspec
├── [Content_Types].xml
├── _rels/.rels
├── setup.ico                         可选
├── splashimage.gif                   可选，扩展名沿用输入
└── lib/app/
    ├── sq.version                    应用侧 XML 清单
    ├── Squirrel.exe                  更新器在包内的名字
    ├── Acme Desk_ExecutionStub.exe   默认生成，--noStub 时省略
    ├── Client.exe
    └── 其他应用文件及子目录
```

- **身份和启动。** 根清单的 `package/metadata` 包括 `id/title/description/authors/version/channel/mainExe/os/rid`，标题和作者缺省回退到 ID。RID 输出不带系统版本，另按条件写 `osMinVersion` 和 `machineArchitecture`。指定 `--releaseNotes` 后，打包器把非空的 Markdown 和渲染后的 HTML 分别写入 `releaseNotes`、`releaseNotesHtml`，用 CDATA 包装。预览版的 C# `UpdateManager` 可通过 `CurrentReleaseNotesMarkdown` 与 `CurrentReleaseNotesHtml` 读取本地已安装版本的说明。[XML 生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L198-L263) · [缺省值](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L404-L406) · [读取本地清单](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L80-L95) · [SDK 属性](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L51-L61)
- **Windows 扩展。** 暂存前组装 `runtimeDependencies`、`shortcutLocations`、`shortcutAumid`、`splashProgressColor`。空值跳过。运行时选项为经校验的依赖标识列表，快捷方式默认 `Desktop,StartMenuRoot`。图标、启动图片作为独立 ZIP 项放在根目录。[扩展项](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L56-L64) · [依赖解析](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L138-L220) · [默认快捷方式](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/WindowsPackCommand.cs#L93-L96) · [资源命名](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L315-L321)
- **图标有两种存放方式。** `--icon` 指定的 ICO 原文件随包写成 `setup.ico`。写入 Update 与 Setup 的 PE 资源时，新版 `IcoReader` 解析目录和帧头，保留可用 PNG 或 DIB 帧的原始字节，跳过越界或无法识别的帧。目录截断或没有可用帧会报错。Stub 则复制主程序的资源，可能显示另一枚图标。[目录校验](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/IcoReader.cs#L86-L132) · [逐帧处理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/IcoReader.cs#L143-L198) · [图标资源](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/ResourceEdit.cs#L44-L74) · [Stub 资源来源](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L323-L337)
- **归档。** 枚举后缀生成内容类型表，`_rels/.rels` 的 `R1` 指向根清单。C# 读取器按后缀选择首个 nuspec，按需读取首个以 `Squirrel.exe` 结尾的项。EasyZip 用 UTF-8 条目名、正斜线和默认 Optimal 压缩，普通文件时间固定到 1980-01-01，目录内文件排序，子目录压栈没有显式排序。不要把方法名中的 Deterministic 当成跨实现、跨平台逐字节相同的承诺。[归档入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L286-L305) · [内容类型与关系](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L372-L402) · [读取器](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/NuGet/ZipPackage.cs#L18-L58) · [ZIP 写入](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/EasyZip.cs#L88-L205) · [路径处理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/EasyZip.cs#L207-L226)

### Portable 与 MSI 共享的目录约定

两者均复制应用目录至 `current/`，把 `Squirrel.exe` 以 `Update.exe` 名放在根目录并移除 `current/` 内的旧名。默认将启动器移至根目录并去掉 `_ExecutionStub`，本例为 `Acme Desk.exe`，主程序仍为 `current/Client.exe`。Portable 写空文件 `.portable` 后压 ZIP。MSI 写 `.msi-installed` 后走 WiX。两者的暂存目录都未复制 Full 作为基包。[目录生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L252-L313) · [启动器名称回归测试](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Pack.Tests/WindowsPackTests.cs#L100-L151)

**省略启动器时，入口在哪里？** 使用 `--noStub` 后，Portable 用户直接运行 `current/Client.exe`。MSI 的快捷方式、卸载项图标和结束页启动按钮也改指向这个文件，快捷方式的工作目录设为 `current/`。打包器在生成 Full 前就跳过 Stub，因此即使旧更新器照常扫描包内的 `*_ExecutionStub.exe`，也没有自动生成的启动器可供恢复。该开关不会主动清理旧安装根目录已存在的启动器，也不会过滤发布目录里自带的同后缀文件。[跳过生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L98-L115) · [Full 与 Portable 断言](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Pack.Tests/WindowsPackTests.cs#L154-L201) · [MSI 启动路径](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/MsiTemplateData.cs#L28-L37) · [更新时同步](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L242-L245) · [按后缀提取](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L271-L297) · [MSI 入口断言](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Packaging.Tests/MsiTests.cs#L665-L689)

MSI 分支根据目标 CPU 选择 WiX 架构和原生辅助模块，默认产品版本为 `major.minor.patch.0`，可用 `--msiVersion` 覆盖。升级 GUID 和组件生成种子从两个含包 ID 的字符串分别派生。模板嵌入 CAB，打入整棵准备好的目录树，支持用户级、机器级或可选范围。安装时可用 `VELOPACK_INSTALLDIR` 指定目录，执行序列只在 `NOT Installed` 时应用覆盖值，维护与卸载沿用已注册路径。模板隐藏默认卸载项，另写指向 `msiexec.exe /x [ProductCode]` 的卸载项。[WiX 模板参数](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/MsiBuilder.cs#L138-L184) · [编译调用](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/MsiBuilder.cs#L186-L225) · [安装范围](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L2-L24) · [注册卸载](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L101-L118) · [文件来源](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L187-L195) · [安装目录条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L149-L177)

**同一 MSI 版本也能升级。** 例如 `2.0.0-beta.1` 和 `2.0.0` 默认都映射到 `2.0.0.0`。模板允许同版本升级，并在 `InstallValidate` 之后、写入新文件之前移除旧产品。新包检测到 `WIX_UPGRADE_DETECTED` 时，在通道修正后调用 `--veloapp-updated`。旧产品的清理由旧 MSI 自带的动作执行，迁移时要核对旧包的模板。[升级顺序](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L18-L24) · [钩子与清理条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L258-L286) · [更新钩子](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/wix-dll/src/lib.rs#L384-L399)

| 本版 MSI 被移除的场景 | 自定义清理动作 |
|---|---|
| MSI 主要升级（MajorUpgrade），设置了 `UPGRADINGPRODUCTCODE` | 尝试移除 `current/`，删除安装目录和用户后备目录的 `packages/` 下已下载的 nupkg，保留 `packages/` 中的 `.betaId` 等其他文件，以及 `current/` 外的用户数据。跳过卸载钩子及用户清理。[升级分支](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/wix-dll/src/lib.rs#L149-L195) · [升级回归测试](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Packaging.Tests/MsiTests.cs#L870-L909) |
| 完整卸载 | 尝试停止进程并清理安装目录。另以用户身份清理快捷方式、后备目录和临时目录。按安装范围清理 HKCU 或 HKLM 下的 `MSI:<AppId>` 卸载项。模板允许清理动作失败。[清理动作配置](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L213-L227) · [两种身份的清理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/wix-dll/src/lib.rs#L197-L255) |

## 3. Setup 的二进制布局与签名顺序

### 3.1 如何定位 Full

Setup 模板在编译时保留一个 `#[used]` 的 48 字节静态数组。令 `H` 为该数组在文件中的起始偏移，`P` 为追加前模板大小，`N` 为 Full 的字节长度。下表中的区间均为左闭右开，位置按整个 EXE 的文件偏移计算。[Rust 占位区与读取](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L19-L58) · [C# 写入](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/SetupBundle.cs#L43-L85)

| 字节区间 | 长度 | 初始值与封包后的含义 |
|---|---:|---|
| `[H, H+8)` | 8 | 全零 → `P`，有符号 64 位 |
| `[H+8, H+16)` | 8 | 全零 → `N`，有符号 64 位 |
| `[H+16, H+48)` | 32 | 固定魔数，保持原值 |
| `[P, P+N)` | N | Full 逐字节副本，直接交给 ZIP 读取器 |
| `[P+N, EOF)` | 可变 | 不属于载荷，可能有对齐数据及签名相关内容 |

```text
94 f0 b1 7b 68 93 e0 29  37 eb 34 ef 53 aa e7 d4
2b 54 f5 70 7e f5 d6 f5  78 54 98 3e 5e 94 ed 7d
```

**写端。** 先复制目标架构的 Setup，写版本资源及可选图标并提交。以追加方式打开该文件，取当前位置为 P，将 N 字节原样复制进去。接着内存映射文件，用 KMP 找到第一段 `16 个零字节 + 固定魔数`，仅覆盖前 16 字节。随后刷新修改时间，再找魔数，从其前 16、8 字节回读两个值并检查非零。C# 注释曾写“64 bytes”，两个实现中的常量实际均为 **32 字节**。它是定位标记，不承担载荷摘要校验。[资源和封装次序](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L233-L250) · [魔数和回读](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/SetupBundle.cs#L8-L41) · [写入与回读检查](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/SetupBundle.cs#L43-L118) · [查找算法](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/SetupBundle.cs#L183-L209)

**辅助程序自带的资源。** 预览版编译 Rust 模板时分别写入 `OriginalFilename`。例如更新器在 Full 里名为 `Squirrel.exe`，原始文件名仍为 `Update.exe`。打包器会替换 Setup 的整个版本资源，Stub 也会复制主程序资源，检查最终文件时要区分这两次写入。x86 和 x64 的辅助程序及 WiX DLL 还链接了兼容 Windows 7 的导入适配代码，应用本身及其运行时仍需单独检查兼容性。[逐个编译资源](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/build.rs#L18-L71) · [替换资源](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/ResourceEdit.cs#L76-L120) · [兼容范围](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/win7-shims/src/lib.rs#L1-L17)

**读端。** Rust 用 volatile 读取静态槽位，避免编译器把模板中原有零值当成永远不变的常量。C# 用 `BitConverter.GetBytes`，Rust 用 `i64::from_ne_bytes`，两端依赖本机字节序，在本节讨论的 Windows 架构上按小端理解。两个字段均为正数时映射自身文件，只传入 `[P, P+N)`。签名证书表中携带的可选通道覆盖值另行读取，多个可识别值取最后一个。调试版允许通过 `--debug` 传独立包。[读取字段](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L30-L58) · [调试和正常入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L170-L205) · [通道覆盖值](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L208-L223)

**自研建议。** 在格式中明确小端、版本、头长、载荷类型和摘要。打包时仅在未追加的模板里查找占位区并要求唯一，回读时核对 P、N 与原始载荷摘要。解析前验证 `0 < P <= fileSize` 且 `0 < N <= fileSize - P`，再作地址宽度转换。这样既不依赖载荷恰好在文件末尾，也不必先计算可能溢出的 `P + N`。上游此处的写后检查只验证非零，运行端使用正数判断后直接切片。[写端检查范围](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/SetupBundle.cs#L16-L41) · [读端范围](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L188-L205)

### 3.2 两次签名的边界

| 阶段 | 处理对象及顺序 | 依据 |
|---|---|---|
| 内部 | 预处理完成后，递归选择 `.exe`、`.dll`、`.node`，忽略扩展名大小写。按完整路径应用 `--signExclude`。候选树包含更新器以及默认生成的启动器 | [内部签名调度](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L116-L152) · [枚举](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L35-L45) · [扩展名](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/PathUtil.cs#L85-L91) |
| 封装 | Full 和 Portable 读取处理后的应用文件，Delta 差分的对象也包含这些最终字节。Setup 先写资源、追加 Full、回填长度。开启 MSI 时先产出 WiX 结果 | [构建依赖](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L131-L181) · [Setup 与 MSI](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L231-L278) |
| 外部 | 对 Setup 和可选 MSI 调用同一个签名入口。此调用列表不包括 ZIP、nupkg 和 JSON。没有配置签名参数时仅告警并返回 | [外层签名](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L275-L282) · [签名配置](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L339-L375) |

`--signTemplate`、`--signParams`、`--azureTrustedSignFile` 最多选一项。Windows 上三种路径都会跳过已被系统判为 `SignedAndTrusted` 的文件，检查状态出错时记录错误并继续尝试签名。`--signParallel` 默认 10，允许 1 到 1000，含义取决于签名方式。[参数校验](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackOptionsValidator.cs#L15-L27) · [默认值](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/WindowsPackCommand.cs#L69-L86) · [可信状态](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CodeSign.cs#L24-L61) · [签名分派](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L339-L375)

| 选项 | 每次处理哪些文件 | 如何执行 |
|---|---|---|
| `--signParams` | 每批至多 `--signParallel` 个文件 | 仅 Windows，调用自带的 `signtool.exe sign`。等待本批退出后再启动下一批，非零退出码会中断构建。[命令和退出码](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CodeSign.cs#L102-L152) |
| `--signTemplate` | `{{file}}` 每次一个文件，`{{file...}}` 按上限分批 | 每批用原模板重新替换路径。Windows 为每个路径加双引号并交给 `cmd.exe /S /C`。Linux、macOS 上交叉打包 Windows 应用时，按 Bash 引号上下文替换并交给 `bash -c`，避免后续批次重复转义。[占位符与分批](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CodeSign.cs#L76-L126) · [路径处理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CodeSign.cs#L154-L193) · [命令解释器](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CodeSign.cs#L234-L255) |
| `--azureTrustedSignFile` | `--signParallel` 限制同时签名的 PE 文件数，完成后逐个签 MSI | 预览版内置托管 Authenticode 签名器，在 Windows、Linux、macOS 均可签 PE。MSI 仅在 Windows 通过 AzureSign.Core 调用系统签名接口。[筛选和调度](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigner.cs#L177-L245) · [MSI 串行处理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigner.cs#L247-L279) · [MSI 签名与复核](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/MsiAzureSigner.cs#L13-L101) |

**Azure 签名会话。** 将 `metadata.json` 路径交给 `--azureTrustedSignFile` 或 MSBuild 属性 `VelopackAzureTrustedSignFile`。必填字段为 `Endpoint`、`CodeSigningAccountName`、`CertificateProfileName`。默认使用 `DefaultAzureCredential`，传入 `AccessToken` 时改用静态令牌。首次需要签名时创建会话，内部与外部签名共用凭据、客户端和证书链，构建结束时释放。[MSBuild 传参](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Build/Velopack.Build.targets#L88-L94) · [元数据和凭据](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigningMetadata.cs#L84-L123) · [会话复用](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigner.cs#L70-L121) · [释放时机](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L24-L33)

PE 签名器在本地计算摘要，调用 Azure 签名服务，取得签名和时间戳后再写回文件。若检测到证书轮换且取得了不同的新证书，会重签一次。非 Windows 主机上，Azure 分支通过 PE 中是否已有证书表决定跳过与否，这一步无法确认 Windows 是否信任证书。[PE 写入](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/PeAuthenticodeSigner.cs#L19-L34) · [远端请求](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigningClient.cs#L117-L175) · [证书轮换](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigner.cs#L281-L314) · [跨平台跳过条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigner.cs#L158-L188)

**实现启示。** 在生产构建中明确区分“无需签名”“已签名且签名者符合本应用政策”和“签名失败”。内部二进制定稿后再生成差分，避免签名步骤改变目标字节。外层签名完成后重新打开安装器核对内嵌载荷。更新源若需要独立发布者认证，应另行签署更新清单并在客户端验签。

### 3.3 对仓库旧样本的只读复核

[LegacyTestApp-Velopack1298-Setup.exe](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/fixtures/LegacyTestApp-Velopack1298-Setup.exe) 是此提交保存的历史样本。读取字节后查找上述魔数，找到 1 处，偏移为 1,763,136。向前 16 字节读出 H 处两个小端整数，得到以下结果。

| EXE 大小 | H | P | N | P + N | ZIP 结果 |
|---:|---:|---:|---:|---:|---|
| 4,381,000 | 1,763,120 | 2,582,016 | 1,798,984 | 4,381,000 | 12 项，全部通过 CRC |

切片起始字节为 `50 4B 03 04`，可读到 `LegacyTestApp.nuspec`、`lib/app/sq.version`、`lib/app/Squirrel.exe`、`lib/app/TestApp_ExecutionStub.exe`。这里只能确认该历史样本符合上述结构。样本的 `P + N == 文件大小` 不应成为解析规则。

## 4. Delta 的生成、应用与失败处理

### 4.1 生成端如何表达文件变化

打包器要求基包版本严格低于目标。将二者各解压一次，按相对路径索引旧文件，遍历新版 `lib` 下的文件，在新版暂存树中就地将文件替换为相应的记录。最终压缩的是整棵修改后的新树，故根清单及资源随目标版本完整携带。并行度为 `clamp(逻辑处理器数 − 1, 1, 8)`。本版单文件差分失败会让整次差分构建失败。[版本与路径前置条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L28-L56) · [展开和并行设置](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L58-L84) · [逐项生成及错误处理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L86-L164)

| 旧版与新版的关系 | Delta 中的条目，以 `lib/app/` 为前缀 | 应用后的含义 |
|---|---|---|
| 仅新版有 `a.txt` | 原文件 `a.txt`，没有伴随校验文件 | 新建该文件 |
| `b.dll` 字节不变 | 零字节的 `b.dll.diff` 和 `b.dll.shasum` | 保留旧文件 |
| `c.exe` 字节改变 | `c.exe.zsdiff` 和非空 `c.exe.shasum` | 用旧文件作字典生成新版 |
| 仅旧版有 `d.dat` | 没有对应条目 | 通过未被访问的路径集合推断删除 |
| `e.txt` 改名为 `f.txt` | 只有完整的 `f.txt` | 属于新增和删除的组合 |

比较先看长度，同为零字节直接相等，否则按 10 MiB 窗口内存映射并逐块比较。改变文件的 `.shasum` 文本按 `<新文件 SHA1> <原文件名>.shasum <新文件字节数>` 生成，哈希对象是修改后的完整文件。此处没有挑选“补丁和原文件中较小者”的步骤。[文件比较](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L166-L208) · [生成规则](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L99-L129) · [校验行格式](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/ReleaseEntry.cs#L135-L143) · [摘要和长度](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/ReleaseEntry.cs#L348-L355) · [上游断言](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Pack.Tests/WindowsPackTests.cs#L274-L311)

**只读复核。** 此提交的历史样本 [Clowd-3.4.288-delta.nupkg](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/fixtures/Clowd-3.4.288-delta.nupkg) 中有 1,069 对空 `.diff` 与空 `.shasum`，以及 11 对非空 `.zsdiff` 与非空 `.shasum`。样本使用 `lib/native/`，当前 Windows 生成器使用 `lib/app/`。上游另将这份样本用于三段补丁串联测试。[历史样本测试](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Packaging.Tests/DeltaPackageTests.cs#L8-L33) · [当前文件树生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L286-L304)

### 4.2 Zstandard 参数和资源成本

生成端在 Windows 查找自带 `zstd.exe`。对单个改变文件，核心参数如下。[工具定位](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/HelperFile.cs#L66-L72) · [参数构造](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Zstd.cs#L17-L53)

```text
zstd --patch-from OLD -o PATCH --force --single-thread NEW
```

- 令 `L` 为旧文件字节数。对于正数，`windowLog = floor(log2(L)) + 1`，零长度时函数返回的最终值为 1。达到 27 就添加 `--long=<windowLog>`，超过 30 拒绝生成。因此阈值从 64 MiB 开始生效，单个**需要差分的旧文件**达到 1 GiB 就会触发拒绝。这个限制不适用于所有新文件或整个 nupkg。[窗口计算](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Zstd.cs#L22-L43) · [高位函数](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Zstd.cs#L116-L126)
- `BestSize` 追加 `-19`、`--zstd=targetLength=4096` 和 `--zstd=chainLog=30`。每个子进程单线程，不同文件可并行。Rust 解码会将整个旧文件读入内存作为字典，补丁通过缓冲读取器流式解压，窗口值达到 27 时显式设置解码上限。[压缩选项](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Zstd.cs#L33-L52) · [文件并行](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L133-L144) · [Rust 解码](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/patch.rs#L9-L52)

**非 ASCII 路径。** Windows 上，只要字典、输入、输出任一路径含非 ASCII 字符，C# 包装器就把前两个文件暂时移到独立临时目录，以 `dict`、`input`、`output` 三个相对名调用 zstd，避开 `zstd.exe` 的 ANSI 参数转换。它在 `finally` 中移回输入，成功后再移回结果。这个处理同时覆盖 `vpk` 的补丁生成和还原。Rust `Update.exe patch` 直接使用解码库。[暂存和恢复](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Zstd.cs#L55-L114) · [含非 ASCII 文件名与目录的测试](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Packaging.Tests/ZstdTests.cs#L8-L41) · [Rust 解码入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/patch.rs#L9-L40)

### 4.3 Windows 客户端实际走哪条还原路径

**C# SDK 选链并调用 Update。** 本地没有 Full，或找不到目标版本的 Delta，直接选 Full。否则收集 `本地版本 < Delta 版本 <= 目标版本` 的各项，按版本递增交给补丁进程。默认超过 10 段、合计字节数大于 Full 也会改用 Full。每个下载的 Delta 做包级校验，随后运行下列命令。等待超过 5 分钟会终止进程，非零退出码按失败处理。正常应用环境捕获差分路径异常后尝试完整下载。[策略](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L188-L213) · [默认上限](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L118-L126) · [下载和回退](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L271-L300) · [传参与等待](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L379-L451)

```text
Update.exe patch --old BASE --output TARGET.partial [--root ROOT] --delta D1 --delta D2
```

**Rust 逐段改造暂存树。** 输入是本地缓存的基准 nupkg。补丁阶段不需要改动运行中的 `current/`。Update 创建临时路径，优先使用应用定位器，失败时退到系统临时目录。命令结束后尝试清理。[命令入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L229-L260) · [处理循环](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/patch.rs#L54-L169)

```text
解开 BASE 到 _work
按参数顺序依次处理每一个 Delta
    解开到 delta_i，初始化本轮 visited 为空
    对每个相对路径 r
        若 r 在 lib/ 以外，覆盖元数据并记录 r
        若 r 是 lib/ 下的补丁，去掉最后一个后缀得 t，先记录 t
            补丁长度为 0 时保留旧文件
            非空 .zsdiff 以 _work/t 为字典写出 delta_i/t，再重命名覆盖 _work/t
            其他非空 .diff 或 .bsdiff 报不支持
        若 r 是 lib/ 下的 .shasum，跳过
        其余 lib/ 文件作为新增文件复制并记录 r
    枚举 _work，删除所有不在本轮 visited 的文件，包括已移除的元数据
将最终 _work 压成一个完整 ZIP，输出至 TARGET.partial
```

**校验边界。** Rust 的删除失败为软错误，对 `.shasum` 的读取校验代码已注释。重新压缩经 WalkDir 仅枚举文件，用 Deflate 并逐文件整块读入。C# SDK 在差分成功后直接移动结果，未在这一分支将重建 ZIP 与远端 Full 的整包摘要比较。直接下载 Full 的路径则有明确的校验调用。[跳过校验文件和删除](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/patch.rs#L105-L185) · [Rust 重压缩](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/fastzip/mod.rs#L54-L86) · [两条成功路径](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L281-L300)

**另一条路径用于开发工具。** `DeltaPatchCommandRunner` 在 C# 里解包，依次经 `DeltaEmbedded` 调外部 zstd，再由 EasyZip 封包。C# 实现先打补丁，再删除旧文件、复制新增文件、同步元数据。上游 Windows 测试对单段和两段结果都做了 ZIP 字节相等断言，覆盖的是这个实现。不能将该断言直接套用到 Rust 的重压缩输出。[命令实现](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Commands/DeltaPatchCommandRunner.cs#L20-L48) · [zstd 包装](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaEmbedded.cs#L15-L32) · [C# 应用顺序](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackage.cs#L34-L115) · [不支持的格式](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackage.cs#L120-L146) · [字节相等断言](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Pack.Tests/WindowsPackTests.cs#L313-L347)

**可由实现推导出的限制。** 新增文件的扩展名若与 `.diff`、`.zsdiff`、`.bsdiff` 或 `.shasum` 碰撞，按后缀分派会产生歧义。零长度标记意味着复用旧文件，Rust 此分支未再次确认该文件存在。另一个限制是更新索引仅记录 Delta 的目标版本，未列出基包版本及其摘要。假设发布列表残存 1.0 和 3.0，3.0 的补丁实际依赖 2.0，单凭目标版本区间无法证明这条链连续。[后缀分派](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/patch.rs#L96-L138) · [字段定义](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackAsset.cs#L49-L77) · [选链](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L200-L212)

## 5. 构建清单、更新索引和远端上传

### 5.1 本地输出有三种不同的清单

产物先写入构建临时目录，全部任务完成后逐个覆盖移动到输出目录并重试暂时性失败。然后写本次构建清单，再重新扫描该目录的 nupkg、删除匹配 `RELEASES*` 的旧文件、逐通道重写索引。这一系列操作不具备整批原子提交的语义。应让每条产品发布流水线使用独立输出目录。[汇合点](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L180-L191) · [移动和写入](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/BuildAssets.cs#L37-L63) · [重扫与清理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L100-L133)

| 文件 | 内容、生成范围和读取者 |
|---|---|
| `assets.win.json` | 本次构建登记的资产数组，字段为 `RelativeFileName`、`Type`，可含 Full、Delta、Portable、Installer、Msi。上传工具读取它以定位要上传的文件。[结构与读取](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/BuildAssets.cs#L6-L41) · [持久化](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/BuildAssets.cs#L58-L77) |
| `releases.win.json` | 面向更新客户端的对象，顶层 `Assets` 数组。本地构建按通道收集目录中各版本的 nupkg，版本降序、同版本按枚举值 Full 在前。Setup、MSI、Portable 不参与这次扫描。[扫描](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L31-L43) · [排序](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L128-L133) · [类型枚举](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackAsset.cs#L13-L35) |
| `RELEASES` | 旧客户端迁移文件，其他通道为 `RELEASES-<channel>`。本地仅列通过版本过滤的 Full，排除有构建元数据或发布标签项含点的版本。按版本升序，每行形如 `SHA1 文件名 字节数`。[命名](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/CoreUtil.cs#L13-L33) · [过滤](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L107-L126) · [行格式](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/ReleaseEntry.cs#L135-L143) · [排序](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/ReleaseEntry.cs#L319-L329) |

下面是结构示意，摘要和长度仅为占位值。序列化器把枚举、语义版本写为字符串，空引用字段省略。包 ID、版本和说明来自 ZIP 内清单，大小和两个摘要对应最终 nupkg 的文件字节。判断 Delta 的依据是去掉扩展名后是否以 `-delta` 结尾，重命名也能改变这一分类。[资产构造](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackAsset.cs#L49-L103) · [分类](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackAsset.cs#L125-L128) · [JSON 设置](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/SimpleJson.cs#L9-L43)

```json
{
  "Assets": [
    {
      "PackageId": "Acme",
      "Version": "2.0.0",
      "Type": "Full",
      "FileName": "Acme-2.0.0-full.nupkg",
      "SHA1": "<SHA1>",
      "SHA256": "<SHA256>",
      "Size": 123456,
      "NotesMarkdown": "更新说明",
      "NotesHTML": "<p>更新说明</p>"
    }
  ]
}
```

### 5.2 远端索引由上传器重新组装

- **对象存储。** 读 `assets.<channel>.json`，仅将本次 Full 和 Delta 转成更新条目，再合入远端索引。同文件名本地优先。若设置保留策略，以第 N 新 Full 的版本为下界，过滤更早的各类条目。先上传所有构建资产，再以 `noCache: true` 上传 JSON 和旧格式文件，最后删除过期对象。远端旧格式文件仅取最新 Full。[分流](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/BuildAssets.cs#L18-L30) · [去重和兼容行](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L136-L163) · [上传次序](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Deployment/_ObjectStore.cs#L181-L240)
- **Git Release。** 使用已有发布或创建草稿。如果当前发布已经有同通道 JSON，则拒绝合并同名索引。上传本轮资产后，按本轮 Full 和 Delta 生成该发布的 JSON。只对默认 `win` 额外上传兼容文件，按配置发布草稿。[Git 发布实现](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Deployment/_GitRelease.cs#L176-L239) 预览版的 Gitea 适配器还会把草稿中为 `null` 的时间字段读为 `DateTime` 默认值，避免整条响应反序列化失败。[Gitea 时间字段](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Deployment/Gitea.cs#L57-L80)

由此可见，**本地目录扫描出的完整历史、对象存储合并后的历史、单个 Git Release 的资产集合是三个不同范围**。例如 CI 只取回上一版 Full 并产出本次发布，直接把本地 JSON 同步覆盖到已有对象存储，可能丢掉远端更早的 Delta 条目。[本地扫描](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L31-L43) · [远端合并](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Deployment/_ObjectStore.cs#L183-L209)

## 6. 对 flup 的实现建议与验收条件

以下是基于上述边界提出的设计取舍，不是 Velopack 已实现的行为。

| 建议 | 可执行的验收条件 |
|---|---|
| 先实现 Full、Setup、更新索引，其他格式独立开启 | 只保留版本 A 的产物和一个空构建目录，打包 B，验证有、无基包两种情况下均能交付可独立使用的 B Full |
| 在选工具、签名、生成清单前冻结产品 ID、目标架构、通道、版本及入口 | 用 x64、arm64 两组相同版本输入，验证工具 PE 架构、包内两处清单、索引分区都符合预期，不串用基包 |
| 明确包内保留名和路径规则 | 拒绝大小写折叠后重名、越界路径和辅助文件冲突。若采用显式操作清单，合法业务文件 `notes.diff` 应能原样交付 |
| 保持载荷只构建一次 | 从签名前、签名后两个 Setup 中按长度取出 Full，与独立 Full 比较字节。头字段非法、载荷截短时应得出可诊断的错误 |
| 将启动器作为显式选项 | 分别从有启动器、无启动器的版本升级到无启动器版本。确认 Full、Portable、MSI 中均无自动生成的 Stub，快捷方式可启动应用，旧根目录启动器的去留符合迁移策略 |
| 给 Delta 显式记录来源和目标文件清单摘要 | 基包错配、缺少中间补丁、旧文件缺失、删除失败都应触发整包回退。连续应用两段后按规范化路径、长度、摘要比对整个文件集合，包含更新器和清单 |
| 将下载校验和重建校验分开 | 下载验证归档摘要，重建验证经发布者认证的目标文件清单。切换 ZIP 压缩库后，文件集合相同仍可通过重建校验 |
| 发布文件与切换可见版本分开 | 先上传不可变版本资产，再有条件地切换索引。模拟任意一步中断、两次发布并发与 CDN 旧索引，确保仍可用旧索引取回其引用的全部包 |
