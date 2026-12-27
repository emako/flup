# 04 · flup 的 Windows 安装包架构草案

[总览](../README.md) · [上游更新实现](03-update.md) · [执行和恢复](05-runtime.md) · [实验](06-lab.md)

本篇与下一篇是建议，可作为第一版规格评审。上游源码没有定义下面的格式。工作区初始为空，尚无编程语言、ABI、客户操作系统或旧包兼容约束。为使方案可实现，先固定一组可调整的默认值。

## 1. 设计决定与代价

| 决策 | 选择理由 | 付出的代价与重审条件 |
|---|---|---|
| Windows 10/11、本地 NTFS、当前用户 | 目标路径可写，常规安装与应用同一权限 | Program Files、域管策略、共享安装需要独立的机器级方案 |
| 最先验证 x64，产物按架构完全隔离 | 首轮能在一台 Windows 上跑完整闭环 | ARM64 需原生工具、探测、签名和真机验收；不隐式混发 |
| 自有 ZIP 与清单、独立 feed | 无需处理 NuGet、旧 Squirrel、其他 OS 的历史协议 | 不能直接消费 Velopack 更新源。已有用户迁移要新增适配器 |
| 根部 Launcher + 不可变版本目录 | 避免改名和覆盖已加载的二进制，恢复入口始终在版本树外 | 应用不得假设安装物理路径稳定。Shell、协议和自启动入口统一指 Launcher |
| 首发 Full，差分作为传输优化 | 先解决身份、可信发布和故障恢复 | 多下载字节，可用真实版本序列衡量差分收益后再上线 |
| 原生维护程序、薄 SDK | 安装和修复时不能依赖业务 .NET、WebView 或 Electron 已可启动 | 需要维护稳定的小型启动 ABI 与签名发布链 |
| 显式健康确认 | 一次 CreateProcess 成功不能说明能打开主窗口、正常使用数据 | 应用要接一个很小的启动协议，完全无接入的应用只能降为人工确认 |

**建议实现栈**。原生部分默认用 Rust + windows crate，构建器可先共用 Rust 工作区，也可用 .NET CLI。SDK 第一份示例做 C#，核心不预设业务语言。已有成熟 C++ 或 .NET NativeAOT 团队可以替换原生实现，关键在干净系统可独立启动和协议一致。无需常驻服务、驱动、计划任务或全局 PATH 修改。

## 2. 进程边界与仓库拆法

```mermaid
flowchart LR
  subgraph Build[发布侧]
    App[发布目录] --> Pack[flup pack]
    Pack --> F[签名文件清单与 Full]
    F --> S[单文件 Setup.exe]
    F --> Pub[flup publish]
    Pub --> Store[静态 HTTPS 源]
  end
  subgraph User[用户侧]
    S --> E[维护引擎]
    L[稳定 Launcher] --> A[已确认的 App]
    A --> SDK[薄 SDK]
    SDK --> W[维护进程]
    W --> E
    Store --> W
    E --> V[独立版本树]
    E --> R[双槽状态与安装登记]
    L --> R
    E --> H[快捷方式和卸载项]
    H --> L
  end
```

| 模块 | 对外契约 | 禁止混入的职责 |
|---|---|---|
| format | 有界解码、身份、文件路径、哈希、Setup 定位头、版本比较 | 没有网络、进程启动、注册表写入 |
| trust | VerifyManifest、VerifyFeed、VerifyPe，返回不可伪造的已验证对象 | 不把“能解析 JSON”视为验证通过 |
| pack | 发布目录 → 签名 PE → 清单 → Full → Setup → 上传计划 | 不扫描别的产品/架构找基包，不读取客户端状态 |
| source | GetFeed、FetchObject，提供流和进度 | 禁止自行决定目标路径、要启动的命令 |
| planner | 已验证 feed + 本地快照 + 策略 → 目标、下载方案、拒绝原因 | 纯函数，可用表驱动测试，无磁盘修改 |
| storage | 创建私有临时树、逐文件校验、封存、双槽读写、保留集 GC | 禁止以目录名最高版本代替提交状态 |
| engine | 串行执行 install、stage、apply、repair、uninstall | 只接受经过校验的产品引用与对象摘要 |
| win32 | Known Folder、文件句柄、NTFS、进程、COM、注册表、签名 | 将 Win32 错误值原样提供给 engine |
| setup / worker | 分别承载嵌入安装和独立维护，链接同一个 engine | UI 只订阅事件并提交明确选择 |
| launcher | 固定 ABI，读状态、验证入口、发现中断、转入恢复或启动 | 不含下载器、Delta、复杂 UI，不联网才能正常启动 |
| sdk | 启动握手、进度订阅、退出协商、发起更新 | 不直接改版本指针，不自解压业务文件 |

**对话框后端。** 如果首版采用 Rust，建议沿用 [Velopack 的 xdialog 4.1.2 路由](02-windows.md)。Setup 和 Worker 的主线程执行 XDialogBuilder，业务线程只发送消息、确认、进度、关闭请求。默认 Auto 在 Windows 10/11 上先尝试 Direct2D + DirectWrite 自绘 Fluent，允许软件渲染。循环、窗口或首帧创建失败才切到 Win32 TaskDialog。静默模式提供空进度实现。确认框不可用时返回明确状态，绝不能把创建失败当作同意覆盖或删除。测试至少覆盖软件绘制、首帧失败后的会话回退、用户取消和静默无 UI。

最小依赖方向为 `setup/worker → engine → planner/storage/source/win32 → format`。Launcher 仅链接读状态、最小校验和进程封装。分开编译测试两套二进制，特别测旧 Launcher 能否读新 Worker 刚写出的启动记录。

## 3. 身份与目录

- productId 推荐小写 ASCII，匹配 `[a-z][a-z0-9-]{0,62}`。不从标题或 exe 名推导，拒绝 Windows 保留设备名。publisherId 同约束并绑定受信根策略。默认安装身份为当前 SID、publisherId、productId、instanceId 四元组，instanceId 默认 `main`。升级、修复和卸载共享这一身份。
- channel、arch 是选择资产的维度。默认同实例切渠道需显式确认。并装测试版用独立 instanceId，另分目录、锁、AUMID、卸载键和数据。架构变化首发要求显式迁移。版本使用 SemVer 2.0，展示含预发布，排序不靠字符串。相同优先级不同内容禁止静默覆盖，重新发行提高版本。
- 本机状态 generation、远程发布序号 sequence、用户可见 version、对象 SHA-256 各司其职。回滚增加 generation，不能降低已信任的远程序号。内容寻址一律用完整小写 64 位十六进制摘要，例图为可读性省略。

```text
LocalAppData\Flup\
  locks\<installKey>.lock                    独占句柄，根外，不随卸载移走
  cleanup\<transactionId>\                   临时清理器、卸载收据
  apps\<publisherId>\<productId>\<instanceId>\
    Launcher.exe                             稳定入口，带产品图标
    installation.json                        初始身份、根版本、实例信息
    state\state.0   state\state.1             两份有代际的选择记录
    state\trust\...                           已接受发布序号、信任策略版本
    state\transactions\<tx>.json              进度和修复提示，不能单独授权启动
    state\shell.json                          曾创建的链接、值和用户删除偏好
    state\quarantine\...                      失败 release 与重试策略
    engines\<engineDigest>\Worker.exe         版本化工具
    versions\<manifestDigest>\
      manifest.json   manifest.p7s
      app\Probe.exe   app\...                只读约定，运行时禁止写入
    stage\<tx>\...                            与 versions 同卷，未完成不可启动
    cache\<objectDigest>.partial              只作缓存
    cache\<objectDigest>.full
    logs\...
LocalAppData\<publisherId>\<productId>\<instanceId>\Data\   业务数据，独立生命周期
```

installKey 可取长度前缀编码四元组的 SHA-256。所有目录从 Known Folder 和本地合法标识派生，状态中只存摘要与标识，永不采纳远程绝对路径。目录项相同且摘要一致才可复用。修复相同摘要的损坏树时，先停止旧进程，隔离损坏目录，封存新副本；如果无法隔离就保留现场并报告占用。不要对运行中的树做原位覆盖。

## 4. 产物和线上协议 v1

### 4.1 Full

采用普通 ZIP，Store 或 Deflate，严格 UTF-8 路径。首版可限制 ZIP32，CI 对超过限制的输入明确失败，绝不截断。Full 的受管条目只有 `manifest.json`、`manifest.p7s`、`app/**`、`engine/Worker.exe`。Launcher 由 Setup 提供，应用热更新不能覆盖 Launcher。Worker 从 Full 验证后单独存入 engines。以下为字段示例，尖括号字符串为占位符，不能直接签发。

```json
{
  "schema": 1,
  "kind": "flup-manifest",
  "publisherId": "acme",
  "productId": "probe",
  "version": "1.0.1",
  "arch": "x64",
  "channel": "stable",
  "minWindowsBuild": 19045,
  "minLauncherAbi": 1,
  "engineAbi": 1,
  "entry": "app/Probe.exe",
  "health": "ipc-v1",
  "dataRead": [3, 4],
  "dataWrite": 3,
  "shell": {"title": "Probe", "startMenu": true, "desktop": false},
  "files": [
    {"path": "app/Probe.exe", "size": 151552, "sha256": "<64hex>"},
    {"path": "engine/Worker.exe", "size": 5208576, "sha256": "<64hex>"}
  ]
}
```

- files 列出所有运行时文件，按标准化 UTF-8 路径字节升序。签名和清单自身排除，避免自引用。entry 必须在表中且是 app 下普通 PE。Worker 映射固定，架构由实际 PE 和发布目标交叉检查。这里的 build/大小只是示例。
- manifestDigest 是原始 manifest.json 字节的 SHA-256。Full 包另算 objectDigest。解压时逐项对照签过的表，缺一项、多一项、大小不符、路径冲突都失败。运行时树验证包括 app 文件、外置的 Worker 和版本目录里的原清单及签名。
- 序列化使用 UTF-8、无 BOM、禁止重复键、整数限制范围、拒绝非法枚举和未知必需特性。**签原始字节**。读取后不得重新序列化再验签。为了可重复生成，构建器固定字段顺序、时间戳来源、ZIP 条目顺序和压缩参数。签名时间戳可导致最终字节不同，保留真正发布过的原件。

### 4.2 单文件 Setup

建议在编译好的 PE 中预留专用 `.flup` 数据节，在资源改写完成后定位该节、追加 Full、回填记录，再签整个外壳。勿扫描文件尾猜 ZIP 边界。与 Velopack 头布局不兼容。

| 记录内偏移 | 宽度 | little-endian 字段定义 |
|---|---:|---|
| 0 | 8 | ASCII `FLUPPKG1` |
| 8 | 2 | headerVersion = 1 |
| 10 | 2 | headerSize = 96 |
| 12 | 4 | flags = 0，未知位拒绝 |
| 16 | 8 | payloadOffset，绝对文件偏移，u64 |
| 24 | 8 | payloadLength，u64 |
| 32 | 32 | Full 的 SHA-256 原始字节 |
| 64 | 32 | manifest.json 的 SHA-256 原始字节 |

读取顺序为 PE 签名和节表范围 → 唯一合法 .flup 节 → 头版本、大小、保留位 → payload 在 PE 原始数据之后且不与证书表相交 → `offset ≤ fileSize && length > 0 && length ≤ fileSize - offset` → 有界流散列 → 清单签名及产品匹配 → 逐项解压。PE 与内容的签名分别验证，头中摘要独自不能建立来源可信性。签名前确认输入模板无旧签名，签后重新读取记录，比较独立 Full，验证 PE 发布者。把签名追加的证书、对齐填充排除在 ZIP 流之外。

### 4.3 Feed 与发布

一个入口对应一个 publisher/product/channel/arch。建议 HTTPS 路径 `/acme/probe/stable/x64/feed.json`。为了避免两个 CDN 对象分别命中新旧缓存，把签名和内容放进同一个响应，外层结构 `{"payload":"<base64>","cms":"<base64>"}`。payload 解码后的签名内容示例如下。

```json
{
  "schema": 1,
  "kind": "flup-feed",
  "publisherId": "acme",
  "productId": "probe",
  "channel": "stable",
  "arch": "x64",
  "sequence": 52,
  "expiresUtc": "2027-01-10T00:00:00Z",
  "releases": [{
    "version": "1.0.1",
    "manifest": "<target-manifest-digest>",
    "full": {"sha256": "<full-digest>", "size": 2864085},
    "deltas": [{
      "from": "<source-manifest-digest>",
      "to": "<target-manifest-digest>",
      "sha256": "<delta-digest>",
      "size": 3742
    }],
    "rolloutBasisPoints": 10000
  }]
}
```

| 步骤 | 约束和失败行为 |
|---|---|
| 构建 | 固定产品、架构和通道，验证应用入口与 Worker，所有 PE 最后一次修改后签名；之后生成清单并签，生成 Full 一次供 Setup 和 CDN 共用 |
| 预检 | 使用干净目录回读，验签、重算摘要、生成每条差分并回放，核对目标文件集合；可选在 VM 实际安装 |
| 上传 | 内容对象按 `/objects/sha256/<digest>` 命名，路径由客户端拼接。禁止可变别名覆盖相同摘要。先上传对象，回读校验 |
| 发布 | 基于上个 feed 的 ETag 有条件替换已签名新 feed，冲突则拉取重算并重签。feed 短缓存，摘要对象长缓存。不要让新 feed 引用尚未可用的对象 |
| 分批 | 按本地随机安装 ID 与目标摘要做稳定分桶，取 0 到 9999，与 basis points 比较。默认不发送安装 ID。撤回用更高 sequence 的签名 feed，已安装坏版优先发更高版本修复 |
| 保留 | GC 从仍有效的 feed、灰度版本、最近回退点和离线窗口计算引用集合，宽限期后才删对象。客户端可始终选择目标 Full |

### 4.4 信任模型

默认防网络、镜像站或缓存替换内容，错误发包、旧响应、损坏文件和意外路径越界。当前用户可修改自己的 Launcher、锁和状态，不能承诺抵御完全控制同一用户的进程。绝不复用这些可写位置为高权限安装来源。

1. 首装依赖可信分发的已签名 Setup，客户端内置应用的发布策略、允许的签名公钥标识和源基址。Windows PE 用 [WinVerifyTrust](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-winverifytrust)，只接受返回值 0，另外匹配预期发布者策略。自检不能拯救已被整体替换的启动器。
2. 清单与 feed 使用独立用途的 CMS 分离签名，通过 [CryptVerifyDetachedMessageSignature](https://learn.microsoft.com/en-us/windows/win32/api/wincrypt/nf-wincrypt-cryptverifydetachedmessagesignature) 等成熟库验证原文，再核准签名证书、公钥、用途、算法和产品范围。禁止信任随包任意携带的签名者。明确在线吊销、时间戳、离线允许范围；无法确认新包时不激活，保留已确认本地版本。
3. 更新前校验签名、类型、schema、身份、架构、过期时间和持久化 sequence。相同序号只允许完全相同的 payload 摘要。最高序号按 feed 身份独立持久化，先成功写入再允许新计划执行。状态损坏要求恢复信任记录，不能默认为 0。重新下载、手动切换和本地回滚均重新检查授权。过期阻止接受新计划，不能阻止既有应用离线启动。
4. 首版发布前预置当前和备用公钥，离线保存根密钥。轮换先发兼容双信任版本，统计覆盖后再切签名。没有安全更新根策略的客户端经新签名 Setup 修复。高要求场景直接采用 [TUF 规范](https://theupdateframework.github.io/specification/latest/) 的完整元数据、阈值与轮换模型。本草案的单 feed 不提供 TUF 全部保障。
5. 下载器仅允许预置 HTTPS 源和受控重定向，缓存命中重新校验。首次启动前确认目标树无其他可加载代码。业务钩子与普通进程同权限，包里不接受任意安装脚本或任意提权命令。

## 5. 输入限制与 Windows 路径处理

在 pack 和客户端复用同一验证器。参考 [Windows 文件命名](https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file) 和 [重解析点](https://learn.microsoft.com/en-us/windows/win32/fileio/reparse-points)。

- 只接受以 `/` 分隔的相对 UTF-8 路径。拒绝盘符、根路径、UNC、设备命名空间、反斜杠、冒号、空段、点段、尾空格/点、控制字符、保留名含扩展名。首版要求 NFC。检查大小写不敏感冲突、文件和目录前缀冲突、重复 ZIP 项、根保留名，目标用仅新建方式打开。
- 基于私有新目录提取。拒绝 ZIP 链接、设备文件、重解析点，逐层打开实际目录并复核最终句柄落在所选根/卷内，防止校验和写入之间被改指。不要仅做字符串前缀判断。禁止任意 ZIP 条目直接指向安装根的 Launcher 或 state。
- 建议先限制 feed 响应 4 MiB、清单 8 MiB、文件数 50,000、单文件 2 GiB、总展开 8 GiB。此为产品建议上限，还须符合 ZIP32 编码上限。流式解压逐字节计数，超出声明大小或总量即中止，校验 CRC 和摘要。所有长度相加、分配和偏移运算检查溢出。
- 空间预算按卷计算。若 cache、stage 同卷，新增预算为剩余下载量 + 新树展开量 + 补丁临时峰值 + 工具副本 + 安全余量，已占据旧树不重复计入新增量。旧树未确认前不可用作可回收空间。判断空间之后仍处理写入失败。
- 长路径兼容要跨 Setup、解压器、Worker、Launcher、Shell 和业务主程序验证。首版建议在打包阶段按最长预期安装根预报超长路径，不靠简单截断修复。

## 6. 差分的可选演进

首版下载 Full → 核对传输长度与摘要 → 验清单 → 物化新树。第二阶段再引入 manifestDigest 到 manifestDigest 的有向边。

1. 每条边只允许同产品、同架构、同渠道和严格递增版本。基准为已确认的原始文件集合，先核对来源文件摘要。文件操作显式用 `copy / replace / patch`，每个目标路径恰好出现一次。缺失目标直接不写入新树。补丁附算法版本、源文件摘要、输出上限，禁止原地修改或硬链接旧树。
2. 每条边携带下一个已签名清单和必要数据。先验证 Delta 下载对象，再按下一份清单构造中间树，逐项比对后才进入下一条。操作只产生受管文件，输出路径永远取自已签名目标。不要假设补丁工具退出码能替代文件验证。
3. 规划器以已验证的当前摘要为源，找总传输最小路径，最多 3 跳，建议仅在合计下载小于 Full 的 70% 且磁盘足够时启用。阈值待真实数据校准。例：Full 100 MiB，A→B 12、B→C 17、A→C 35 MiB，空间足够选 29；B 不可验证选 35；失去 A 则下载 100。
4. 缺边、基准损坏、算法不可用或合成失败时，隔离本次中间树，最多退回同一可信目标 Full 一次。用户取消直接停止。feed 或目标清单信任失败直接拒绝。日志区分节省的网络字节、CPU 时间、内存和磁盘峰值，确定是否值得继续维护 Delta。
