# 03 · 更新是如何从一个 HTTP 请求变成两次目录改名的

[总览](../README.md) · [Windows 安装](02-windows.md) · [flup 方案](04-design.md)

基线为预览版 1.3.39-g8d2844f。以下主线选 .NET SDK 配合 Windows 原生 Update.exe。Rust SDK 自己也实现了更新决策，差异见第 6 节。打包侧格式另见 [01](01-pack.md)。

## 1. 先把三个版本分开

| 符号 | 在哪里读取 | 用来决定什么 |
|---|---|---|
| I | 当前安装目录的 sq.version | 当前运行的安装版本，是否需要升级 |
| L | packages 里能解析出来的最高 Full | 差分基准、请求附带的 localVersion、是否有待重启更新 |
| T | 当前 feed 中最高版本的 Full | 本次可更新的目标 |

举例，I=1.0.0，L=1.0.2，T=1.0.3。用户还在用 1.0.0，可能已经下载过 1.0.2，此时只需要考虑从 1.0.2 到 1.0.3 的补丁。删除缓存后 I 不变，L 消失，只能拿完整包。`UpdatePendingRestart` 的判断是 L>I，下载降级或同版换渠道不能依靠这一条件自动应用。[UpdateManager.cs L36–49](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L36-L49)、[VelopackLocator.cs L139–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocator.cs#L139-L172)、[UpdateManager.cs L140–213](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L140-L213)

预览版新增 `CurrentReleaseNotesMarkdown` 和 `CurrentReleaseNotesHtml`，数据来自本机 I 对应的 sq.version，即使 L 或 T 已领先，也能离线展示当前版本说明。未提供说明时可能为空。Rust 端对应 `get_current_release_notes_markdown/html`。[C# 属性](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L49-L62) · [清单读取](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L85-L126) · [Rust 方法](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L263-L275)

## 2. 查更新与选包

```text
UpdateManager(urlOrPath, options)
  → CreateSimpleSource(urlOrPath)
  → CheckForUpdatesAsync()
  → Source.GetReleaseFeed(log, appId, channel, stagedUserId, latestLocalFull)
  → 取最高 Full
  → CreateDeltaUpdateStrategy(...) 或直接指定 Full
  → UpdateInfo(TargetFullRelease, IsDowngrade, BaseRelease?, DeltasToTarget)
```

- URL 走 SimpleWebSource，文件路径走 SimpleFileSource。渠道优先 ExplicitChannel，其次安装清单，最后 OS 短名。允许降级默认 false，最大补丁数默认 10。[UpdateManager.cs L73–125](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L73-L125)、[UpdateManager.cs L547–557](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L547-L557)
- 静态 HTTP 源请求 `releases.{channel}.json`，按可用信息附加 arch、os、rid。有 L 才追加 id 和 localVersion。虽然接口接受 stagedUserId，这个源没有把它加入查询。资产 FileName 允许 HTTP URL 或基址相对路径。注释出现旧 RELEASES 时以实际调用为准。[SimpleWebSource.cs L39–87](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Sources/SimpleWebSource.cs#L39-L87)、[CoreUtil.cs L11–25](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/CoreUtil.cs#L11-L25)
- 本地扫描 `*.nupkg`，解析单个失败写警告，按版本降序取第一个 Full。这里没有做远程资产校验。`.betaId` 是本地持久化的分批 ID。[VelopackLocator.cs L139–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocator.cs#L139-L172)、[VelopackLocator.cs L189–208](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocator.cs#L189-L208)

| 输入 | .NET 结果 |
|---|---|
| 无 Full，即便有 Delta | 无更新 |
| T>I | 进入差分策略 |
| T<I 且允许降级 | 标为降级，选择完整包 |
| 允许降级、切到非默认渠道、CompareByVersion 判同版 | 同样走完整包的降级路径 |
| 其他 | 无更新 |

[UpdateManager.cs L140–182](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L140-L182) 这段筛选按 Type 和 Version 取最高值，不能假定还会按 PackageId、架构重新分组。静态站点最好按产品和架构分目录，再按渠道分 feed。`ExplicitChannel` 是选择请求源，后续默认渠道由安装后的清单决定。

**差分候选**要求存在 L，且 T 版本有 Delta，收集 `L < Delta.Version ≤ T` 的所有条目。下载阶段才根据数量和总大小作二次决策。列表按版本排序，缺少显式 from 摘要，单看终点存在不能证明中间链完整。例如只保留 1.0.3 的 Delta 且 L=1.0.0，有可能缺失 1.0.1/1.0.2 所做的改动。不能将“调用 patch 成功”作为结果文件集合正确的证明。[UpdateManager.cs L188–213](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L188-L213)、[UpdateManager.cs L270–298](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L270-L298)、[UpdateManager.cs L379–391](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L379-L391)

## 3. DownloadUpdatesAsync 的真实副作用

1. 校验 UpdateInfo 和 Target，获取 P 下的排他文件锁。构造 `completeFile` 和 `completeFile + ".partial"`。若完成文件已经存在，直接返回，位于后面 try/finally 之外，**不会重新计算远端哈希**。[UpdateManager.cs L248–272](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L248-L272)
2. Base 可用且 Delta 个数大于 0，若 `count > limit` 或 `sum(size) > Full.Size` 则走全量。等于阈值仍允许。默认最多 10 个，负数可以禁用。[UpdateManager.cs L270–292](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L270-L292)
3. 差分文件按目标版本排序，默认最多 4 个分区并发下载，逐个验证。以每个补丁相同权重汇总到前 70% 进度，所以不等于真实字节百分比。然后调用旧 Update.exe 的 `patch --old <L> --output <partial> [--root <R>] --delta <d1> --delta <d2> ...`。等待 5 分钟，超时杀进程或非零退出则抛错。通常异常会回落 Full，单测环境有特殊判断。[UpdateManager.cs L379–452](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L379-L452)、[EnumerableExtensions.cs L135–150](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/EnumerableExtensions.cs#L135-L150)、[update.rs L229–259](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L229-L259)
4. 全量路径删除残留 partial，下载、验证长度、优先 SHA256，否则 SHA1，再移到完成名。差分路径验证的是各个 Delta，重建成功就移动结果。**不能把官方压缩包摘要直接套在本地重打包结果上**，见[同一组输入的两条还原路径](06-lab.md)。[UpdateManager.cs L276–300](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L276-L300)、[UpdateManager.cs L494–520](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L494-L520)
5. Windows 上 finally 在未取消时尝试从完成包提取新版 updater 并重写 UpdateExePath，失败记日志。之后执行 CleanPackagesExcept，尽力删除其他 nupkg 和 partial。即使下载失败也可能进入清理。因此“已下载待重启”阶段，根 updater 可能已是新版，current 仍是旧版，旧 Full 可能已不在。[UpdateManager.cs L301–327](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L301-L327)、[UpdateManager.cs L457–488](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L457-L488)

这构成一条兼容约束。旧 Update 要能读新 Delta 才能完成 patch；新 Update 又要理解旧 SDK 发来的 apply 参数并读旧 sq.version。客户端若同时修改这两套协议，需要过渡版或明确的全量路径。

**预览版的本地路径一致性。** 假如资产 FileName 是 `releases/1.0.1/Probe-full.nupkg`，.NET 现在下载和 apply 都通过 GetLocalPackagePath 取 `P\Probe-full.nupkg`。Rust 的 Full、基包、Delta 和 apply 也统一到 local_package_path。Windows 取最后一段并将非法文件名字符替换成下划线。不同远程目录的同名对象可能映射到同一个文件名，flup 仍建议以内容摘要作缓存键。[C# 路径](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocatorExtensions.cs#L15-L18) · [取文件名](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/PathUtil.cs#L65-L83) · [Rust 路径](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L700-L705) · [平台字符规则](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/misc.rs#L122-L154)

## 4. 谁决定何时切换

| 用户体验 | 代码路径 | 调用方责任 |
|---|---|---|
| 下次启动自动装 | VelopackApp.Run 默认 autoApply=true，L>I 且无 RESTART 标记时请求 apply 后退出 | 尽早调用 Run，避免 UI 闪现 |
| 立刻重启 | ApplyUpdatesAndRestart | SDK 启动更新器后直接退出，提前存盘 |
| 立即退应用 | ApplyUpdatesAndExit | silent=true 且不重启，缺依赖时注意静默策略 |
| 等正常退出 | WaitExitThenApplyUpdates | 只启动等待者，应用自己退出，不能假设无限等待 |

[VelopackApp.cs L31–38](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L31-L38)、[VelopackApp.cs L227–286](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L227-L286)、[UpdateManager.cs L337–369](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L337-L369)

以 I=1.0.0、T=1.0.1 为例，示意命令如下，路径为示意变量。实际由 SDK 构造参数列表。

```text
R\Update.exe apply --package "P\FlupProbe-1.0.1-full.nupkg"
    --waitPid 1234 --rootDir "R" --packageDir "P" -- "report 01.txt"
```

不重启时传 `--norestart`，静默标志可放在子命令前。SDK 只有在文件存在时才加入 package 参数，原生端没收到就找 P 里最高 Full。调用者即使指定了目标，文件消失后也可能走候选查找。[UpdateExe.cs L54–103](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateExe.cs#L54-L103)、[apply.rs L24–69](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply.rs#L24-L69)

启动时 SDK 读取后清除 FIRSTRUN 和 RESTART，避免传给后代。自动应用判断发生在非退出型回调之前。继续启动时清理本地旧包，保留已装与最高本地版本的 Full。**自动应用只读本地包**，网络检查由业务代码主动发起。[VelopackApp.cs L227–286](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L227-L286)

## 5. Windows apply 的执行顺序与故障窗口

```mermaid
sequenceDiagram
  participant A as 业务进程
  participant U as Update.exe
  participant P as packages
  participant C as current
  A->>U: apply + waitPid
  A-->>U: 退出或等待结束
  U->>P: 找 Full，读新 manifest
  U->>U: 可写性与提权，取锁，检查依赖
  U->>P: 解压到 temp_new
  U->>C: obsolete 钩子，停止残留进程
  U->>C: rename current → temp_old
  Note over P,C: 此时 current 不存在
  U->>P: rename temp_new → current
  alt 替换成功
    U->>C: 卸载项、updated 钩子
    U->>P: 清旧目录，重算链接，同步维护工具
  else 第二次改名失败
    U->>P: 尝试把 temp_old 改回 current
    Note over U,P: 恢复失败也保留备份，返回错误
  end
  opt restart
    U->>A: 用返回的 locator 启动
  end
```

1. `operation_wait` 的 PID 或父进程等待上限 60 秒，返回 Err 记录后继续。Windows 的 WaitTimeout 属于返回结果，调用处未将它当成中止条件。不能把 SDK 文案的等待上限理解为一定取消更新。[util_common.rs L14–26](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_common.rs#L14-L26)、[process_win.rs L466–498](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/process_win.rs#L466-L498)
2. 入口先有旧 Locator。读取新包及 manifest，失败尝试删除问题包以防启动循环。以旧路径和新清单构造新 Locator。若根不可写且当前未提权，用 `apply --norestart --package ... --rootDir ... --packageDir ...` 启动提权副本，父进程最多等 10 分钟。原进程负责按原选项重启。取得锁放在提权判断之后，避免父进程持锁等待子进程。[apply_windows_impl.rs L58–136](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L58-L136)
3. 检查新依赖。P 下产生两个随机临时目录名，新包先解压进 temp_new，失败尝试删包。obsolete 钩子后再尝试停止根下进程。原生逻辑枚举 PID，查询进程映像路径，按根目录包含关系筛选，排除自身。这个集合无法涵盖所有持文件句柄的外部进程。[apply_windows_impl.rs L130–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L130-L172)、[util_windows.rs L35–101](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_windows.rs#L35-L101)
4. 第一次 rename 把 current 备份到 temp_old，失败最多再试 10 次。第二次 rename 把 temp_new 变为 current，失败最多再试 30 次，若第二次最终失败，尝试把 temp_old 改回 current，恢复操作最多再试 10 次。三段重试间隔均为 1 秒。`retry_io_ex` 先执行一次再进入重试循环。[util_common.rs L28–52](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_common.rs#L28-L52)、[apply_windows_impl.rs L33–56](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L33-L56)
5. 非便携模式更新卸载登记。updated 钩子使用新 Locator。先移除临时目录再纠正快捷方式，降低 Shell 跟踪到已改名旧目录的影响。如果当前 Update.exe 来自其他位置，尝试复制到默认根，再提取包里存在的 Stub。此时获取当前更新器路径失败只记录警告并返回成功，不会撤销已完成的切换。[apply_windows_impl.rs L174–245](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L174-L245)
6. 外层在成功时用新 Locator 重启，失败或找不到包时若请求重启则用旧 Locator 试启动。两种重启均带 RESTART。启动成功只表明创建进程成功，没有业务健康确认。[apply.rs L35–70](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply.rs#L35-L70)、[util_windows.rs L104–118](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_windows.rs#L104-L118)

| 故障点 | 当时磁盘状态 | 1.3.39-g8d2844f 的可见处理 |
|---|---|---|
| 打开包、解析或解压失败 | current 仍旧 | 指定分支尝试删坏包，外层可重启 |
| 第一次 rename 失败 | 通常旧 current 仍在 | 重试后报错，临时目录清理 |
| 第二次 rename 失败，恢复成功 | 旧版回到 current | 返回更新错误，清理新树，按 restart 选项尝试启动旧版 |
| 第二次 rename 和恢复都失败 | 旧版仍在 temp_old，current 可能缺失 | 记录备份路径，清理新树，保留旧树待修复。旧 Locator 启动仍可能失败 |
| 两次之间进程被杀 | current 缺失，可能保留临时树 | 本调用没有机会跑末尾清理，也没有持久化步骤日志指导选哪棵树 |
| 第二次成功，新程序启动异常 | 新 current 已生效 | 旧树可能已删除，没有自动恢复旧程序的健康门槛 |
| 注册表或链接更新失败 | 新 current 也可能已生效 | 多处警告后继续，磁盘与 Shell 可暂时不同步 |

关键证据在 [apply_windows_impl.rs L22–56](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L22-L56) 和 [apply_windows_impl.rs L248–251](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L248-L251)。预览版的 `remove_temp_dirs(action.is_ok(), ...)` 仅在成功时清理旧备份。**第二次改名失败后尝试恢复**是本版相较旧基线的重要修复。上游 4 个 Windows 单测已在本机通过，覆盖成功切换、缺失新目录、锁定新目录内文件和失败保留备份。[上游回归测试](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L270-L340)。进程在两个系统调用之间被终止、断电和新版业务健康检查属于不同问题。对照 [Setup 的整根恢复](02-windows.md)，不可笼统说 Velopack 的所有更新都有自动回滚。

## 6. .NET 与 Rust 并非同一个 SDK 实现

| 差异 | .NET 路径 | Rust 路径 |
|---|---|---|
| 选目标 | LINQ 取最高 Full | 逐个解析 semver，区分 RemoteIsEmpty 和 NoUpdateAvailable |
| 最大 Delta 数 | 下载时比较数量与体积 | 可见配置和 0 转 10 的初始化，但本版相应下载路径直接尝试非空链，未见相同的两个阈值判断 |
| 下载 | 多分区下载 Delta | 依次下载、校验、重命名后追加到 patch 参数 |
| 清理 | finally 清理 | 先收集旧路径，完成后清理 |
| 主程序接入 | VelopackApp.Run | App 启动逻辑同样支持自动应用和重启标志 |

Rust 下载进度现在把单个 Delta 的内部进度映射到各自分摊的 0–70% 区间，patch 成功后上报 100%。转发线程不等待结束，较早的事件可能晚到。UI 可按操作与阶段过滤迟到的进度。[进度范围](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L509-L550) · [转发线程](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L722-L744)

交叉核对 [manager.rs L208–227](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L208-L227)、[manager.rs L305–408](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L305-L408)、[manager.rs L417–551](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L417-L551)、[app.rs L125–203](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/app.rs#L125-L203)。自研时建议决策只实现一次，SDK 只包装稳定协议，避免不同语言对同一份 feed 给出不同下载计划。
