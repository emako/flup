# 06 · 两个可以复跑的 Windows 实验

[总览](../README.md) · [上游格式](01-pack.md) · [上游更新](03-update.md) · [flup 恢复算法](05-runtime.md)

## 1. 从零打两版真实 Velopack 包

实验环境为 Windows x64、本地 NTFS，.NET SDK 11.0.100 编译 net8.0，Python 3.12，NuGet 的 vpk 和 Velopack 固定预览版 1.3.39-g8d2844f。使用 PowerShell，在项目根目录执行以下脚本。需要可还原 .NET 8 目标包的 SDK、Python 3.10+ 和 NuGet 访问或本地缓存。

```powershell
.\lab\repro.ps1
```

[脚本](../lab/repro.ps1) 在 %TEMP% 下创建带 GUID 的独立目录并输出位置，使用 `dotnet tool install ... --tool-path`，不要求全局安装 vpk。保留实验产物便于检查。它运行打包工具与工具包自带的 Update.exe **patch**，不执行生成的 Setup、不安装 Probe、不发布、不配置签名、不操作快捷方式或卸载项。可传 `-Vpk` 指向等同版本的 tool-path 目录下的 vpk.exe，脚本依赖这一版的 vendor 布局。

### 实验控制变量

1. 写极小主程序，入口只调 `Velopack.VelopackApp.Build().Run()`，发布 win-x64 framework-dependent 应用。packId 用 FlupProbe，入口为 Probe.exe，故意让两者不同。
2. 加入固定随机种子的 262,144 字节 `测试 data.bin` 和 gone.txt，打 1.0.0。保留输出目录和编译结果，修改二进制首字节、删除 gone.txt、新增 added.txt，打 1.0.1。
3. 用 `vpk delta patch` 与客户端 `Update.exe patch` 分别对相同的 1.0.0 Full 加同一份 Delta，输出到两个新文件，均不覆盖官方 Full。
4. [检查器](../lab/inspect_vp.py) 从 releases.win.json 读长度和 SHA-256，定位 Setup 头并比较嵌入字节，逐路径比较各 ZIP 的解压后摘要、重复项、清单副本和增删结果，打印压缩长度差。仅面向本脚本产生的小型可信样本，不是生产 PE/ZIP 解析器。

5. 在单独的 nostub 目录用 `--noStub --releaseNotes notes.md` 再打同一版。检查 Full 中没有 `_ExecutionStub.exe` 且保留 Squirrel.exe；便携包中没有根 FlupProbe.exe，但 Update.exe 和 current/Probe.exe 都在。sq.version 中 Markdown 与 HTML 说明都包含测试标题。以上检查均已通过。

### 一次完整复跑的测量值

| 对象 | 长度，字节 | 检查结果 |
|---|---:|---|
| FlupProbe-1.0.0-full.nupkg | 3,291,011 | 与 feed 的长度、SHA-256 一致 |
| FlupProbe-1.0.1-full.nupkg | 3,291,013 | 与 feed 一致，13 个文件 |
| FlupProbe-1.0.1-delta.nupkg | 3,778 | 与 feed 一致 |
| FlupProbe-win-Setup.exe | 11,723,653 | 头起点 5,303,968，Full 起点 8,432,640 |
| rebuilt.nupkg | 3,291,013 | vpk 还原，13 项相同，本次整个 ZIP 也相同 |
| native.nupkg | 3,290,999 | Update.exe 还原，13 项相同，整个 ZIP 不同 |

本次原始 Full 的 SHA-256 为 `e35333b8e0a8daa6d27d1ce5e7359f9cdf709479e91d9ff75d358faf7c16e4f3`，原生还原结果为 `dea8741145aba756183bee02efa5bb8f46be3bd2de510cdb4f10b9f910fd8962`。另一次在不同临时目录构建得到 3,291,014 字节的 Full，原生还原包同样短 14 字节。**不要写死长度或哈希作为跨环境断言。**

#### 14 字节差异在哪里

| 项 | 原包压缩长度 | 原生还原包压缩长度 | 差 |
|---|---:|---:|---:|
| Squirrel.exe | 2,596,718 | 2,596,704 | 14 |

本次只有 Squirrel.exe 的压缩长度发生变化，解压后内容完全相同。14 是这次样本的测量值，不能外推。实际工程要把“同一归档”和“同一文件树”作为两种断言，先认证目标清单，再验证重建树。

#### 其余观察

- 未签名 Setup 满足 `8,432,640 + 3,291,013 = 11,723,653`，区间与独立 Full 逐字节相同。签名后不应依赖这个等式。
- `测试 data.bin.zsdiff` 为 52 字节，sq.version.zsdiff 为 26 字节。Probe.dll 等不变项用空 .diff 和空 .shasum；added.txt 原样出现；gone.txt 在目标列表中消失。原生日志明确记录删除旧文件。小样本只改了一个随机字节和少量元数据，比例不可外推到真实应用。
- 新版输出目录有两个 Full、一个 Delta、当前 Setup 和 Portable、assets.win.json、releases.win.json、RELEASES。assets 列出本轮四种产物，releases JSON 列出两个 Full 和一个 Delta，旧 RELEASES 在本次列出两个 Full。
- 原生 patch 的输出仅是本地可用 Full。应用安装后的快捷方式、注册表、提权、依赖下载、强制退出和卸载分支均来自[源码分析](02-windows.md)，本实验没有运行这些操作。

**预览版上游测试复核**

在固定提交的 Velopack 工作树中，用 Windows x64 的 Rust 1.96.0 运行以下筛选用例。4 个目录替换/备份用例、2 个 Setup 参数用例、3 个 Rust 文件名用例、1 个 Delta 进度用例均通过。这些是单元测试，没有对已安装的产品执行更新。

```powershell
cargo test --locked -p velopack_bins --features windows --lib apply_windows_impl::tests
cargo test --locked -p velopack_bins --features windows --bin setup exe_args
cargo test --locked -p velopack --lib get_safe_filename
cargo test --locked -p velopack --lib scale_progress
```

在锁定的 [xdialog 4.1.2](https://github.com/velopack/xdialog/tree/e7772b0101097112b38e54de378bcdd580d3bca2) crate 副本中，以下两条也通过。第一条在自绘创建时注入失败，用 TaskDialog 替身验证首次请求和后续消息、进度路由，并检查显式 Fluent 不会自动切换。第二条在离屏 HWND 上验证 Direct2D 绘制、尺寸变化和目标重建。未在真实无显卡设备或 Windows 7 上做外观验证。

```powershell
cargo test --locked --features "win32-direct,_test-hooks" --test fallback
cargo test --locked --features "win32-direct,_test-hooks" --lib draws_resizes_and_recreates
```

## 2. 单独验证 flup 版本选择规则

```powershell
python .\lab\recovery_test.py
```

[恢复实验](../lab/recovery_test.py) 只用标准库，每个用例新建临时目录并在结束后清理。子进程在指定位置通过 `os._exit(77)` 直接退出；父进程重读记录两次，检查选择结果和重复读取的一致性。文件用一个小 payload 表示，Ready 为模拟检查点。

| 故障点 | 用例数 | 预期 |
|---|---:|---|
| 建 stage、写入、封存后 | 3 | 旧版 |
| trial 打开、半写、刷盘后 | 3 | 旧版 |
| 模拟启动、收到 Ready 后 | 2 | 旧版 |
| stable 打开、半写后 | 2 | 旧版，由 trial 中的 previous 恢复 |
| stable 刷盘、Shell 更新阶段 | 2 | 新版 |
| 提交后树损坏、状态摘要损坏、两次改名空窗 | 3 | 验证回退、进入修复和 current 缺失三种条件 |

实跑 **15/15 通过**。其中 12 个子进程退出用例测试了写状态的边界，另 3 项是普通文件系统断言。最后一项只模拟目录第一次改名，并未操作 Velopack 真实安装。

这个模型没有实现生产 Launcher、签名策略、锁竞争、真实健康 IPC、回退记录重写、数据库迁移、Shell 补偿和卸载。进程退出也不等同于突然断电。完整验收见 [05 的测试矩阵](05-runtime.md)。
