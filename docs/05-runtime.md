# 05 · flup 执行协议、恢复算法和工程验收

[总览](../README.md) · [格式及信任](04-design.md) · [实验与复现](06-lab.md)

本篇为建议设计。默认 R 指实例安装根，A 为已确认旧树，B 为新树。唯一有权切换应用的是持有本实例独占锁的维护进程。Launcher 发现不一致时，调用已验证的恢复工具；它本身不跑补丁、安装脚本或网络检查。

## 1. 命令行和 SDK 怎么分工

以下命令是接口草案，仓库尚未提供名为 flup 的工具。

```text
flup pack --config .\probe.toml --input .\publish --output .\dist --version 1.0.1
flup inspect --setup .\dist\Probe-Setup.exe --verify
flup publish --plan .\dist\publish.json --if-match <etag>
Probe-Setup.exe [--quiet] [--no-launch] [--repair] [--log <path>]
Launcher.exe -- <application arguments...>
Launcher.exe --maintenance check|stage|apply|repair|uninstall|status [--quiet]
Worker.exe --protocol 1 --instance main --operation apply --transaction <guid>
```

- 客户端 Worker 由 Launcher 从已确认的引擎路径调用。参数只引用本地事务，不接受任意可执行文件路径、命令片段或外部指定删除目录。自动化可用 status 读取机器可读结果，UI 用同一事件流。未知选项失败，`--` 之后绝不作为维护指令解析。
- `Check() → Offer?` 返回 release、版本、预计字节、选包理由、是否需重启；`Stage(offerId) → Ticket` 是可取消下载和预验证；`Apply(ticket, restart, args) → Handoff` 只表示维护进程已接管。最终结果由下一次 `Status(tx)` 或订阅事件给出。SDK 不假定启动子进程即成功更新。
- Ticket 至少绑定 installKey、expectedGeneration、feed 序号和摘要、目标 manifestDigest、过期时间、随机 tx。Ticket 是索引，Worker 重新加载本地可信元数据核对目标；状态已变返回 StalePlan。不要把任意 CLI 提供的摘要等同于已授权 release。
- 使用稳定的本地 IPC。建议每实例命名管道限制当前 SID，拒绝远程连接。消息为小端 u32 长度 + UTF-8 JSON，单帧 64 KiB 上限，带 protocol、tx、requestId、type。每个请求只有一个终态，进度事件可丢，终态可查。日志屏蔽原始参数、一次性票据和下载凭据。
- 退出交接用已打开的进程句柄，或先校验 PID、创建时间、进程映像路径和用户再打开句柄。Worker 回 `Accepted` 后应用才存盘退出。应用可以发 `Busy`，超时默认延期。等待期间不能持有业务所需的数据库锁。单向等待，业务进程不能等待 Worker 结束才退出。

### 启动时序

```mermaid
sequenceDiagram
  participant A as App A
  participant W as Worker
  participant D as NTFS 状态
  participant B as App B
  A->>W: Apply(ticket, restart)
  W->>D: 锁、重读 generation、验证 B
  W-->>A: Accepted，保存退出句柄
  A->>A: 保存数据并退出
  W->>W: 确认旧进程和后台组件已退出
  W->>D: 写 trial(B, previous=A) 并刷盘
  W->>B: 启动到预备阶段，传专用管道
  B-->>W: Ready(tx, manifest, dataSchema)
  alt 就绪且数据兼容
    W->>D: 写 stable(B, previous=A) 并刷盘
    W-->>B: Commit，允许正常写入和展示界面
    W->>W: 修正 Shell，按保留集清理
  else 启动失败或超时
    W->>W: 确认 B 退出，隔离失败版本
    W->>D: 更高 generation 写 stable(A)
    W->>A: 按用户策略重启旧版
  end
```

## 2. 双槽记录和不变量

每次改动前用 [CreateFileW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew) 对根外锁文件 `OPEN_ALWAYS`、共享模式 0。共享冲突时等待有限时间或返回 Busy。所有安装、激活、恢复、自更新、卸载和 GC 共用这把锁。Launcher 也需短持锁，完成选版和创建子进程后释放。试启动时 Worker 直接启动 B，禁止再走会等待同一把锁的 Launcher。普通启动遇到长事务可通过 IPC 排队或向用户显示更新中。

锁只保证同一时刻一个写者。持有锁的进程意外退出之后，仍要通过持久化记录判断上次操作结果。

```json
{
  "schema": 1,
  "installKey": "<installation-key>",
  "generation": 42,
  "phase": "trial",
  "tx": "<uuid>",
  "active": {"tree": "<B>", "engine": "<W2>"},
  "previous": {"tree": "<A>", "engine": "<W1>"},
  "launchAbi": 1,
  "dataSchema": 3
}
```

- 生产记录采用带固定 magic、长度和 SHA-256 的信封，摘要覆盖原始记录字节。generation 用 u64，严格递增，溢出拒绝。槽号为 generation mod 2。试验脚本采用缩减字段的 JSON 信封，验证同一选择原则。
- 每次写**另一槽**，保留当前最高有效槽不动。新槽写完调用 [FlushFileBuffers](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers)，关闭后回读并比较预期内容。失败不假定写入必然没生效，重读两槽再决策。若刷盘失败，即使内容看似有效，也暂停对外确认，直到持久化重试成功或转入修复。
- 记录摘要用于检测截断或损坏。业务可执行文件的真实性由独立的签名清单和受信策略决定。记录只引用本实例中经验证的发布内容。禁止把任意 R 外绝对路径或手填版本号解析成可执行文件。
- `stable` 表示可正常启动；`trial` 表示维护者独占期间的候选，只有它能启动候选；`removing` 代表卸载已接受，不启动任何应用。首装 trial 的 previous 为空，失败返回未完成安装，不能从磁盘猜一个版本启动。
- 保留最新已确认树、它的直接回退树以及仍在使用的版本。开始下一次试用必须先确认新旧两代可互读数据。应用、引擎、数据格式和 Shell 必须按同一代追踪。不可独立挑选编号最大的 Worker 和 App 拼接。
- Windows 不会把两个文件写入、目录改名、注册表和业务数据库合并为一个事务。写前先完成树文件和清单的落盘，再提交选择记录。重启后若记录引用缺失或无效的树，只允许验证过且数据兼容的回退点。此设计降低中断风险，断电顺序仍需在目标存储上测试。

### 崩溃恢复算法

```text
recover()   // 已取得独占锁，旧 writer 不再持锁
  如有已确认的根外卸载收据 → 继续卸载，禁止启动
  解码两槽，验证长度、摘要、实例、代际、槽号、阶段和协议
  遇未来协议或语义冲突 → 需要兼容的修复器，保留证据
  无可用记录 → 区分空白首装与损坏安装，后者进入 repair
  s = generation 最高的结构有效记录
  if s.phase == removing → 继续卸载
  if s.phase == stable and verify(s.active) and canReadData(s.active)
      补偿 Shell 与未完成事件，返回 s.active
  确认残留候选进程不再写业务数据，无法确认则 Busy
  if verify(s.previous) and canReadData(s.previous)
      隔离 s.active，写入更高一代 stable(previous)
      修正 Shell 并返回 previous
  保持停机，返回 RepairRequired
```

验证包括清单签名、安装身份、引擎与入口文件以及所需文件集合。首版可直接全量校验以简化正确性；若大应用冷启动成本过高，再测量并设计缓存失效策略。不能只看 `.complete` 标记。旧记录损坏时不要自动选任意历史树。若记录完全损坏，repair 应要求可信 Setup 或已认证的新包；保留业务数据。

### 为什么提交写坏时还有路可退

| 时点 | 槽 1 | 槽 0 | 下一进程选谁 |
|---|---|---|---|
| 初态 | g1 stable A | 空 | A |
| B 已封存，试用记录写一半 | g1 stable A | 坏 | A |
| B 正在试用，或刚发 Ready | g1 stable A | g2 trial B，previous A | A |
| 正在写 g3，旧 g1 已截断 | 坏 | g2 trial B，previous A | A，由 g2 自带引用找到 |
| 提交已持久化，尚未通知 B | g3 stable B，previous A | g2 trial B | B，重新启动可完成 |
| B 文件损坏 | g3 stable B，previous A | g2 trial B | 验 A 和数据后回 A，写 g4 |
| 两槽都坏 | 坏 | 坏 | 停止自动启动，修复 |

未提交的 B 只能进行只读或可丢弃的预备工作。若 Worker 在 Ready 后失联，B 必须停止等待并退出，不可自行进入写模式。Worker 恢复时先等残留子进程退出，不能同时打开 A 和 B 写同一数据库。最新稳定槽写完而确认消息丢失时，下次 Launcher 依据稳定记录启动 B，无须回放有副作用的命令。参见[子进程实验](06-lab.md)。

## 3. 各条操作路径

### 首装和覆盖安装

1. Setup 自检与只读预检，核对目标架构、OS、空间、依赖和安装身份。首版建议应用自包含或预先检测运行时，缺依赖时返回明确错误。后续用签名依赖目录列出发行商、哈希、检测器和固定参数，第三方安装独立于产品事务。
2. 取安装锁，重新读取现状。非空根若无相同身份和所有权凭据，拒绝覆盖。相同身份的同版走 repair，高版走常规升级，低版须单独策略。根外已有卸载中收据先完成清理。保持身份不随品牌名改变。
3. 首装写初始安装信息和已验证 Launcher。Full 物化进私有 stage，校验并封存树、引擎。建立可恢复安装状态，尚无已确认版本时修复只能由可信 Setup 接管。
4. 交互首装试启动，确认后写稳定记录，再登记 Shell。若用户选择不启动或企业静默，默认只做文件校验和已声明的无界面自检，写 `stable` 并标注 `health=unprobed`，首次正常启动记录健康状态。首次启动失败时引导修复，不能承诺存在旧版。对于**已有旧版**的静默升级，优先延迟切换到下次启动。
5. 任何 Shell 步骤失败，保留应用和待修复记录。status 区分已装可用与系统集成待修正。程序禁止在安装根存业务数据。

### 下载和暂存

```text
check → verify feed → filter identity/arch/os/rollout → plan
stage → reserve tx → fetch .partial → verify object → seal cache
      → extract private stage → validate target tree → persist ticket
apply → lock → revalidate generation & authorization → quiesce → trial → stable
```

- 网速慢时不长持安装锁。保留短期下载租约，临时文件按 tx 隔离。完成后重新取锁，检查实例尚存在、未进入卸载、旧 generation 和目标授权仍有效，再发布到 cache 或 stage。卸载可撤销所有租约。没有租约就丢弃完成回调。
- 断点续传仅在强 ETag 和总长度一致时使用 Range 与 If-Range；响应 200 则从头写，206 校验区间起点和总长度。无论续传与否重算整份摘要。网络失败做有限次退避，签名失败立即停止。取消操作清理本 tx，不能删除其他事务的基包。
- apply 必须重新验证已经落盘的候选；在切换前重新检查磁盘、数据兼容和撤回策略。协议 v1 不允许“指定包不存在就找一个最高版本”。
- `restart=false` 时，写下次启动要消费的已授权 Ticket，保留 A。Launcher 下次取锁后转交 Worker 拉起试用。票据过期或撤回时，启动 A 并重新检查。不会为了满足“不重启”偷偷启动用户可见的 B。

### 进程协调与健康门槛

- 优先 IPC 请求所有已注册窗口、托盘与后台组件准备退出。每个组件可回复有未保存工作。等待使用 [WaitForSingleObject](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject) 和真实句柄，区分信号、超时、错误。默认建议 60 秒上限，可配置。超时延期，避免按映像名全局结束进程。
- 多实例或多个登录会话共享同一用户根时，锁和注册范围要覆盖所有相关进程。独占锁不代表业务进程已退出。不可同时让旧工作进程和试用进程修改同一数据。外部程序仍占用旧文件时，允许旧树延后回收。
- 用 [CreateProcessW](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw) 明确传绝对 lpApplicationName、独立工作目录、正确转义的可变命令行。只继承显式允许的句柄。试用进程接收受控管道句柄和 tx，校验回执进程身份，禁止靠伪造一条普通 CLI 参数提交版本。测试空字符串、中文、引号、末尾反斜杠、长路径、文件关联参数。
- 首次就绪的推荐条件为 DLL/运行时加载完毕、必要资源可读、数据架构可处理、关键 UI 或服务初始化成功。建议 30 秒，冷启动慢的应用允许声明上限。网络可选服务不可作为离线应用必需条件。超时、异常退出、版本不符或协议错误都不确认。试用失败记录目标摘要和原因，默认不再自动尝试同一摘要。
- 第一版默认只对**确认前**失败自动回退。确认后的迟发崩溃另由人工恢复或新版本修复。若后续采用连续崩溃回退，要定义启动计数窗口、正常退出、用户主动关闭和数据可逆性。

### 数据迁移

假设 A 读 3、写 3，B 读 3 与 4、仍写 3，允许自动回退。若 B 要写 4 而 A 不能读 4，必须选择延后不可逆迁移、提供带校验和恢复演练的快照或明确禁用自动回退。Ready 之前不做破坏性迁移。若预备阶段需要迁移测试，使用独立副本。数据库的版本标记与结构变更在其自身事务中提交。快照恢复可能覆盖升级后的用户新数据，不能静默执行。回滚程序只解决代码版本选择。

### Worker 自更新与 Launcher 兼容

Worker W1 用旧协议下载并验证包含 W2 的 Full。W1 在切换前完成解包、检查 W2 签名和兼容性，并启动 W2 做无副作用自检。v1 只允许 W1 能理解和提交的格式。提交记录成对引用 B/W2 与 A/W1。W1 执行完退出，下一次维护才使用 W2。引擎文件名可以相同，父目录由摘要区分。正在运行的 W1 不覆盖自己。

超出旧协议能力的升级，先发布旧格式的过渡 Worker，下一次再推新格式。超出 Launcher ABI 直接返回需要新 Setup，不能让旧 Launcher 读不懂两份槽。Launcher 更新由单独签名 Setup 在没有 Launcher 句柄占用时执行，保留旧文件、验证替换结果，再允许依赖新 ABI 的应用升级。[ReplaceFileW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew) 用于单个文件替换时也要检查返回值和残留文件；它不能解决跨目录和注册表的一致性。

### Shell 和卸载

1. 用 [IShellLinkW](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ishelllinkw) 与 IPersistFile 创建用户快捷方式，指向 R 下 Launcher。通过属性存储设置稳定 [AppUserModelID](https://learn.microsoft.com/en-us/windows/win32/shell/appids)，应用进程同步设置。由 Launcher 设实际 cwd。文件关联和自启动通过 Launcher 转发，默认未选择就不创建。
2. 只在首次安装或新增明确意图时补建链接。保存我方创建位置和目标指纹；用户删除、手改或同名第三方链接保留。登记 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\<installKey>`，正确引用 Launcher 路径，普通与静默命令分开，DisplayVersion、DisplayIcon、EstimatedSize 来自已确认安装。
3. 卸载经同一维护入口，确认实例和数据选项，取锁、撤销下载租约、协调退出。准备根外受信清理器，写持久化卸载意图与 removing 记录，禁止竞态启动。根外收据写入后以卸载为准，保留直至根清理完毕。
4. 清理器重新取锁并验证收据、身份和根的实际路径，等待 Worker/Launcher 退出，只删除安装拥有的文件和登记，绝不跟随链接进入其他树。未知文件保留并报告。占用残留有界重试，保留可用的卸载重试入口或签名 Setup 修复路径。清理成功再移除卸载登记和收据，清理器自身遗留由后续维护回收。重复卸载必须安全。
5. 默认保留 Data，明确选择删除用户数据才单独处理，核对实例和实际目录。共享的运行时、其他实例和其他用户的文件不属于该卸载事务。

## 4. 可诊断性和产品验收

建议固定对外结果码，另外附内部错误、阶段、Win32 码和可重试性。每条 JSONL 事件至少记录 UTC、tx、installKey、进程角色、阶段、generation、来源/目标版本、耗时、字节数和结果，日志有体积及保留期限。路径与用户标识按支持需求脱敏。

| 退出码草案 | 含义 | 自动化处理 |
|---:|---|---|
| 0 | 指定操作已完成 | status 另区分 staged、active、uninstalled |
| 10 / 11 | 用户取消 / 有未保存工作或占用 | 不覆盖，等待明确重试 |
| 12 | Ticket 过期或计划过时 | 重新检查 |
| 20 / 21 | 不兼容 / 依赖缺失 | 提示平台或运行时条件 |
| 22 / 23 | 磁盘不足 / 下载失败 | 可清理缓存或按策略重试 |
| 30 / 31 | 信任或完整性失败 / 非法路径或包格式 | 停止该目标，保留安全诊断 |
| 40 / 41 | 试用失败已恢复 / 无可用回退需修复 | 分别启动 A 或引导可信 Setup |
| 42 / 43 | 集成待修复 / 卸载残留 | 按对应 tx 继续补偿 |
| 3010 | 依赖要求重启系统 | 不提前提交应用版本，重启后复查 |

### 实现里程碑

| 阶段 | 最小交付 | 合并前能证明什么 |
|---|---|---|
| M0 | format、planner、信任策略、状态选择纯函数 | 共享黄金样本，错误架构、乱序、重复键、非法路径均被拒绝 |
| M1 | pack、inspect、Full、Setup、Launcher、HKCU、卸载 | 干净 VM 离线首装并运行，静默不弹窗，重复安装不删用户文件，重复卸载安全 |
| M2 | 签名 feed、静态源、下载、锁、试启动、回退、status | 从 A 到 B，无网仍可启动 A，中断恢复无版本空窗，损坏 B 不触发循环 |
| M3 | Worker 自更新、repair、诊断包、灰度、CI 发布 | W1→W2 可逆，失败的发布不暴露缺失对象，旧 Launcher 拒绝不兼容格式 |
| M4 | 根据真实收益加 Delta、ARM64 | 两个版本链路均通过全文件比对，真机架构选择正确，差分回落不影响 A |
| 独立项目 | MSI/机器级 | 安装所有权、提权与策略有独立评审，不从普通用户可写缓存直接运行管理员代码 |

### 测试矩阵

| 场景 | 注入方式 | 必须断言 |
|---|---|---|
| 目录切换 | 在每个 write、flush、rename、启动/确认前后退出 Worker | 只选完整且已授权的版本；无依据则 repair |
| 真断电 | VM 强制断电、重启、再次断电 | 检查两个槽、磁盘树、业务数据、收据和日志，验证幂等恢复 |
| 并发 | 同时双击、两个 SDK、Setup 与卸载、下载结束撞卸载 | 单写者；迟到事务不能复活已卸载实例 |
| 占用 | 打开旧 DLL、extern 文件锁、杀软扫描、业务拒退 | 不误杀无关应用，不删除唯一回退点 |
| 网络 | 离线、丢包、截断、ETag 改变、对象 404、过期 feed | 有限重试，无部分包生效，旧版本可用 |
| 身份和签名 | 不同产品、架构、签名者、过期签名策略、重放旧 feed | 在执行或写安装根前拒绝，记录明确原因 |
| 归档 | 重名、越界、重解析点、尾点/空格、压缩体积超限 | 零越界写入，失败只清本事务 |
| 数据 | 试用超时、Ready 前崩溃、提交后消息丢失、数据库不兼容 | 只有授权版本写入；禁止不兼容回退 |
| Shell | 删除桌面链接、改标题、覆盖第三方同名项、拒写 HKCU | 尊重用户修改，可重新补偿 |
| 生命周期 | 静默安装、覆盖修复、启动参数含中文与引号、多次卸载 | 无意外 UI，不丢参数，Data 默认保留 |
| 差分 | 缺中间边、损坏源、合成树多/少文件、补丁工具错误 | 同目标最多一次 Full 回落，取消不回落 |
| 发布 | 两 CI 并发、先上传部分对象、索引切换后客户端读旧缓存 | 每份可见 feed 都能取回它承诺的对象 |

以上为待实现的验收清单。当前有实验证据的内容限定在 [06](06-lab.md)，不能把清单当作已经通过的 Windows 集成测试。
