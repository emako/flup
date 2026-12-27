# 08 · 从 xdialog 消息循环到安装器 UI 框架

本文以 xdialog 4.1.2 的 Windows Fluent 路径为准。第 1–5 节解释源码，第 6 节是本仓库的实际测量，第 7–9 节为 flup 提案。图形细节见 [07](07-fluent.md)，任务对话框回退见 [02](02-windows.md)。先记住一个边界，**对话框可以重建，已经执行的安装操作不能因重绘而重做**。

## 1. 线程所有权、唤醒与结果

`XDialogBuilder::run_result` 把业务 main 放到新线程，原线程运行窗口循环。全局处理器通过 OnceLock 安装，重复注册不替换实例。业务线程退出时发送 ExitEventLoop。不要每显示一页就新开一个 builder。已有 winit 循环可以启用 `winit-host`，由宿主转发事件和合并唤醒期限。 [mod.rs L77-141](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/mod.rs#L77-L141) · [channel.rs L16-43](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/channel.rs#L16-L43) · [host.rs L1-26](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/host.rs#L1-L26)

- `InboxHandler::send` 先把请求放入 mpsc，再用 `wake_pending.swap(true)` 合并唤醒。`begin_drain` 在消费前清位，消费期间的新请求能再次唤醒。合并的是通知，队列里每个进度请求仍占一项。Runtime 退出时关窗，关闭 inbox，拒绝残余的新建请求，避免等待方挂起。 [channel.rs L51-122](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/channel.rs#L51-L122) · [runtime.rs L151-200](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L151-L200) · [runtime.rs L580-586](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L580-L586)

- 消息框 `show_message` 分配 ID 和单次结果通道，返回可轮询、等待或 await 的代理。结果已可用时直接返回；否则在 UI 线程同步等待会得到 `BlockingCallOnUiThread`。超时会尝试保存 TimeoutElapsed 并请求关窗；丢弃代理也发关闭请求。静默是独立结果，不能解释成用户同意。 [message.rs L121-211](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/message.rs#L121-L211) · [lib.rs L48-84](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/lib.rs#L48-L84)

- 进度框从非 UI 线程打开时会等待 opened，之后通过 ID 发送 SetProgressValue、SetProgressText 或 SetProgressIndeterminate。UI 线程不会等待 opened，返回代理不代表已经显示。按钮回调拿到非拥有型代理，返回 true 保持窗口，false 或 panic 关闭窗口。回调只发取消意图，不在回调里等待下载线程退出。 [progress.rs L110-179](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/progress.rs#L110-L179) · [dialog.rs L451-489](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L451-L489)

## 2. 从隐藏窗口到首帧提交

1. Runtime 按 ID 跟踪对话框，还要区分窗口系统的 WindowId。创建时准备文本系统、主屏缩放和高度预算，构造 DialogContent，统一换行符，进度初始值为 0。先做一次尺寸测量，再创建不可缩放、不可见的窗口。Windows 通过自绘客户区、系统阴影与圆角表现 Fluent。 [runtime.rs L351-449](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L351-L449) · [dialog.rs L54-85](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L54-L85)

2. 先把 WindowId 放进 retired，避免构建失败后迟到的 Destroyed 被宿主误认。设置深色标题栏，显示前建立 AccessKit 适配器和 WindowSurface。以窗口实际倍率和客户区大小 attach，必要时请求纠正尺寸。`set_visible(true)` 后立刻调用 `frame()`，因为隐藏窗口上的提交可能无效。 [runtime.rs L445-482](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L445-L482) · [dialog.rs L268-278](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L268-L278)

3. 首帧成功才取走 callback、登记窗口并通知 opened。此前的构造错误由 Auto 转交 Win32，保留同一请求。之后 redraw 的提交错误会记录警告，底层尝试重建设备资源。此时不能假定自动换后端，也不能把 UI 错误当成安装失败。`finish` 只在 result 为空时发一次终态。 [runtime.rs L299-338](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L299-L338) · [runtime.rs L592-609](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L592-L609) · [dialog.rs L482-492](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L482-L492)

## 3. 一帧到底执行多少次、何时休眠

`run_pass(sizing)` 以 DialogView 投影内容，取出可复用的 shapes 与 hits 缓冲，构造 Ui，再由同一次 theme.ui 计算期望尺寸、部件矩形、绘图命令、交互区和按钮顺序。pass 结束后保留交互状态。尺寸变化乘倍率超过 0.5 物理像素才排队改尺寸，避免分数 DPI 下反复修改窗口。 [dialog.rs L239-323](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L239-L323)

- 只有**自己调度**的帧且上次提交成功、物理尺寸、倍率、清屏颜色和显示列表都相同，才跳过提交。外部要求的重绘不能一概去重。仍然需要更新命中区和帧调度。正文相同的 set_text 直接返回；主题真的改变时重置颜色过渡，防止新旧色板串色。 [dialog.rs L307-323](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L307-L323) · [dialog.rs L521-558](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L521-L558)

- 基准周期 16,667 微秒。普通帧取基准和显示器周期较大值，平滑帧优先显示器周期。144 Hz 屏幕分别约 16.67 ms 和 6.94 ms，30 Hz 两者都约 33.33 ms。读取刷新率的结果缓存约一秒。逾期不足一帧时以原定时间为锚，严重落后时从现在开始，不补画所有丢帧。 [clock.rs L1-13](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/clock.rs#L1-L13) · [clock.rs L72-123](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/clock.rs#L72-L123) · [runtime.rs L618-630](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L618-L630)

- about_to_wait 清队列并处理无障碍动作，再遍历所有窗口。到期就 request_redraw，未到期取最近 deadline；无任务进入 Wait。遮挡或零面积时跳过，恢复可见后请求重画。动画依赖时间而非帧计数，因此可注入冻结时钟。 [runtime.rs L151-200](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L151-L200) · [runtime.rs L227-247](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L227-L247) · [event_loop.rs L114-124](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/event_loop.rs#L114-L124)

## 4. 鼠标、触摸与键盘共用一次激活

- WinitInput 按窗口保存光标位置、Shift 和一个触点。像素滚轮除以倍率，行滚轮每行 40 逻辑像素。取消触摸会在远离窗口的位置模拟释放，再清空指针。主按钮按到控件以外的背景时，Windows 分支可请求拖动整个无框窗口。 [input.rs L67-155](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/input.rs#L67-L155) · [runtime.rs L227-263](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L227-L263)

- 按下时逆序扫描上一帧的 hits，最上层命中 ID 存入 pressed；释放时必须是同一 ID 且仍在区域内。失焦清 press，按下后拖出再松开不触发操作。排队的释放事件可能早于下一帧，因此不能只依赖 hover 颜色判断点击。 [dialog.rs L332-408](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L332-L408)

- Tab 和 Shift+Tab 沿视觉顺序循环，左右键到端点停止。Enter 忽略连发，先取焦点，没焦点才取默认按钮。Space 保存按下时焦点，释放时仍相同才激活。Esc 产生 WindowClosed，不是某个按钮索引。上下滚 40，翻页滚客户区高度的 90%，Home/End 以大步长请求并由布局钳制。 [mod.rs L66-74](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L66-L74) · [keyboard.rs L74-146](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/keyboard.rs#L74-L146)

**对接陷阱**。便捷确认函数用 `[no, yes]`，将 ButtonPressed(1) 判为同意。Velopack 的 `show_ok_cancel` 路径实际传 `[ok_label, cancel_label]` 并判断索引 0。Fluent 消息框默认强调最后一个按钮。必须按每次请求的动作表映射，不能把默认、左侧和确认硬编码为同义词。 [message.rs L71-88](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/message.rs#L71-L88) · [dialogs.rs L99-110](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/l18n/src/dialogs.rs#L99-L110)

## 5. 无障碍树也是渲染结果

根节点 1 为 AlertDialog 或 Dialog，名称从 title 取得，空白则用 heading。描述拼接标题与正文。2–5 分别保留给标题、图标、正文和进度。按钮节点为 `100 + API index`，树按展示顺序插入。没有有效焦点时根接收焦点。矩形由逻辑单位乘 ppp 得到物理坐标。确定进度报告四舍五入的 0–100 数值与百分号字符串，不确定进度不伪造数字。 [a11y.rs L30-130](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/a11y.rs#L30-L130)

AccessKit 动作进入请求队列并唤醒循环。Click 和 Focus 在 UI 线程上回到 activate 和 keyboard.focus。仅在辅助技术活跃时构造树，等值更新跳过。注意内置图标的语义标签在源码里是英文，语言切换不会自动本地化 Information、Warning、Error。flup 应在语义层提供本地化状态，在正文中表达关键警告，并以读屏器复验。 [a11y.rs L142-254](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/a11y.rs#L142-L254) · [dialog.rs L439-473](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L439-L473)

## 6. 实测 48 张离屏帧

在 [07](07-fluent.md) 顶部选择显示倍率与状态。使用真实 `OffscreenDialog`，目标为 Windows WIC 位图，调用和实际窗口相同的 Dialog 逻辑。四种语言 × 两档倍率 × 六种状态。固定黑色主题，未传系统色板。创建时渲染 t=0，排入输入后采样 0.02 与 0.52 秒，保存后者。窗口阴影、非客户区、真实显示器切换和读屏结果不在此实验范围。 [offscreen.rs L52-116](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/offscreen.rs#L52-L116) · [offscreen.rs L135-182](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/offscreen.rs#L135-L182)

| 语言 | 100% 物理尺寸 | 150% 物理尺寸 | 左侧主按钮的逻辑矩形 |
|---|---|---|---|
| zh-CN | 386 × 200 | 579 × 300 | 24, 144, 165, 32 |
| zh-TW | 404 × 200 | 606 × 300 | 24, 144, 174, 32 |
| ja | 544 × 206 | 816 × 309 | 24, 150, 244, 32 |
| en | 534 × 200 | 801 × 300 | 24, 144, 239, 32 |

本次日文正文折成两行，38 高的文字超过图标行 32，窗口增高 6。简中按钮左边界在 150% 下从 24 变为 36 物理像素。探针断言 API 索引 1 在左，初始 Enter 得 1，Tab 后 Enter 得 0，主按钮按下后同处释放得 1。进度框发送 0.64，树上显示 64%。这些数字取决于文案、字体和系统版本。重建命令在仓库根执行，使用私有测试接口，仅用于验证。

```powershell
cargo run --locked --manifest-path lab/fluent/Cargo.toml
```

## 7. flup 应该直接用什么，自己做什么

**先按交互复杂度分层**。单次确认、可关闭的错误消息、只更新文字与进度的窗口，直接封装 xdialog 公共 API。需要路径输入、许可复选框、多步骤导航、组件选择或就地校验时，另建持久窗口。可选 WinUI 3 控件或自有渲染宿主。`winit-host` 支持嵌入事件循环，却不公开 FluentTheme、Ui 或 Widget 的自定义接口。不要在生产端依赖 `__test`，也不要拿位图当控件。 [lib.rs L8-44](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/lib.rs#L8-L44) · [host.rs L1-26](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/host.rs#L1-L26) · [theme.rs L199-244](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L199-L244)

把安装器拆成六个有独立契约的模块。渲染线程完全断开时，Worker 仍应知道操作能否取消、目前到哪一阶段，以及如何从磁盘恢复。

```text
Engine       execute(command, tx) -> Result + ordered events
Coordinator  reduce(state, event) -> (state, effects)
ViewModel    project(state, locale, capabilities) -> immutable page
Layout       measure(page, fonts, scale, viewport) -> geometry + hits + semantics
Presenter    present(scene, surface) -> shown | transient | unavailable
Host         poll(deadline) -> input | dpi | resize | a11y | close
```

- Engine 只拥有安装目录、锁、校验和落盘。Coordinator 是流程的唯一写入者，把 Start、Cancel、Retry 等意图变成带版本的命令。ViewModel 保存动作 ID、资源键和参数，禁止用本地化按钮文字回推操作。布局、绘制和辅助技术共享稳定的节点 ID 与矩形。

- Host 负责 Windows 生命周期与焦点。若必须支持文本输入，优先用平台编辑控件，单独验收 IME 组合、候选位置、剪贴板、选择范围、读屏、快捷键和高对比度。xdialog 已有的按键枚举只覆盖导航与激活，不能充当编辑器。自绘效果不是引入文本编辑引擎的充分理由。 [input.rs L10-24](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/input.rs#L10-L24)

## 8. 安装页、取消协议与降级

建议 UI 状态由持久事务和瞬时视图两部分组成。InstallerSnapshot 含 tx、generation、seq、phase、completed、total、canCancel、errorCode、allowedActions。ViewState 只保存滚动、悬停、临时输入和选择语言。恢复不需要写回鼠标焦点。

```text
Welcome → Options → Preflight → Staging → Switching → AwaitReady → Complete
                       ↓           ↓          ↓             ↓
                     Blocked    Canceling    Repair       Rollback
```

1. Welcome/Options 只编辑草稿，Next 在校验后冻结目标。Preflight 检查架构、空间、依赖和权限。缺条件则 Blocked，允许更改目标或重试，不清理已有应用。涉及许可与删除的表单无法完整显示时，阻止继续，提供可访问的替代页。

2. Staging 用可替换的最新进度快照，建议按阶段限频至每秒 10 次；错误、确认、终态绝不合并。总量未知就不显示数字。跨阶段清零只由新的 phase 事件触发。同一阶段内过滤旧序号和倒退字节数，避免异步进度倒灌。

3. 关闭进度框、Esc、取消按钮归一成 CancelRequested。先禁用重复操作，显示正在取消，等 Worker 确认清理结束才显示 Canceled。若同时进入 Switching，以 Worker 决策为准，返回 TooLate 并继续观察。进入切换或数据库提交区间后禁用取消，决不能通过杀进程实现取消。

4. AwaitReady 仍可回退。只有 stable 记录持久化后才显示安装成功。若仅 Shell 集成失败，显示可用但待修复，提供重试集成而不重复安装。无可验证回退点就提示修复并提供脱敏日志。UI 重连先读取当前快照，再从 seq + 1 接收事件。

5. 动作携带 `(tx, generation, pageEpoch, actionId, requestId)`。同一 requestId 只执行一次。窗口重建增加 pageEpoch，丢弃旧页面迟到的 Click。D2D 首帧失败可映射为系统确认框；复杂表单不能丢选项后默认同意。降级入口只消费原始快照，绝不重发执行命令。

## 9. 贡献者验收路径

- **纯逻辑**。把取消与切换两个事件以相反顺序分别输入 reducer，断言只产生一次终态。重复投递旧世代的进度、回调和同一按钮的键鼠事件，不得再次启动安装。多语言只改变投影，不能改变动作 ID。

- **离屏**。在 100%、125%、150%、200% 比较固定输入的截图、按钮矩形、焦点 ID、结果和语义树。覆盖换行、混合脚本、长路径、零进度与错误。先比语义和布局，再在同一字体环境比像素。当前探针只覆盖 100% 与 150%。

- **系统集成**。在 VM 验证跨屏 DPI、键盘独立操作、Narrator、系统主题切换、高对比度、RDP、无硬件加速、初次创建设备失败、运行中设备丢失和 UI 崩溃重连。记录 tx、事件序号、后端、切换原因和首帧时间。不要以浏览器截图代替这些测试。
