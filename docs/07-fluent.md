# 07 · xdialog 4.1.2 的 Fluent 自绘，从文字测量到 Direct2D 出图

[总览](../README.md) · [Windows 安装链](02-windows.md)

一个无按钮的安装进度框，正文很短时宽 348，左上角加上自定义应用图标后宽 412。换成内置信息图标，宽度可能仍是 348。原因在图标占用哪一列，以及进度条给哪一列设了最小宽度。下面沿着这次布局追到最终像素。所有尺寸默认是客户区内的**逻辑像素**，原点在左上，向右、向下为正。源码固定到 xdialog 4.1.2 的发布提交 `e7772b0`。[fluent/mod.rs L109–L145](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L109-L145) [gui/runtime.rs L385–L389](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L385-L389)

## 1. 一次布局产生哪些结果

`Dialog::run_pass` 先按当前缩放准备图标、打开文本缓存，再把数据和当前帧状态组成 `DialogView`。Fluent 画在内容区的标题取 `heading`，对应 `main_instruction`。`title` 是窗口标题。正文取 `body`，进度框更新文字后这里会换成新内容。排查“改了标题却没变大字”时，先核对这两个字段。[gui/theme.rs L65–L85](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L65-L85) [gui/dialog.rs L237–L260](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L237-L260) [fluent/mod.rs L109–L125](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L109-L125)

同一份几何会流向三个地方。主题返回期望客户区大小 `desired_size` 和各部分的 `parts`。`Ui` 记录按顺序回放的 `Shape` 列表，同时记录可交互矩形和带 API 索引的按钮矩形。每轮清空并复用旧的绘制及命中缓冲。布局尺寸还没乘屏幕缩放，命中、测量和屏幕取整可以分开核查。[gui/ui.rs L85–L127](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L85-L127) [gui/dialog.rs L253–L260](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L253-L260) [draw/list.rs L104–L126](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L104-L126)

记录了新列表仍有可能跳过呈现。只有自行调度的帧、物理尺寸与缩放及清屏色均匹配上一次成功呈现、图元列表也相同时，核心才跳过这次绘制。文字按布局 ID、位置、颜色比较，图像按图片 ID 和目标矩形比较。若应用将相同图片每帧重新解码，生成的新 ID 会同时破坏列表比较和设备位图复用。任一物理边为零时，表面直接返回成功。[gui/dialog.rs L298–L323](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L298-L323) [draw/list.rs L76–L102](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L76-L102) [draw/image.rs L7–L29](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/image.rs#L7-L29) [draw/mod.rs L142–L155](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/mod.rs#L142-L155)

## 2. 从一串字符得到宽、高和行数

### 字体与基线

| 用途 | 逻辑字号 | 字重 | 目标光学字号 | 单行节距 | 行数上限 |
|---|---:|---:|---:|---:|---|
| 内容标题 | 20 | 600 | 15 pt | 26.6015625 | 2 |
| 正文 | 14 | 400 | 10.5 pt | 18.62109375 | 无，超高用滚动 |
| 按钮 | 14 | 400 | 10.5 pt | 18.62109375 | 1 |

Fluent 依次请求 `Segoe UI Variable Text`、`Segoe UI Variable`、`Segoe UI`、`Ubuntu`。Windows 在系统字体集合和 typographic 集合里分别查找，候选末尾再补 `Segoe UI`。具备 `IDWriteFactory6`、typographic 集合和对应族名时同时传 `wght`、`opsz` 两轴，光学字号取逻辑字号的 0.75 倍。否则走常规 `CreateTextFormat`。因此要比较两台机器的断行点，先记录实际字体族和所走的格式创建分支。[fluent/tokens.rs L165–L180](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L165-L180) [draw/mod.rs L45–L52](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/mod.rs#L45-L52) [draw/d2d/text.rs L264–L282](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L264-L282) [draw/d2d/text.rs L162–L194](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L162-L194)

每行用固定节距 `L = 字号 × 2724 / 2048`。令匹配字体的上升、下降度量换成逻辑像素后分别为 `a` 和 `d`，基线距行顶 `a + (L - a - d) / 2`。度量获取失败时使用 `2210/2048` 和 `514/2048` 两个 em 比例。DirectWrite 设置统一行距后，整段用 UTF-16 创建布局，高度上限为 `f32::MAX`，取 `GetMetrics` 的 `width`、`height`、`lineCount` 和首行基线。尾随空格不增加测得宽度。[draw/d2d/text.rs L137–L160](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L137-L160) [draw/d2d/text.rs L195–L239](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L195-L239) [draw/d2d/text.rs L334–L341](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L334-L341)

### 断行、双向文字与省略号

1. 空串直接得到零尺寸、零行。非空串先将 CRLF 合成 LF，再按 LF、CR、U+2029 分段。空段保留，每段至少计一行。`a\n\nb` 因而有三段。有限宽度走 `EMERGENCY_BREAK`，无宽度限制走 `NO_WRAP`。长路径即使没有普通分词空格，也允许紧急折行。[gui/text.rs L226–L232](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L226-L232) [gui/text.rs L250–L274](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L250-L274) [draw/d2d/text.rs L197–L208](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L197-L208)
2. 每段按首个强方向字符判断左右方向。RTL 段先测，再以 `ceil(测得宽度) + 1` 重新排版，在块内靠右。首段为 RTL 时，`text_in` 又把整块靠到列右边。标题和正文可以各自靠右，按钮排列仍执行 API 倒序。这里多留的 1 个逻辑像素也会计入块宽。[gui/text.rs L95–L98](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L95-L98) [gui/text.rs L258–L287](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L258-L287) [gui/ui.rs L203–L215](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L203-L215) [fluent/mod.rs L226–L231](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L226-L231)
3. 段顶坐标沿用未取整的累计高度。所有段叠好后才分别对块宽和总高取上整。三行正文高 `ceil(3 × 18.62109375) = 56`，逐行取整会误算成 57。标题两行高 54。[gui/text.rs L268–L287](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L268-L287)
4. 超出行数限制才启动二分查找。枚举 Rust `char` 的 UTF-8 结束位置，候选串为“前缀去尾空白 + 单个 U+2026”，每次重新排版验证行数，初始保底为 `…`。这能保证 UTF-8 边界，组合附标和由连接符组成的 emoji 仍有被截开的可能。省略号本身比列还宽时，也没有再缩小字号的步骤。[gui/text.rs L226–L248](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L226-L248)

### 为什么进度刷新时不用重新塑形全部文字

`TextCache` 分开缓存整块和段。块键含文字、字号、字重及居中标志、折行宽度、行数上限。段键将末项换成方向。哈希相同还要比对原文和全部参数。命中上一轮记录时把它移入当前轮，轮末交换两张表并清空旧表。字体配置引用或字体代数变化会清掉两级缓存。颜色在绘制时另传，按钮变色可以复用同一个布局。再下一层，DirectWrite 的格式缓存只区分是否折行，具体列宽交给每个布局。[gui/text.rs L110–L185](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L110-L185) [gui/text.rs L193–L224](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L193-L224) [draw/d2d/text.rs L162–L176](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L162-L176) [gui/ui.rs L203–L206](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L203-L206)

## 3. 横向布局，先按最大宽度折行，再让窗口收窄

宽度上限 548，左右各 24，内容最多 500。自定义图标和内置图标占据不同位置。只有 `Custom` 对应的图片成功解码，主题才为它留位。读取失败时等同无图标，上游也有缺文件和无效字节的尺寸对照测试。[fluent/mod.rs L38–L64](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L38-L64) [gui/theme.rs L89–L98](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L89-L98) [gui/dialog.rs L1227–L1246](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L1227-L1246)

| 条件 | 标题与进度起点 x | 正文起点 x | 标题测量上限 | 正文测量上限 | 图标位置 |
|---|---:|---:|---:|---:|---|
| 无图标 | 24 | 24 | 500 | 500 | 无 |
| 信息、警告、错误 | 24 | 68 | 500 | 456 | 正文行起点，32 × 32，后距 12 |
| 自定义图片 | 88 | 88 | 436 | 436 | 固定在 (24, 24)，48 × 48，后距 16 |

表中 x 是列起点，具体文字还会受 RTL 对齐影响。记测完的标题和正文块为 `T`、`B`，缺项宽高都按零算。先用表中上限排好两块，再使用下面的伪代码。[fluent/mod.rs L115–L145](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L115-L145) [fluent/mod.rs L168–L211](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L168-L211)

```text
lead     = 64 if custom else 0
bodyW    = B.width
if severity:
    bodyW = 32 if B.empty else 44 + B.width
need     = lead + max(T.width, bodyW, 300 if progress else 0)
slots    = max(2, n)
gaps     = 8 * (slots - 1)
if n > 0:
    need = max(need, slots * (widestLabel + 24) + gaps)
W        = clamp(ceil(need + 48), 320, 548)
contentX = 24 + lead
contentW = W - 48 - lead
buttonW  = (W - 48 - gaps) / slots
labelMax = buttonW - 24
```

`widestLabel` 来自无限宽、最多一行的按钮标签。窗口达到上限后，只有超出 `labelMax` 的标签会再按限制宽度排成一行并省略。内容标题和正文沿用第一次分段测量的结果。注意两个容易误减的量。按钮横跨整个内宽，不扣自定义图标的 64。内置图标旁无正文时，宽度只记 32，不加空的 12。[fluent/mod.rs L121–L145](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L121-L145) [gui/ui.rs L217–L224](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L217-L224)

各格左边界为 `24 + j × (buttonW + 8)`，从最左的 `j = 0` 开始。只使用最右边的 `n` 格，每个可见格的 API 索引依次为 `n−1 … 0`。即使只有一个按钮，宽度计算仍保留两个格。若三枚按钮的最宽标签为 170，需求为 `3 × 194 + 16 = 598`，客户区封顶 548。每格仅有 `484/3 ≈ 161.33`，真正可用的标签宽约 137.33。复刻时应保留格子的分数精度，等到回放再取整。[gui/ui.rs L390–L403](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L390-L403) [fluent/mod.rs L214–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L214-L234)

## 4. 纵向预算与三次手算

### 给正文留下多少高度

有按钮就固定保留 81，依次是分隔线 1、上距 24、按钮 32、下距 24。无按钮时整块消失，最低窗高 184 也一起取消。运行时优先取主屏，否则取首个可用屏，屏幕物理高度除以缩放再乘 0.9，没有有效结果时回退到 800。Fluent 最多使用其中 756 作为高度预算。[fluent/mod.rs L147–L166](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L147-L166) [fluent/widgets.rs L14–L28](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L14-L28) [gui/runtime.rs L49–L50](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L49-L50) [gui/runtime.rs L362–L375](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L362-L375)

```text
hasRow   = severity or not B.empty
rowH     = max(B.height, 32 if severity else 0)
titleH   = T.height + (12 if heading and (hasRow or progress) else 0)
rowTop   = 24 + titleH
progressH = 0
if progress:
    progressH = 4 + (12 if hasRow or heading else 0)
barH     = 81 if n > 0 else 0
budget   = min(756, view.max_height) - rowTop - progressH - 24 - barH
viewH    = min(rowH, max(40, budget)) if hasRow else 0
innerH   = max(titleH + viewH + progressH, 48 if custom else 0)
contentH = max(innerH + 48, 103 if n > 0 else 0)
H        = contentH + barH
```

40 限制的是留给正文的预算，短正文照样可以只有 19 高。极低的屏幕上，如果固定部分加最小预算已超过限高，结果可能超过预算。最小窗高带来的空白留在内容底部，标题和正文不会随之整体下移。**只有标题与进度，没有正文行**时，标题后距和进度前距分别生效，两者相隔 24。连标题也没有时，单独的进度条从 y=24 开始。[fluent/mod.rs L147–L178](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L147-L178) [fluent/mod.rs L205–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L205-L234)

### A · 安装确认，左侧一个内置警告图标

以下尺寸都是给定文字测量结果后的算例，便于独立测试布局。假设单行标题 160 × 27，单行正文 168 × 19，两个按钮最宽标签 56，无进度，屏幕足够高。正文行宽 212，按钮需求 168，故 `W = clamp(212 + 48, 320, 548) = 320`。标题占高 39，正文行高 32，内容高 119。客户区为 **320 × 200**。[fluent/mod.rs L127–L166](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L127-L166) [fluent/mod.rs L173–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L173-L234)

| 元素 | x 区间 | y 区间 | 复核点 |
|---|---|---|---|
| 标题块 | 24–184 | 24–51 | 到图标框还有 12 |
| 警告图标框 | 24–56 | 63–95 | 图标圆心在 (39, 80) |
| 正文块 | 68–236 | 69.5–88.5 | 上下各补 6.5，正文列右端在 296 |
| 分隔线 | 0–320 | 119–120 | 回放时两条边分别取整 |
| API 1 / API 0 | 24–156 / 164–296 | 144–176 | 下方再留 24 |

### B · 安装进度，带应用图标与取消按钮

假设自定义图片有效，标题、正文各一行，宽度均小于 300，取消标签宽 28。内容需求 `64 + 300 = 364` 胜过按钮需求 `2 × 52 + 8 = 112`。客户区宽 412，内容列 x=88–388。标题 y=24–51，正文 y=63–82，进度 y=94–98。内容高 122，唯一按钮在 x=210–388、y=147–179，总高 **203**。去掉按钮后高度直接变成 **122**。若进度稳定在 37%，填充宽 111，右端 x=199。[fluent/mod.rs L127–L166](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L127-L166) [fluent/mod.rs L207–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L207-L234) [fluent/widgets.rs L93–L105](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L93-L105)

### C · 错误详情，长正文单独滚动

假设标题两行高 54，内置错误图标，正文 40 行高 745，带按钮、无进度，`view.max_height = 360`。正文从 y=90 开始，可见 `360 − 90 − 24 − 81 = 165`，最大偏移 580。滚过 290 后，图标随正文移出视口，标题、分隔线、按钮保持原位。换成自定义图标时，图片位于滚动区域外，也会保持原位。[fluent/mod.rs L155–L205](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L155-L205)

视口右边延伸至 `W−4`，正文列仍止于 `W−24`。只有溢出时才压入裁剪矩形，按 `rowTop−scroll` 绘制，弹出裁剪后再叠加滑块。滑块右缘在 `W−6`，两端不留间隔，宽从 2 到 6 用 100 ms 线性过渡，半径取宽度一半且最多 3。可操作区域按全高、宽 6 计算。滑块高度 `clamp(viewH² / rowH, 12, viewH)`，本例约 36.54，滚到一半时顶边 y≈154.23。宽度动画和滑块位置都保留亚像素。[fluent/widgets.rs L193–L200](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L193-L200) [gui/ui.rs L286–L343](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L286-L343)

## 5. 颜色如何从系统设置变成像素

### 系统调色板与合成次序

按系统外观读取时，Windows 的 `AppsUseLightTheme` 等于 0 表示深色。`Explorer\Accent\AccentPalette` 至少需要 28 字节，每四字节取前三个 RGB，依次为 L3、L2、L1、A、D1、D2、D3。没有强调色时默认是 `99EBFF 4CC2FF 0091F8 0078D4 0067C0 003E92 001A68`。仅给一个基色的分支分别向白色插值 60%、40%、20%，保留基色，再向黑色插值 15%、40%、65%。[gui/appearance.rs L82–L109](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/appearance.rs#L82-L109) [fluent/tokens.rs L18–L28](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L18-L28) [fluent/tokens.rs L78–L95](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L78-L95)

下表六位为不透明 RGB，八位按源码的 **AARRGGBB** 读。表中合成结果按 `Color` 的 8 位运算推算。内部保存预乘 alpha 的 sRGB 编码通道。每通道先将前景乘 alpha 并舍入，再加背景乘剩余透明度的舍入结果。颜色插值也直接对编码值逐通道运算。比对截图时，带 alpha 的文字值还要经过实际背景与字形覆盖率合成。[draw/color.rs L4–L17](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L4-L17) [draw/color.rs L39–L45](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L39-L45) [draw/color.rs L91–L105](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L91-L105) [draw/color.rs L125–L134](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L125-L134)

| 元素 | 浅色 | 深色 | 取值或叠加关系 |
|---|---|---|---|
| 清屏及按钮栏 | `F3F3F3` | `202020` | base |
| 上方内容 | `FFFFFF` | `2B2B2B` | base 上叠 `FFFFFFFF` / `0DFFFFFF` |
| 分隔线 | `E5E5E5` | `1D1D1D` | base 上叠 `0F000000` / `19000000` |
| 正文、标题、普通按钮文字、焦点外圈 | `E4000000` | `FFFFFFFF` | 保留透明度 |
| 焦点内圈 | `B3FFFFFF` | `B3000000` | 保留透明度 |
| 进度轨道、滑块 | `72000000` | `8BFFFFFF` | 画在内容区 |
| 进度填充、强调按钮常态 | `0067C0` | `4CC2FF` | D1 / L2 |
| 信息圆、警告圆、错误圆 | `0078D4`、`9D5D00`、`C42B1C` | `4CC2FF`、`FCE100`、`FF99A4` | 仅信息圆跟随 A / L2 |
| 图标符号 | `FFFFFFFF` | `E4000000` | 预先和各自的圆合成 |

配色定义见 [fluent/tokens.rs L98–L157](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L98-L157)。外观变化后重新构建颜色并清空动画，下一次绘制直接采用新调色板。[gui/dialog.rs L547–L557](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L547-L557)

### 六种按钮外观

同一格内依次列出浅色、深色。强调色采用上面的默认蓝色。普通按钮的边线预合成在按钮栏上。强调按钮的边线预合成在该状态的目标填充上。浅色普通按钮和两种强调按钮的加深边在底部，深色普通按钮的提亮边在顶部。[fluent/tokens.rs L116–L150](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L116-L150) [fluent/widgets.rs L59–L83](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L59-L83)

| 按钮状态 | 填充 | 三边 | 另一边 | 文字 ARGB |
|---|---|---|---|---|
| 普通常态 | `FBFBFB / 2D2D2D` | `E5E5E5 / 303030` | `CCCCCC / 353535` | `E4000000 / FFFFFFFF` |
| 普通悬停 | `F0F0F0 / 363636` | `E5E5E5 / 303030` | `CCCCCC / 353535` | `E4000000 / FFFFFFFF` |
| 普通按下 | `F5F5F5 / 272727` | `E5E5E5 / 303030` | 与三边同色 | `9E000000 / C5FFFFFF` |
| 强调常态 | `0067C0 / 4CC2FF` | `1473C5 / 5AC7FF` | `003E73 / 42A7DC` | `FFFFFFFF / FF000000` |
| 强调悬停 | `247CC8 / 45AADE` | `3586CC / 54B1E1` | `164A78 / 3C93C0` | `FFFFFFFF / FF000000` |
| 强调按下 | `3D8ACD / 419AC7` | 无 | 无 | `B3FFFFFF / 80000000` |

普通悬停由常态填充向纯黑或纯白移动 4.5%。强调悬停、按下分别从按钮栏向强调色插值 85%、75%。这两个系数直接影响复刻结果。源码注释提到 WinUI 的 90%、80%，实际执行的是 xdialog 调整后的数值。[fluent/tokens.rs L26–L28](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L26-L28) [fluent/tokens.rs L138–L147](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L138-L147)

## 6. 画一帧时，哪些东西压在哪些东西上

先用按钮栏底色清屏，再画覆盖整个上半区的内容底色，依次叠加自定义图标、标题、正文滚动区中的内置图标和正文、滚动滑块、进度。最后画分隔线并从左到右绘制各按钮。按钮栏底色来自清屏，省去一次单独填充。[fluent/mod.rs L101–L107](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L101-L107) [fluent/mod.rs L165–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L165-L234) [draw/list.rs L114–L126](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L114-L126)

### 按钮逐层绘制

强调资格按下式计算。焦点移到另一按钮时，默认按钮失去强调，获得焦点的按钮仍为普通色。进度框里的取消按钮始终是普通色。这个条件比模块开头的“accent follows focus”更具体。[fluent/mod.rs L218–L231](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L218-L231)

```text
accent = progress is absent
         and index == n - 1
         and (focus is absent or focus == n - 1)
pressed = (pointer_down and contains_pointer) or key_pressed
look = pressed ? pressed_style : (hovered ? hover_style : rest_style)
```

按住后拖出按钮，按压外观随之消失。另一个控件被按住时抑制悬停。每个按钮维护 `fluent.bg` 和 `fluent.acc_bg` 两条填充颜色动画，显示中的样式用 150 ms 线性过渡，隐藏样式的目标变化立即跟上。描边和文字即时切换。首次出现直接取目标，动画被打断时从当前显示值重新插值。[gui/ui.rs L158–L164](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L158-L164) [fluent/widgets.rs L14–L20](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L14-L20) [fluent/widgets.rs L51–L69](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L51-L69) [gui/anim.rs L189–L209](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/anim.rs#L189-L209)

有边框时先用特殊边颜色填满圆角 4 的外框。再从对应的顶边或底边缩进 1，用普通边色填圆角 4 的第二层。最后四边内缩 1，用当前填充色画圆角 3 的内层。强调按下时只画圆角 4 的单层。焦点可见需当前按钮有焦点、当前帧允许显示且窗口处于活动状态。内圈中心线扩出 0.5、圆角 4.5、线宽 1，外圈扩出 2、圆角 6、线宽 2。最后将标签块整体居中，19 高的单行标签在 32 高按钮中起点为顶边加 6.5。[fluent/widgets.rs L63–L83](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L63-L83) [gui/theme.rs L312–L327](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L312-L327) [gui/ui.rs L400–L409](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L400-L409)

### 内置图标的精确几何

在 32 方框内，以相对坐标 (15, 17) 为圆心画半径 15 的实圆。下面的坐标均相对该圆心。先把符号颜色和圆色合成，深色模式下两条斜线交叉处就不会被重复压暗。[fluent/widgets.rs L146–L187](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L146-L187)

| 图标 | 点或线段 |
|---|---|
| 信息 | 点心 (0, −5.5)，半径 1.6。竖条 x 从 −1 到 1，y 从 −0.94 到 5.94 |
| 警告 | 竖条 x 从 −1 到 1，y 从 −5.94 到 0.94。点心 (0, 5.5)，半径 1.6 |
| 错误 | 边长 9.9 的居中正方形两条对角线，端点各轴取 ±4.95，线宽 2，平头 |

### 两种进度共用一行

确定型先画高 1、圆角 0.5 的居中轨道，目标值限制在 0 到 1，变化用 250 ms 的 `cubic-bezier(0,0,0,1)`。左起填充宽为当前动画值乘列宽，大于零才画，高 4、圆角 2。首次显示已有进度时直接到位。切到不确定型会把确定型动画目标置零，通常再切回来就从零增长。[fluent/widgets.rs L20–L26](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L20-L26) [fluent/widgets.rs L89–L121](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L89-L121) [gui/anim.rs L189–L209](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/anim.rs#L189-L209)

不确定型只画两段运动的圆头条。令 `t = (now − since) mod 2`，单位为秒，`E` 为 `cubic-bezier(0.4,0,0.6,1)`。下式的水平位置与长度都乘以列宽。先求可见区间，再画圆角，因此出入边缘时仍保留圆头。曲线求值先以时间解横坐标，再取对应纵坐标，最多 8 次牛顿迭代，必要时转入最多 64 次二分。[fluent/widgets.rs L106–L140](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L106-L140) [gui/anim.rs L23–L88](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/anim.rs#L23-L88)

| 段 | 参与时段 | 左端相对位置 | 长度比例 |
|---|---|---|---:|
| 1 | 0 ≤ t < 1.5 | `−0.4 + 1.6 × E(t / 1.5)` | 0.4 |
| 2 | 0.75 ≤ t < 2 | `−0.9 + 1.896 × E((t − 0.75) / 1.25)` | 0.6 |

例如 300 宽的进度条在 t=0 时第一段区间为 [−120, 0]，没有可见宽度。t=0.75 时第一段区间为 [120, 240]，第二段还在左侧。不能只看函数返回了几段来判断屏幕上有几段。[fluent/widgets.rs L111–L119](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L111-L119) [fluent/widgets.rs L206–L216](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L206-L216)

## 7. 从逻辑坐标到屏幕像素

### 取整发生在显示列表回放时

设 `p = ppp` 为每个逻辑像素对应的物理像素数，`s(v) = round(v × p) / p`。客户区物理宽高分别为 `max(1, round(desired × p))`。布局中的不同图元各有取整策略。[gui/dialog.rs L609–L615](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L609-L615) [draw/list.rs L114–L162](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L114-L162)

| 图元 | 回放处理 |
|---|---|
| 普通填充矩形、渐变矩形、裁剪框 | 四边分别套 `s`，圆角半径沿用逻辑值 |
| 焦点矩形描边 | 物理线宽 `w = max(1, round(width × p))`。中心线各边变为 `(round(v × p − w/2) + w/2) / p`，传回逻辑线宽 `w/p` |
| 每段文字 | 只对布局左上角的 x、y 套 `s`，不逐字舍入 |
| 自定义图像 | 原点和尺寸分别套 `s`，右下角用两者相加得到。源图也按 `round(48 × p)` 准备 |
| 运动进度条、滑块、图标竖条、圆、直线、多边形 | 保持浮点坐标，保留运动细节 |

算例 A 在 150% 缩放下得到 480 × 300 物理客户区。分隔线的两个物理边界是 `round(119 × 1.5) = 179` 与 `round(120 × 1.5) = 180`，所以只有 1 个物理像素高。相同逻辑线宽的焦点描边却会取到 2 个物理像素。图像也有独立的反例，原点 25、宽 48、缩放 1.1 时，对两边各取整会得到 52，单独舍入宽度为 53，后者与生成的位图一致。[draw/list.rs L238–L252](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L238-L252) [draw/list.rs L270–L280](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L270-L280) [gui/dialog.rs L221–L235](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L221-L235)

### Direct2D 资源按生命周期拆分

| 生命周期 | 持有对象与重用方式 |
|---|---|
| 每线程 | `Text::shared` 用线程局部 `OnceCell<Rc<Text>>` 保存单线程 D2D 工厂、共享型 DirectWrite 工厂、系统字体集合、渲染参数和格式缓存。源码用 `mem::forget` 有意保留一个引用，规避线程退出时在加载器锁下释放驱动过硬件目标的工厂所造成的死锁。[draw/d2d/text.rs L85–L127](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L85-L127) [draw/d2d/text.rs L247–L261](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L247-L261) |
| 每个窗口目标 | `ID2D1HwndRenderTarget` 转为 `ID2D1DeviceContext`，采用 BGRA8 UNORM、忽略目标 alpha、默认渲染类型。硬件可用时优先硬件，也可由 D2D 软件绘制。正式构建请求立即呈现。每个目标持有一支可改色实心刷、圆头描边样式、位图表和通道交换缓冲。[draw/d2d/mod.rs L37–L47](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/mod.rs#L37-L47) [draw/d2d/window.rs L1–L43](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L1-L43) [draw/d2d/canvas.rs L14–L42](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L14-L42) |
| 每张仍可见的位图 | 首次使用按图片 ID 上传，将预乘 RGBA 重排为 BGRA，步幅 `4 × 宽`，位图 DPI 为 96。后续帧命中则标记已使用，并以线性插值绘制。帧末释放本帧未用的设备位图，清掉保留项的使用标记。上传失败只记警告。[draw/d2d/canvas.rs L76–L116](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L76-L116) [draw/d2d/canvas.rs L215–L220](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L215-L220) |

具体绘制从 `BeginDraw` 开始，设 DPI 为 `96 × p`、单位变换、逐图元抗锯齿、灰度文字抗锯齿。固定文字参数为 gamma 1.8、增强对比度 0.5、ClearType 级别 0、平面像素几何和 `NATURAL_SYMMETRIC`。画刷接收转换回非预乘的浮点色。矩形、圆和直线调用对应图元 API，轴对齐裁剪采用硬边界，`DrawTextLayout` 复用测量时的布局并开启彩色字体。若 DirectWrite 排版失败，记录警告，返回零尺寸、一行、空布局，绘制阶段跳过该段。[draw/d2d/canvas.rs L45–L80](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L45-L80) [draw/d2d/canvas.rs L123–L160](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L123-L160) [draw/d2d/canvas.rs L202–L213](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L202-L213) [draw/d2d/text.rs L115–L117](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L115-L117) [draw/d2d/text.rs L284–L294](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L284-L294)

### 应当怎样验证设备恢复

尺寸变化时先对现有窗口目标 `Resize`。目标创建、调整或 `EndDraw` 返回错误时，`present_retrying` 丢弃目标连同设备资源，重新创建并尝试一次。第二次仍失败会返回错误并保留空目标，若有下一次呈现则重新创建。前述单张图片上传失败、单段文字布局失败没有走到这一级。[draw/d2d/window.rs L46–L81](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L46-L81) [draw/d2d/canvas.rs L62–L80](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L62-L80)

上游测试提供两种核对方法。几何、色块和透明度可以用测试构建的 WIC 内存目标，强制软件绘制，再按实际行步幅把 PBGRA 读回为不透明 RGBA。检查真实 HWND 时，上游测试创建屏幕外窗口，跑 1 倍和 1.5 倍、改尺寸、主动清空目标再画，通过 CPU 可读副本检查边界像素。主动清空能验证重建路径，真实显卡丢失和驱动故障仍需另测。以上为源码分析与公式演算，本章没有实测硬件故障。[draw/d2d/mod.rs L12–L21](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/mod.rs#L12-L21) [draw/d2d/wic.rs L62–L92](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/wic.rs#L62-L92) [draw/d2d/window.rs L124–L184](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L124-L184)

## 8. 移植到安装器时的最小回归集

建议先用固定测量结果跑 A、B、C，逐项比对逻辑矩形。再接入真实字体，保存字体族、行数、各段起点和缩放。这样能区分断行差异、布局差异和最终取整差异。下面是针对上述分支的补充用例。

| 改动 | 应检查的结果 |
|---|---|
| 无按钮、无图标、无文字，只显示进度 | 348 × 52。只加一行短标题后进度起点 y=75，总高 103 |
| 将应用图标源换成无效数据 | 不留下 64 宽的空列，内容起点回到 x=24 |
| 正文混合中文路径、空行、RTL 段和 emoji | 对照段数、段顶和右对齐位置，重点检查标题末尾的省略号 |
| 三按钮在 125%、150%、175% 缩放间移动 | 先核对逻辑等宽，再检查相邻边界的物理取整，允许列宽有一个物理像素的差异 |
| 进度先确定、后不确定、再确定 | 检查两条运动段的可见区间、确定型轨道消失与恢复、回切时的填充起点 |
