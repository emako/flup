# flup Windows 开发版

支持 Windows 10/11 当前用户、本地 NTFS。打包时将 flup.exe、flup-setup.exe 和 flup-host.exe 放在同一目录。用户只需下载生成的单文件 Setup。运行端使用 Windows GUI 子系统，交互确认和进度由 xdialog 4.1.2 提供，默认按系统语言选择简中、繁中、日文或英文。

Setup 由小型引导程序和一份 Full 组成。引导程序核对包和宿主的摘要，将 Full 中的 engine/Worker.exe 提取到独立临时目录，交给它执行安装。安装后仍将 Launcher 和版本化 Worker 分开保存，更新 Worker 时保留旧版本。inspect --verify 也能读取旧版独立嵌入 Launcher 的 Setup。

体积检查采用十进制字节。pack 和 inspect --verify 输出的 flupBytes 等于 setupBytes 减去 ZIP 中所有 app/ 文件的压缩数据长度 compressedAppBytes。引导程序、压缩宿主、清单、签名和 ZIP 结构均计入开销。Windows 冒烟测试会独立复算，超过 3,000,000 字节即失败。

## 本地构建与体验

从仓库根目录运行。需要 Rust stable 1.95+、MSVC、Windows SDK、PowerShell 7.2+。示例需要 .NET 10 SDK。若 PATH 中还有其他 link.exe，请使用 VS 的 x64 Developer PowerShell。

~~~powershell
cargo build --release --locked
dotnet pack sdk/Flup -c Release -o target/sdk
./tools/demo.ps1 -SkipBuild
~~~

保持同一台机器上的 target/demo/updates 目录可用，双击 target/demo/v1/probe-Setup.exe。确认安装 1.0.1，Probe 会提示更新到 1.0.2。确认后 Probe 退出，Worker 启动新版，成功提交后显示新版号。可以从系统“已安装的应用”中卸载。重新构建同一实例须保留原有测试密钥，脚本拒绝覆盖已有输出。示例密钥保存在 target/demo/keys，禁止对外发布。

## 打包与发布

复制 [probe.toml](../samples/probe.toml)。文件路径相对于配置文件解析。entry 使用相对于发布目录的正斜杠路径。要求原生目标架构的 PE32+ 入口，.NET 使用 apphost，并接入 [SDK](../sdk/Flup/README.md)。操作系统依赖由应用随包交付或自行检测。

~~~powershell
./tools/new-dev-keys.ps1 ./target/demo/keys
$cli = ".\target\release\flup.exe"
& $cli pack --config samples/probe.toml --input .\publish --output .\out --version 1.0.1 --dev
& $cli inspect --setup .\out\probe-Setup.exe --verify --config samples/probe.toml --dev
$etag = & $cli publish --plan .\out\publish.json --root .\target\demo\updates
~~~

上例独立于体验脚本，在空输出目录执行。若已有密钥，跳过密钥生成。构建下一版前提高配置中的 sequence 和产品版本，更新 expiresUtc，使用相同身份、更新源和密钥。每个 feed 声明单个目标版本。替换已有 feed 需要前次 publish 输出的 SHA-256。

~~~powershell
& $cli pack --config samples/probe.toml --input .\publish --output .\out2 --version 1.0.2 --base .\out\package.full --dev
& $cli publish --plan .\out2\publish.json --root .\target\demo\updates --if-match $etag
~~~

- **pack** 生成 package.full、单文件 Setup、签名 feed 和 publish.json。可选的 package.delta 只包含变更的文件，客户端将未变更文件复制到新树。打包时实际回放差分并核对每项。客户端只在单跳传输低于 Full 的 70% 时使用差分，损坏时最多回落一次。
- **inspect** 指定 --verify 会提取 Launcher 和 Full 并逐项校验。--config 将嵌入的发布身份和公钥与本地配置比对。开发包没有可信的外层签名，单靠包内信息无法证明来源。
- **publish** 将不可变对象写入本地静态站点目录 objects/sha256，回读后替换 publisher/product/channel/arch/feed.json。通过同一发布锁和旧文件摘要保护并发写入。可将该目录作为 HTTPS 站点根。部署到远程时先同步不可变对象、后切换索引。此命令不会连接云账号。
- **签名** 使用两份独立 RSA PKCS#8 DER 私钥，分别签原始清单与 feed。生产模式去掉 --dev，source 设为 HTTPS，配置 signer 为签名证书 DER 的小写 SHA-256，thumbprint 为证书存储区选择指纹，signtool 为绝对路径。先完成发布目录 EXE 和 DLL 的 Authenticode 签名。打包器校验这些签名并调用 SignTool 签 Launcher、Worker 和 Setup。当前要求同一证书，未实现证书轮换、可信时间戳服务或在线吊销策略。开发密钥生成脚本不用于正式发版。
- **网络** 使用系统 TLS 验证，不跟随重定向。对象下载最多三次，同一次操作内有强 ETag 才用 Range 和 If-Range 续传，最终复核整体摘要。普通启动不查源。延期激活时会重查授权，失败则尝试启动稳定版。

## 维护与恢复

~~~powershell
$launcher = "$env:LOCALAPPDATA\Flup\apps\flup-demo\probe\main\Launcher.exe"
& $launcher --maintenance status --quiet | Out-String
& $launcher --maintenance check --quiet | Out-String
& $launcher --maintenance stage --quiet | Out-String
& $launcher --maintenance apply --defer --quiet | Out-String
& $launcher -- "参数一" "--maintenance"
~~~

传入 -- 之后的值只交给应用。GUI 宿主自动化时应重定向输出并等待进程结束。--quiet 不创建安装 UI。Setup 的 --no-launch 和静默首装会标记首次启动待确认，静默覆盖升级在下次启动时试用。--log 指向新文件，记录退出码和耗时。维护命令包括 check、stage、apply、status、diagnostics、repair、gc、uninstall。

- 启动记录写入 state/state.0 与 state/state.1。每次换槽写入经同步、替换、回读。应用和 Worker 按摘要成对选择。Ready 后才持久化稳定版并回复 Commit。回退会隔离失败摘要。无法验证上版或数据不兼容时要求修复。
- repair 从保留的 Full 重建损坏文件，缺少对应缓存时运行同一发布的 Setup 并加 --repair。损坏的版本树先隔离。gc 保留当前版和直接回退版。diagnostics 在安装根 logs 目录生成 JSON。
- uninstall 会先写入根外收据并启动独立清理进程。返回 removing 只表示已接管，收据消失才表示清理完成。默认保留业务 Data、未知文件及已被用户修改的快捷方式。清理器自身和根外锁文件可能留下。可通过对应 Setup 的 --maintenance uninstall 重试。
- 常用退出码为 0 成功、10 取消、11 占用、12 计划过时、20 系统不兼容、22 空间不足、23 下载失败、30/31 校验或格式错误、40 已回退、41 需要修复、42 系统集成待修复、43 正在卸载。

## 验证范围

~~~powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --release --locked -- -D warnings
cargo test --workspace --release --locked
python lab/recovery_test.py
./tools/smoke.ps1 -SkipBuild
~~~

[冒烟测试](../tools/smoke.ps1) 会以随机产品 ID 实际安装到当前用户、创建开始菜单链接与 HKCU 卸载项，最后卸载。覆盖损坏的 Setup、静默首装、重复安装、参数转发、差分升级、Ready 前退出、隔离、差分损坏、延迟切换、占用保护、缓存修复、旧 feed、离线启动和 .NET SDK 主动交接。测试工作目录位于 target。

ARM64 使用原生目标工具，交叉编译需要 Rust aarch64-pc-windows-msvc 目标、ARM64 MSVC 库以及能生成 ARM64 对象的 Clang。按目标架构分别运行打包器和宿主。跨架构迁移、MSI、机器级安装、无 SDK 的任意程序自动探活、多跳或二进制补丁、不可逆数据迁移均不在当前实现内。使用同一用户权限的维护目录，不能用作提权安装的可信来源。
