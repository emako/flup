# 07 · How xdialog 4.1.2 draws Fluent dialogs, from text metrics to Direct2D

[Overview](README.md) · [Windows installation](02-windows.md)

With short text and no buttons, an installer progress dialog is 348 pixels wide. Adding a custom app icon makes it 412. The built-in information icon can leave it at 348. The difference comes from which column the icon occupies and which column gets a minimum width. We trace that decision through to the pixels on screen. Unless otherwise specified, measurements are in **logical pixels** relative to the top left of the client area, increasing rightward and downward. All references point to xdialog 4.1.2 release commit `e7772b0`. [fluent/mod.rs L109–L145](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L109-L145) [gui/runtime.rs L385–L389](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L385-L389)

## 1. What a layout pass produces

`Dialog::run_pass` prepares the icon at the current scale, opens the text cache and assembles a `DialogView` from content and frame state. The large heading uses `heading`, populated from `main_instruction`. The window caption uses `title`. Check these fields first if changing the title leaves the heading untouched. The body uses `body`, including the latest progress text update. [gui/theme.rs L65–L85](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L65-L85) [gui/dialog.rs L237–L260](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L237-L260) [fluent/mod.rs L109–L125](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L109-L125)

The theme returns the requested client size in `desired_size` and component bounds in `parts`. From the same geometry, `Ui` records an ordered list of `Shape` commands, hit rectangles and button rectangles with their API indices. The next pass clears and reuses the drawing and hit buffers. All these coordinates are still logical, so measurements and hit targets can be checked independently of pixel rounding. [gui/ui.rs L85–L127](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L85-L127) [gui/dialog.rs L253–L260](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L253-L260) [draw/list.rs L104–L126](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L104-L126)

A self-scheduled frame skips presentation if the physical dimensions, scale, clear color and entire display list match the last successful presentation. Text compares by layout ID, position and color. Images compare by ID and destination rectangle. Decoding the same image on every frame would generate fresh IDs and defeat both the equality test and bitmap reuse. A surface with either physical dimension zero returns success immediately. [gui/dialog.rs L298–L323](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L298-L323) [draw/list.rs L76–L102](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L76-L102) [draw/image.rs L7–L29](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/image.rs#L7-L29) [draw/mod.rs L142–L155](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/mod.rs#L142-L155)

## 2. Measuring width, height and line count

### Font selection and baselines

| Role | Logical size | Weight | Optical size | Line pitch | Line limit |
|---|---:|---:|---:|---:|---|
| Heading | 20 | 600 | 15 pt | 26.6015625 | 2 |
| Body | 14 | 400 | 10.5 pt | 18.62109375 | Unlimited, scroll on overflow |
| Button | 14 | 400 | 10.5 pt | 18.62109375 | 1 |

Fluent tries `Segoe UI Variable Text`, `Segoe UI Variable`, `Segoe UI` and `Ubuntu` in order. Windows searches the system and typographic collections separately, appending `Segoe UI` to the candidates. When `IDWriteFactory6`, the typographic collection and a matching family are available, it passes both `wght` and `opsz`, with optical size at 0.75 times the logical size. Otherwise it calls conventional `CreateTextFormat`. Record the actual family and format path when comparing line breaks across machines. [fluent/tokens.rs L165–L180](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L165-L180) [draw/mod.rs L45–L52](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/mod.rs#L45-L52) [draw/d2d/text.rs L264–L282](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L264-L282) [draw/d2d/text.rs L162–L194](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L162-L194)

Line pitch is fixed at `L = size × 2724 / 2048`. With ascent `a` and descent `d` in logical pixels, the baseline sits `a + (L - a - d) / 2` below the top. Fallback metrics are `2210/2048` and `514/2048` em. DirectWrite creates a UTF-16 layout per paragraph with uniform line spacing and maximum height `f32::MAX`. It reads `width`, `height` and `lineCount` from `GetMetrics` and the first baseline from `GetLineMetrics`. Trailing spaces add no measured width. [draw/d2d/text.rs L137–L160](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L137-L160) [draw/d2d/text.rs L195–L239](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L195-L239) [draw/d2d/text.rs L334–L341](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L334-L341)

### Wrapping, bidirectional text and ellipses

1. Empty input has zero size and zero lines. Normalize CRLF to LF, then split on LF, CR or U+2029. Each paragraph counts as at least one line, including empty ones. Thus `a\n\nb` yields three paragraphs. A finite width uses `EMERGENCY_BREAK` so even long paths without spaces can break. Unbounded text uses `NO_WRAP`. [gui/text.rs L226–L232](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L226-L232) [gui/text.rs L250–L274](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L250-L274) [draw/d2d/text.rs L197–L208](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L197-L208)
2. The first strong character determines each paragraph’s direction. Measure RTL paragraphs again at `ceil(measuredWidth) + 1` and align them to the right within the block. The extra pixel counts toward block width. If the first paragraph is RTL, `text_in` also right-aligns the entire block in its column. The heading and body align independently. Buttons retain reverse API order. [gui/text.rs L95–L98](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L95-L98) [gui/text.rs L258–L287](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L258-L287) [gui/ui.rs L203–L215](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L203-L215) [fluent/mod.rs L226–L231](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L226-L231)
3. Stack paragraphs at unrounded running heights. Round block width and total height up only at the end. Three body lines need `ceil(3 × 18.62109375) = 56` pixels. Per-line rounding would give 57. A two-line heading needs 54. [gui/text.rs L268–L287](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L268-L287)
4. When the line limit is exceeded, binary-search the UTF-8 end offsets of Rust `char` values. Trim trailing whitespace from each candidate prefix, append one U+2026, then lay it out again to check line count. The fallback is `…` alone. This preserves UTF-8 boundaries but can split combining sequences and joined emoji. A column narrower than the ellipsis does not trigger font shrinking. [gui/text.rs L226–L248](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L226-L248)

### Reusing shaped text during progress updates

`TextCache` stores blocks and paragraphs separately. Block keys include text, size, bold and center flags, wrap width and line limit. Paragraph keys replace the last field with direction. Lookups verify the text and parameters after hashing. A hit in the previous table moves to the current one. At pass end the tables swap and the old one clears. Changing the font configuration reference or font generation clears both levels. Color is supplied at paint time so a button can change color without reshaping. DirectWrite’s format cache tracks whether wrapping is enabled. Each layout supplies the actual width. [gui/text.rs L110–L185](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L110-L185) [gui/text.rs L193–L224](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L193-L224) [draw/d2d/text.rs L162–L176](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L162-L176) [gui/ui.rs L203–L206](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L203-L206)

## 3. Wrapping at maximum width before shrinking the window

A maximum width of 548 and two margins of 24 leave 500 for content. Only a successfully decoded `Custom` image reserves space. The upstream tests compare missing files and invalid bytes with an absent image. [fluent/mod.rs L38–L64](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L38-L64) [gui/theme.rs L89–L98](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L89-L98) [gui/dialog.rs L1227–L1246](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L1227-L1246)

| Icon | Heading and progress x | Body x | Heading limit | Body limit | Placement |
|---|---:|---:|---:|---:|---|
| None | 24 | 24 | 500 | 500 | None |
| Information, warning, error | 24 | 68 | 500 | 456 | At body row start, 32 × 32, gap 12 |
| Custom | 88 | 88 | 436 | 436 | Fixed at (24, 24), 48 × 48, gap 16 |

The x values mark column starts. RTL alignment can shift the text. Lay out the heading `T` and body `B` at the limits above. Missing blocks have zero width and height. The following pseudocode uses `n` buttons. [fluent/mod.rs L115–L145](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L115-L145) [fluent/mod.rs L168–L211](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L168-L211)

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

Measure `widestLabel` on one line at unbounded width. Once the window reaches its cap, remeasure only labels wider than `labelMax`, eliding them to fit one line. Keep the original heading and body layouts. Buttons use the full inner width, including the 64 occupied above by a custom icon. A severity icon with no body needs just 32, as the 12-pixel gap disappears. [fluent/mod.rs L121–L145](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L121-L145) [gui/ui.rs L217–L224](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L217-L224)

Cell `j` starts at `24 + j × (buttonW + 8)`, counting from zero at the left. Fill the rightmost `n` cells in API order `n−1 … 0`. A single button still reserves two slots. For three buttons with a widest label of 170, the row needs `3 × 194 + 16 = 598`, but client width caps at 548. Each cell gets `484/3 ≈ 161.33` and the label gets about 137.33. Preserve fractional positions until replay. [gui/ui.rs L390–L403](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L390-L403) [fluent/mod.rs L214–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L214-L234)

## 4. Height allocation and three worked examples

### How much space remains for the body

The button bar reserves 81 including a 1-pixel separator, 24 above, 32 for the buttons and 24 below. With no buttons, the bar and minimum height of 184 both disappear. The runtime takes 90% of the primary monitor’s physical height divided by scale, using the first available monitor if necessary. Invalid or missing results default to 800. Fluent caps this budget at 756. [fluent/mod.rs L147–L166](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L147-L166) [fluent/widgets.rs L14–L28](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L14-L28) [gui/runtime.rs L49–L50](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L49-L50) [gui/runtime.rs L362–L375](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L362-L375)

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

The 40-pixel floor applies to available space. A short body can still be 19 high. On a very short display, fixed elements plus the floor can exceed the budget. Any space added for the minimum dialog height stays below the content. **A heading and progress bar with no body row** receive both 12-pixel gaps, putting them 24 apart. Without a heading either, the progress bar starts at y=24. [fluent/mod.rs L147–L178](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L147-L178) [fluent/mod.rs L205–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L205-L234)

### A · Installation confirmation with a warning icon

These calculations assume measured text sizes so that geometry can be tested separately. Take a 160 × 27 heading, 168 × 19 body, two buttons with a widest label of 56, no progress and ample screen height. The body row needs 212 and the buttons need 168, so `W = clamp(212 + 48, 320, 548) = 320`. Heading with gap, body row and total content heights are 39, 32 and 119 respectively. The client area is **320 × 200**. [fluent/mod.rs L127–L166](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L127-L166) [fluent/mod.rs L173–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L173-L234)

| Element | x range | y range | Check |
|---|---|---|---|
| Heading | 24–184 | 24–51 | 12 above icon box |
| Warning icon box | 24–56 | 63–95 | Circle center (39, 80) |
| Body block | 68–236 | 69.5–88.5 | 6.5 above and below, column ends at 296 |
| Separator | 0–320 | 119–120 | Round edges independently during replay |
| API 1 / API 0 | 24–156 / 164–296 | 144–176 | 24 below |

### B · Progress with an app icon and Cancel button

Assume a valid custom image, single-line heading and body each narrower than 300, and a Cancel label 28 wide. Content needs `64 + 300 = 364`, exceeding the `2 × 52 + 8 = 112` for buttons. Client width is 412 with content at x=88–388. The heading spans y=24–51, body y=63–82 and progress y=94–98. Content height is 122. The only button sits at x=210–388 and y=147–179, giving a total height of **203**. Removing it reduces the height to **122**. At a steady 37% the fill is 111 wide and ends at x=199. [fluent/mod.rs L127–L166](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L127-L166) [fluent/mod.rs L207–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L207-L234) [fluent/widgets.rs L93–L105](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L93-L105)

### C · Error details with a scrolling body

Take a two-line heading 54 high, a built-in error icon, 40 body lines totaling 745, buttons, no progress and `view.max_height = 360`. The body begins at y=90. The viewport gets `360 − 90 − 24 − 81 = 165` and the maximum scroll offset is 580. At offset 290 the error icon has scrolled out while the heading, separator and buttons remain fixed. A custom image would also stay fixed outside the scroll area. [fluent/mod.rs L155–L205](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L155-L205)

The viewport extends to `W−4` and the text column to `W−24`. Push a clip only on overflow, paint at `rowTop−scroll`, pop the clip, then overlay the thumb. Its right edge is `W−6` with no end insets. Width changes linearly from 2 to 6 in 100 ms. Radius is half the width, capped at 3. The hit region is 6 wide over the full height. Thumb height is `clamp(viewH² / rowH, 12, viewH)`, about 36.54 here. Halfway down its top is at y≈154.23. Both position and animated width retain subpixel precision. [fluent/widgets.rs L193–L200](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L193-L200) [gui/ui.rs L286–L343](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L286-L343)

## 5. From system colors to pixels

### Palette and compositing order

Under system appearance on Windows, `AppsUseLightTheme` equal to 0 selects dark mode. Read at least 28 bytes from `Explorer\Accent\AccentPalette`, taking RGB from the first three bytes of each group of four in L3, L2, L1, A, D1, D2, D3 order. Without an accent, use `99EBFF 4CC2FF 0091F8 0078D4 0067C0 003E92 001A68`. Given only a base color, mix toward white by 60%, 40%, 20%, keep the base and mix toward black by 15%, 40%, 65%. [gui/appearance.rs L82–L109](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/appearance.rs#L82-L109) [fluent/tokens.rs L18–L28](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L18-L28) [fluent/tokens.rs L78–L95](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L78-L95)

Six digits indicate opaque RGB. Eight digits use the source’s **AARRGGBB** order. These composites follow `Color`’s 8-bit arithmetic on premultiplied, sRGB-encoded channels. Round the foreground times alpha and the background times remaining transparency separately, then add. Interpolation also operates on encoded channels. Screenshot text pixels additionally depend on the actual backdrop and glyph coverage. [draw/color.rs L4–L17](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L4-L17) [draw/color.rs L39–L45](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L39-L45) [draw/color.rs L91–L105](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L91-L105) [draw/color.rs L125–L134](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L125-L134)

| Element | Light | Dark | Source or composition |
|---|---|---|---|
| Clear and button bar | `F3F3F3` | `202020` | base |
| Content | `FFFFFF` | `2B2B2B` | `FFFFFFFF` / `0DFFFFFF` over base |
| Separator | `E5E5E5` | `1D1D1D` | `0F000000` / `19000000` over base |
| Body, heading, standard label, outer ring | `E4000000` | `FFFFFFFF` | Keep alpha |
| Inner ring | `B3FFFFFF` | `B3000000` | Keep alpha |
| Track and thumb | `72000000` | `8BFFFFFF` | Over content |
| Indicator and resting accent | `0067C0` | `4CC2FF` | D1 / L2 |
| Info, warning, error circles | `0078D4`, `9D5D00`, `C42B1C` | `4CC2FF`, `FCE100`, `FF99A4` | Only info follows A / L2 |
| Icon symbol | `FFFFFFFF` | `E4000000` | Preblend over its circle |

The theme defines these colors in its token table. Appearance changes rebuild colors and reset animations so the next draw uses the new palette immediately. [fluent/tokens.rs L98–L157](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L98-L157) [gui/dialog.rs L547–L557](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L547-L557)

### Six button styles and states

Each pair lists light then dark, using the default blue palette. Standard borders are composited over the bar. Accent borders use the target fill for that state. The darker edge sits at the bottom on light standard buttons and both accent themes. Dark standard buttons highlight the top edge. [fluent/tokens.rs L116–L150](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L116-L150) [fluent/widgets.rs L59–L83](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L59-L83)

| State | Fill | Three edges | Remaining edge | Label ARGB |
|---|---|---|---|---|
| Standard, rest | `FBFBFB / 2D2D2D` | `E5E5E5 / 303030` | `CCCCCC / 353535` | `E4000000 / FFFFFFFF` |
| Standard, hover | `F0F0F0 / 363636` | `E5E5E5 / 303030` | `CCCCCC / 353535` | `E4000000 / FFFFFFFF` |
| Standard, pressed | `F5F5F5 / 272727` | `E5E5E5 / 303030` | Same as other edges | `9E000000 / C5FFFFFF` |
| Accent, rest | `0067C0 / 4CC2FF` | `1473C5 / 5AC7FF` | `003E73 / 42A7DC` | `FFFFFFFF / FF000000` |
| Accent, hover | `247CC8 / 45AADE` | `3586CC / 54B1E1` | `164A78 / 3C93C0` | `FFFFFFFF / FF000000` |
| Accent, pressed | `3D8ACD / 419AC7` | None | None | `B3FFFFFF / 80000000` |

Standard hover moves 4.5% toward black or white. Accent hover and press interpolate from bar to accent at 85% and 75%. The comments mention WinUI values of 90% and 80%. For matching xdialog use the adjusted values in the actual expressions. [fluent/tokens.rs L26–L28](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L26-L28) [fluent/tokens.rs L138–L147](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L138-L147)

## 6. Paint order within a frame

Clear to the button bar color. Fill the upper content area, then draw the custom image, heading, built-in icon and text inside the body scroll area, thumb and progress bar. Finish with the separator and buttons from left to right. The clear color already supplies the bar background. [fluent/mod.rs L101–L107](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L101-L107) [fluent/mod.rs L165–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L165-L234) [draw/list.rs L114–L126](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L114-L126)

### Painting a button layer by layer

The condition below qualifies only the default button for accent. Moving focus to a different button removes the accent from the default and leaves the newly focused button in standard colors. Cancel in a progress dialog always uses standard colors. This detail matters when interpreting the module comment “accent follows focus.” [fluent/mod.rs L218–L231](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L218-L231)

```text
accent = progress is absent
         and index == n - 1
         and (focus is absent or focus == n - 1)
pressed = (pointer_down and contains_pointer) or key_pressed
look = pressed ? pressed_style : (hovered ? hover_style : rest_style)
```

Dragging outside while held removes the pressed look. A press on another widget suppresses hover. Each button tracks `fluent.bg` and `fluent.acc_bg`. The visible fill fades linearly over 150 ms while the hidden style immediately tracks target changes. Borders and labels switch instantly. A new animation ID starts at its target and interrupted transitions resume from the displayed value. [gui/ui.rs L158–L164](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L158-L164) [fluent/widgets.rs L14–L20](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L14-L20) [fluent/widgets.rs L51–L69](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L51-L69) [gui/anim.rs L189–L209](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/anim.rs#L189-L209)

For a bordered button, fill the outer rectangle at radius 4 with the distinct edge color. Move the corresponding top or bottom edge inward by 1 and paint the other border color at radius 4. Inset all sides of the original rectangle by 1 and paint the current fill at radius 3. A pressed accent button uses one fill at radius 4. Focus rings require button focus, a visible-focus frame and an active window. The inner ring expands the centerline by 0.5 at radius 4.5 and width 1. The outer ring expands by 2 at radius 6 and width 2. Center the entire label last. A label 19 high starts 6.5 below the top of a 32-high button. [fluent/widgets.rs L63–L83](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L63-L83) [gui/theme.rs L312–L327](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L312-L327) [gui/ui.rs L400–L409](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L400-L409)

### Exact geometry of built-in icons

Fill a circle of radius 15 at (15, 17) within the 32-square box. The coordinates below are relative to that center. Preblend the symbol over the circle so the overlapping error strokes do not darken twice in dark mode. [fluent/widgets.rs L146–L187](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L146-L187)

| Icon | Geometry |
|---|---|
| Information | Dot at (0, −5.5), radius 1.6. Bar x=−1 to 1, y=−0.94 to 5.94 |
| Warning | Bar x=−1 to 1, y=−5.94 to 0.94. Dot at (0, 5.5), radius 1.6 |
| Error | Diagonals of a centered 9.9 square, endpoints at ±4.95 on both axes, width 2 with butt caps |

### Two progress modes share one row

Determinate mode centers a track of height 1 and radius 0.5. Clamp the target to 0–1 and animate changes over 250 ms with `cubic-bezier(0,0,0,1)`. Multiply the animated value by column width. If positive, draw that width from the left at height 4 and radius 2. Initial progress appears immediately. Indeterminate mode sets the determinate target to zero so returning normally grows from zero. [fluent/widgets.rs L20–L26](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L20-L26) [fluent/widgets.rs L89–L121](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L89-L121) [gui/anim.rs L189–L209](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/anim.rs#L189-L209)

Indeterminate mode draws only two moving segments. Let `t = (now − since) mod 2` in seconds and `E = cubic-bezier(0.4,0,0.6,1)`. Multiply offsets and lengths by column width. Intersect with the visible interval before rounding the ends to preserve them during entry and exit. The solver finds the curve parameter for the time coordinate and evaluates y, using up to 8 Newton iterations and a fallback of up to 64 bisections. [fluent/widgets.rs L106–L140](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L106-L140) [gui/anim.rs L23–L88](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/anim.rs#L23-L88)

| Segment | Active interval | Relative left edge | Width fraction |
|---|---|---|---:|
| 1 | 0 ≤ t < 1.5 | `−0.4 + 1.6 × E(t / 1.5)` | 0.4 |
| 2 | 0.75 ≤ t < 2 | `−0.9 + 1.896 × E((t − 0.75) / 1.25)` | 0.6 |

At width 300 and t=0 the first interval is [−120, 0], with no visible width. At t=0.75 it is [120, 240] and the second segment is still off the left edge. The returned segment count alone cannot predict how many are visible. [fluent/widgets.rs L111–L119](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L111-L119) [fluent/widgets.rs L206–L216](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L206-L216)

## 7. From logical coordinates to display pixels

### Pixel snapping during display list replay

Let `p = ppp` be physical pixels per logical pixel and `s(v) = round(v × p) / p`. Each physical client dimension is `max(1, round(desired × p))`. Replay applies a different rule to each primitive. [gui/dialog.rs L609–L615](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L609-L615) [draw/list.rs L114–L162](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L114-L162)

| Primitive | Replay rule |
|---|---|
| Solid and gradient rectangles, clips | Apply `s` to each edge independently. Keep the logical corner radius |
| Focus stroke | Set physical width `w = max(1, round(width × p))`. Map each centerline edge to `(round(v × p − w/2) + w/2) / p` and use logical width `w/p` |
| Paragraph | Snap only the layout origin with `s`, leaving glyph placement to the text engine |
| Custom image | Snap origin and dimensions independently, then add to get the opposite corner. Source size is `round(48 × p)` |
| Moving indicators, thumb, icon bars, circles, lines, polygons | Keep floating-point positions for subpixel precision |

At 150%, example A has a 480 × 300 physical client area. The separator spans `round(119 × 1.5) = 179` to `round(120 × 1.5) = 180`, just one physical pixel. A focus stroke of the same logical width becomes two. An image starting at 25 with width 48 at 1.1× would be 52 pixels wide if both edges were snapped. Rounding width separately gives 53, matching the bitmap. [draw/list.rs L238–L252](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L238-L252) [draw/list.rs L270–L280](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L270-L280) [gui/dialog.rs L221–L235](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L221-L235)

### Direct2D resources by lifetime

| Lifetime | Resources and reuse |
|---|---|
| Thread | `Text::shared` stores a single-threaded D2D factory, shared DirectWrite factory, font collections, rendering parameters and format cache in a thread-local `OnceCell<Rc<Text>>`. An extra reference survives via `mem::forget` to prevent a deadlock when a thread exits under the loader lock after using a hardware target. [draw/d2d/text.rs L85–L127](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L85-L127) [draw/d2d/text.rs L247–L261](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L247-L261) |
| Window target | Cast `ID2D1HwndRenderTarget` to `ID2D1DeviceContext`. Use BGRA8 UNORM, ignored target alpha and default rendering, allowing hardware or D2D software. Production builds request immediate presentation. Each target owns a recolorable solid brush, round stroke style, bitmap map and channel-swap buffer. [draw/d2d/mod.rs L37–L47](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/mod.rs#L37-L47) [draw/d2d/window.rs L1–L43](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L1-L43) [draw/d2d/canvas.rs L14–L42](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L14-L42) |
| Active bitmap | Upload by image ID on first use, reordering premultiplied RGBA to BGRA at stride `4 × width` and 96 DPI. Mark hits as used and draw with linear interpolation. At frame end release unused device bitmaps and reset retained flags. Upload failures log a warning. [draw/d2d/canvas.rs L76–L116](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L76-L116) [draw/d2d/canvas.rs L215–L220](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L215-L220) |

After `BeginDraw` set DPI to `96 × p`, identity transform, per-primitive antialiasing and grayscale text. Fixed text parameters use gamma 1.8, enhanced contrast 0.5, ClearType level 0, flat pixel geometry and `NATURAL_SYMMETRIC`. The brush receives straight floating-point color. Use the native rectangle, circle and line calls and aliased axis-aligned clips. `DrawTextLayout` reuses the measured layout with color fonts enabled. A DirectWrite layout failure logs a warning and yields zero size, one line and no drawable layout. Painting skips that paragraph. [draw/d2d/canvas.rs L45–L80](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L45-L80) [draw/d2d/canvas.rs L123–L160](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L123-L160) [draw/d2d/canvas.rs L202–L213](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L202-L213) [draw/d2d/text.rs L115–L117](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L115-L117) [draw/d2d/text.rs L284–L294](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L284-L294)

### Checking device recovery

On size changes call `Resize` on the current target. If creation, resizing or `EndDraw` fails, `present_retrying` discards the target and its device resources, recreates them and tries once more. A second failure returns an error and leaves the target empty for the next presentation to recreate. Individual image upload and paragraph layout failures never trigger this retry. [draw/d2d/window.rs L46–L81](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L46-L81) [draw/d2d/canvas.rs L62–L80](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L62-L80)

For geometry, colors and alpha compositing, the test-only WIC memory target forces software drawing and reads PBGRA back as opaque RGBA using the actual stride. The upstream HWND test creates an offscreen window, exercises 1× and 1.5×, resizes, clears the target deliberately, redraws and checks edge pixels in a CPU-readable copy. This tests recreation. Real device loss and driver faults still need separate testing. This chapter reports source analysis and calculations only. [draw/d2d/mod.rs L12–L21](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/mod.rs#L12-L21) [draw/d2d/wic.rs L62–L92](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/wic.rs#L62-L92) [draw/d2d/window.rs L124–L184](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L124-L184)

## 8. A minimal regression suite for an installer port

Start with fixed text measurements for A, B and C and compare logical rectangles. Then use real fonts and record family, line count, paragraph origins and scale. This isolates wrapping, layout and rounding differences. Add these cases to cover the remaining branches.

| Change | Expected result |
|---|---|
| Progress only, no text, images or buttons | 348 × 52. Adding just a short heading moves progress to y=75 and gives height 103 |
| Supply invalid image bytes | Content returns to x=24 with no empty 64-wide column |
| Mix Chinese paths, blank lines, RTL paragraphs and emoji | Check paragraph count, top offsets, right alignment and the heading ellipsis |
| Move a three-button dialog between 125%, 150% and 175% | Verify equal logical widths and adjacent snapped edges. Allow a one-physical-pixel difference between columns |
| Determinate → indeterminate → determinate | Check visible segments, track disappearance and return, and the starting fill on switching back |
