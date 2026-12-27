# 07 · xdialog 4.1.2 の Fluent ダイアログ描画を文字計測から Direct2D まで追う

[概要](README.md) · [Windows のインストール処理](02-windows.md)

短い本文と進捗バーだけのインストール画面は幅 348 です。左上に独自のアプリアイコンを加えると 412 に広がりますが、組み込みの情報アイコンなら 348 のまま収まることがあります。アイコンがどの列を使い、どの列に進捗バーの最小幅が適用されるかが鍵です。この違いを画面上のピクセルまで追います。単位は特記のない限り**論理ピクセル**です。クライアント領域の左上を原点とし、右と下を正とします。参照元は xdialog 4.1.2 のリリースコミット `e7772b0` に固定しています。 [fluent/mod.rs L109–L145](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L109-L145) [gui/runtime.rs L385–L389](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L385-L389)

## 1. レイアウト処理が返すもの

`Dialog::run_pass` は現在の倍率に合わせてアイコンと文字キャッシュを準備し、内容とフレームの状態を `DialogView` にまとめます。本文の上に大きく描くのは `main_instruction` 由来の `heading` です。`title` はウィンドウのタイトルです。見出しが変わらない場合は、まずこの二つを確認します。`body` には進捗画面で最後に更新した本文が入ります。 [gui/theme.rs L65–L85](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L65-L85) [gui/dialog.rs L237–L260](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L237-L260) [fluent/mod.rs L109–L125](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L109-L125)

テーマは必要なクライアントサイズ `desired_size` と各部の矩形 `parts` を返します。`Ui` は同じ座標から描画順の `Shape` リスト、ヒット判定領域、API のインデックスを持つボタン矩形を記録します。描画とヒット判定のバッファは次の処理でクリアして再利用します。この時点では論理座標なので、計測やヒット判定を画面上の丸めと切り分けて確認できます。 [gui/ui.rs L85–L127](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L85-L127) [gui/dialog.rs L253–L260](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L253-L260) [draw/list.rs L104–L126](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L104-L126)

自身で予約したフレームでは、物理サイズ、倍率、クリア色、描画リストが前回の表示成功時とすべて一致すると表示処理を省きます。文字はレイアウト ID・位置・色、画像は ID と描画先矩形で比較します。毎回同じ画像をデコードすると ID が変わり、比較もビットマップの再利用も効きません。物理幅か高さがゼロならサーフェスは即座に成功を返します。 [gui/dialog.rs L298–L323](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L298-L323) [draw/list.rs L76–L102](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L76-L102) [draw/image.rs L7–L29](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/image.rs#L7-L29) [draw/mod.rs L142–L155](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/mod.rs#L142-L155)

## 2. 文字列から幅・高さ・行数を求める

### フォント選択とベースライン

| 用途 | 論理サイズ | ウェイト | 光学サイズ | 行送り | 最大行数 |
|---|---:|---:|---:|---:|---|
| 見出し | 20 | 600 | 15 pt | 26.6015625 | 2 |
| 本文 | 14 | 400 | 10.5 pt | 18.62109375 | 制限なし、超過時はスクロール |
| ボタン | 14 | 400 | 10.5 pt | 18.62109375 | 1 |

候補は `Segoe UI Variable Text`、`Segoe UI Variable`、`Segoe UI`、`Ubuntu` の順です。Windows は末尾に `Segoe UI` を補い、システムと typographic の各コレクションを別々に検索します。`IDWriteFactory6`、typographic コレクション、対応するファミリ名がそろうと `wght` と `opsz` の両軸を指定し、光学サイズには論理サイズの 0.75 倍を使います。それ以外では通常の `CreateTextFormat` を呼びます。端末間で改行位置を比較するときは実際のファミリと生成経路を記録します。 [fluent/tokens.rs L165–L180](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L165-L180) [draw/mod.rs L45–L52](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/mod.rs#L45-L52) [draw/d2d/text.rs L264–L282](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L264-L282) [draw/d2d/text.rs L162–L194](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L162-L194)

行送りは `L = size × 2724 / 2048` に固定します。アセントとディセントを論理ピクセルで `a`、`d` とすると、ベースラインは行の上端から `a + (L - a - d) / 2` です。取得に失敗した場合は `2210/2048` em と `514/2048` em を使います。DirectWrite は均等な行間と最大高さ `f32::MAX` で段落ごとに UTF-16 のレイアウトを作り、`GetMetrics` から `width`、`height`、`lineCount` を、`GetLineMetrics` から先頭行のベースラインを取得します。末尾の空白は計測幅に含みません。 [draw/d2d/text.rs L137–L160](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L137-L160) [draw/d2d/text.rs L195–L239](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L195-L239) [draw/d2d/text.rs L334–L341](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L334-L341)

### 折り返し、双方向テキスト、省略記号

1. 空文字列はサイズも行数もゼロです。CRLF を LF に統一し、LF、CR、U+2029 で区切ります。空段落を含め各段落を最低一行と数えるため、`a\n\nb` は三段落です。幅指定時は `EMERGENCY_BREAK` で空白のない長いパスも折り返せます。幅が無制限なら `NO_WRAP` です。 [gui/text.rs L226–L232](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L226-L232) [gui/text.rs L250–L274](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L250-L274) [draw/d2d/text.rs L197–L208](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L197-L208)
2. 各段落の方向は最初の強い方向性を持つ文字で決まります。RTL 段落は `ceil(measuredWidth) + 1` の幅で再配置し、ブロック内で右に寄せます。追加の 1 もブロック幅に含めます。先頭段落が RTL なら `text_in` がブロック全体も列の右に寄せます。見出しと本文は独立して整列し、ボタンは API の逆順を保ちます。 [gui/text.rs L95–L98](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L95-L98) [gui/text.rs L258–L287](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L258-L287) [gui/ui.rs L203–L215](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L203-L215) [fluent/mod.rs L226–L231](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L226-L231)
3. 各段落の上端には丸め前の累積高さを使い、最後にブロックの幅と総高さを切り上げます。本文三行は `ceil(3 × 18.62109375) = 56` です。行ごとに切り上げると 57 になります。見出し二行の高さは 54 です。 [gui/text.rs L268–L287](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L268-L287)
4. 行数超過時だけ Rust の `char` ごとの UTF-8 終端位置を二分探索します。先頭から候補位置までの末尾空白を除き、U+2026 を一つ足して再配置し、行数を調べます。最短候補は `…` です。UTF-8 の境界は守れますが、結合文字や連結された絵文字が分かれる可能性があります。列幅が省略記号より狭くてもフォントは縮小しません。 [gui/text.rs L226–L248](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L226-L248)

### 進捗更新時の文字レイアウトの再利用

`TextCache` はブロックと段落を別に保持します。ブロックのキーは文字列、サイズ、太字と中央揃えのフラグ、折り返し幅、行数上限です。段落では最後の項目が方向になります。ハッシュ一致後も文字列と引数を照合し、前回の表で見つけた項目は今回の表に移します。終了時に表を交換して古い側をクリアします。フォント設定の参照先か世代が変わると両方を破棄します。色は描画時に指定するのでボタンの変色時にも再利用できます。DirectWrite の書式キャッシュは折り返しの有無を区別し、実際の幅は各レイアウトに渡します。 [gui/text.rs L110–L185](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L110-L185) [gui/text.rs L193–L224](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/text.rs#L193-L224) [draw/d2d/text.rs L162–L176](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L162-L176) [gui/ui.rs L203–L206](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L203-L206)

## 3. 最大幅で折り返してからウィンドウを縮める

最大幅 548 から左右 24 ずつを引くと、内容幅の上限は 500 です。`Custom` は画像の読み込みに成功した場合だけ場所を確保します。上流のテストではファイル欠落、不正なバイト列、画像なしのサイズを比較しています。 [fluent/mod.rs L38–L64](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L38-L64) [gui/theme.rs L89–L98](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L89-L98) [gui/dialog.rs L1227–L1246](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L1227-L1246)

| アイコン | 見出し・進捗の x | 本文の x | 見出し幅上限 | 本文幅上限 | 配置 |
|---|---:|---:|---:|---:|---|
| なし | 24 | 24 | 500 | 500 | なし |
| 情報・警告・エラー | 24 | 68 | 500 | 456 | 本文行の先頭、32 × 32、間隔 12 |
| 独自画像 | 88 | 88 | 436 | 436 | (24, 24) に固定、48 × 48、間隔 16 |

x は各列の起点です。RTL では文字位置が変わります。見出し `T` と本文 `B` を表の上限で配置し、欠けたブロックは幅・高さともゼロとします。以下の疑似コードで `n` はボタン数です。 [fluent/mod.rs L115–L145](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L115-L145) [fluent/mod.rs L168–L211](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L168-L211)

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

`widestLabel` は幅無制限、最大一行で計測します。ウィンドウが上限に達したら `labelMax` を超えるラベルだけを一行に収まるよう省略して再配置します。見出しと本文は最初の配置を使います。ボタンには画像列の 64 も含めて内幅全体を使います。組み込みアイコンの横に本文がなければ間隔 12 は不要で、幅は 32 です。 [fluent/mod.rs L121–L145](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L121-L145) [gui/ui.rs L217–L224](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L217-L224)

左から `j = 0` と数えて各セルの左端は `24 + j × (buttonW + 8)` です。右端の `n` セルに API の `n−1 … 0` の順で配置します。一つでも二列分を確保します。ボタン三つで最長ラベル幅が 170 なら必要幅は `3 × 194 + 16 = 598` ですが、クライアント幅は 548 が上限です。一列は `484/3 ≈ 161.33`、ラベル幅は約 137.33 です。描画リストの再生まで小数を維持します。 [gui/ui.rs L390–L403](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L390-L403) [fluent/mod.rs L214–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L214-L234)

## 4. 高さの配分と三つの計算例

### 本文に残る高さ

ボタンがあると区切り線 1、上余白 24、ボタン 32、下余白 24 の計 81 を確保します。ボタンがなければこの領域と最小高さ 184 の両方がなくなります。主画面、なければ最初の利用可能な画面の物理高さを倍率で割り、90% を使います。値が無効なら 800 とし、Fluent はさらに上限を 756 とします。 [fluent/mod.rs L147–L166](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L147-L166) [fluent/widgets.rs L14–L28](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L14-L28) [gui/runtime.rs L49–L50](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L49-L50) [gui/runtime.rs L362–L375](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L362-L375)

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

40 は本文に割り当てられる高さの下限で、短い本文なら高さ 19 に収まります。極端に低い画面では固定部分と下限の合計が予算を超える場合があります。最小高さで生じる余白は内容の下に残ります。**見出しと進捗バーだけで本文行がない場合**は両方の間隔 12 が加算され、合計 24 空きます。見出しもない場合は y=24 から進捗バーが始まります。 [fluent/mod.rs L147–L178](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L147-L178) [fluent/mod.rs L205–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L205-L234)

### A · 警告アイコン付きのインストール確認

計測済みの文字サイズを仮定し、配置を独立して検証します。見出し 160 × 27、本文 168 × 19、ボタン二つの最長ラベル幅 56、進捗なし、画面の高さは十分とします。本文行は幅 212、ボタンは 168 なので `W = clamp(212 + 48, 320, 548) = 320` です。間隔込みの見出し高は 39、本文行は 32、内容全体は 119 で、クライアント領域は **320 × 200** です。 [fluent/mod.rs L127–L166](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L127-L166) [fluent/mod.rs L173–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L173-L234)

| 要素 | x 範囲 | y 範囲 | 確認点 |
|---|---|---|---|
| 見出し | 24–184 | 24–51 | アイコン枠まで 12 |
| 警告アイコン枠 | 24–56 | 63–95 | 円の中心は (39, 80) |
| 本文 | 68–236 | 69.5–88.5 | 上下各 6.5、列右端は 296 |
| 区切り線 | 0–320 | 119–120 | 再生時に両端を別々に丸める |
| API 1 / API 0 | 24–156 / 164–296 | 144–176 | 下余白 24 |

### B · アプリアイコンとキャンセルボタンを持つ進捗画面

有効な独自画像、幅 300 未満の見出しと本文各一行、幅 28 のキャンセルラベルを仮定します。内容幅 `64 + 300 = 364` がボタンの `2 × 52 + 8 = 112` を上回ります。全幅は 412、内容列は x=88–388、見出しは y=24–51、本文は y=63–82、進捗は y=94–98 です。内容高は 122 です。ボタンは x=210–388、y=147–179 で全高は **203**、ボタンを除くと **122** です。37% で静止すると塗りの幅は 111、右端は x=199 です。 [fluent/mod.rs L127–L166](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L127-L166) [fluent/mod.rs L207–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L207-L234) [fluent/widgets.rs L93–L105](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L93-L105)

### C · 長いエラー詳細の本文をスクロールする

高さ 54 の二行見出し、組み込みエラーアイコン、40 行で高さ 745 の本文、ボタンあり、進捗なし、`view.max_height = 360` とします。本文は y=90 から始まり、表示高は `360 − 90 − 24 − 81 = 165`、最大スクロール量は 580 です。290 スクロールするとアイコンは本文とともに消え、見出し、区切り線、ボタンは残ります。独自画像なら領域外なので固定です。 [fluent/mod.rs L155–L205](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L155-L205)

表示領域は `W−4`、本文列は `W−24` までです。超過時だけクリップを設定し、`rowTop−scroll` に描いた後で解除し、つまみを重ねます。右端は `W−6`、上下の余白はゼロです。幅は 100 ms で 2 から 6 へ線形に変化し、半径は幅の半分で上限 3 です。ヒット領域は幅 6 で高さ全体を使います。つまみの高さは `clamp(viewH² / rowH, 12, viewH)` で約 36.54、半分までスクロールしたときの上端は y≈154.23 です。位置と幅には小数を保ちます。 [fluent/widgets.rs L193–L200](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L193-L200) [gui/ui.rs L286–L343](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L286-L343)

## 5. システム設定から描画色を決める

### パレットと合成順序

Windows の外観に従う場合、`AppsUseLightTheme` が 0 ならダークです。`Explorer\Accent\AccentPalette` を最低 28 バイト読み、4 バイトずつ先頭 3 バイトを RGB として L3、L2、L1、A、D1、D2、D3 の順に扱います。アクセント指定がなければ `99EBFF 4CC2FF 0091F8 0078D4 0067C0 003E92 001A68` です。基準色だけなら白へ 60%、40%、20% 補間し、中央に基準色を置き、黒へ 15%、40%、65% 補間します。 [gui/appearance.rs L82–L109](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/appearance.rs#L82-L109) [fluent/tokens.rs L18–L28](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L18-L28) [fluent/tokens.rs L78–L95](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L78-L95)

6 桁は不透明 RGB、8 桁はソースと同じ **AARRGGBB** 順です。合成結果は `Color` の 8 ビット演算に従います。内部では sRGB 符号値にアルファを乗算済みです。前景にアルファを掛けた値と背景に残りの透過率を掛けた値を個別に丸めて足します。補間にも符号値を使います。文字の実際の画素色には背景とグリフの被覆率も影響します。 [draw/color.rs L4–L17](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L4-L17) [draw/color.rs L39–L45](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L39-L45) [draw/color.rs L91–L105](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L91-L105) [draw/color.rs L125–L134](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/color.rs#L125-L134)

| 要素 | ライト | ダーク | 値または合成 |
|---|---|---|---|
| クリア色・ボタン領域 | `F3F3F3` | `202020` | base |
| 内容 | `FFFFFF` | `2B2B2B` | base に `FFFFFFFF` / `0DFFFFFF` |
| 区切り線 | `E5E5E5` | `1D1D1D` | base に `0F000000` / `19000000` |
| 本文・見出し・通常ラベル・外側リング | `E4000000` | `FFFFFFFF` | アルファ保持 |
| 内側リング | `B3FFFFFF` | `B3000000` | アルファ保持 |
| 進捗トラック・つまみ | `72000000` | `8BFFFFFF` | 内容の上に描画 |
| 進捗表示・通常時のアクセント | `0067C0` | `4CC2FF` | D1 / L2 |
| 情報・警告・エラーの円 | `0078D4`、`9D5D00`、`C42B1C` | `4CC2FF`、`FCE100`、`FF99A4` | 情報のみ A / L2 に連動 |
| アイコンの記号 | `FFFFFFFF` | `E4000000` | 各円に事前合成 |

配色はテーマのトークン表で定義します。外観が変わると色を作り直し、アニメーションをリセットするため、次の描画から新しいパレットが適用されます。 [fluent/tokens.rs L98–L157](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L98-L157) [gui/dialog.rs L547–L557](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L547-L557)

### ボタンの六つの見た目

各セルはライト、ダークの順で、標準の青を使います。通常ボタンの枠はボタン領域の色に、アクセントボタンの枠は各状態の目標の塗り色に合成します。ライトの通常ボタンと両テーマのアクセントボタンは下辺を暗くし、ダークの通常ボタンは上辺を明るくします。 [fluent/tokens.rs L116–L150](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L116-L150) [fluent/widgets.rs L59–L83](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L59-L83)

| 状態 | 塗り | 三辺 | 残りの辺 | 文字 ARGB |
|---|---|---|---|---|
| 通常・静止 | `FBFBFB / 2D2D2D` | `E5E5E5 / 303030` | `CCCCCC / 353535` | `E4000000 / FFFFFFFF` |
| 通常・ホバー | `F0F0F0 / 363636` | `E5E5E5 / 303030` | `CCCCCC / 353535` | `E4000000 / FFFFFFFF` |
| 通常・押下 | `F5F5F5 / 272727` | `E5E5E5 / 303030` | 他の三辺と同色 | `9E000000 / C5FFFFFF` |
| アクセント・静止 | `0067C0 / 4CC2FF` | `1473C5 / 5AC7FF` | `003E73 / 42A7DC` | `FFFFFFFF / FF000000` |
| アクセント・ホバー | `247CC8 / 45AADE` | `3586CC / 54B1E1` | `164A78 / 3C93C0` | `FFFFFFFF / FF000000` |
| アクセント・押下 | `3D8ACD / 419AC7` | なし | なし | `B3FFFFFF / 80000000` |

通常のホバーは黒または白へ 4.5% 寄せます。アクセントのホバーと押下はボタン領域の色からアクセント色へ 85%、75% 補間します。コメントには WinUI の 90%、80% が登場しますが、xdialog に合わせるときは実際の計算式の調整値を使います。 [fluent/tokens.rs L26–L28](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L26-L28) [fluent/tokens.rs L138–L147](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L138-L147)

## 6. フレーム内の描画順

ボタン領域の色でクリアし、上部の背景、独自画像、見出し、スクロール領域内の組み込みアイコンと本文、つまみ、進捗の順に重ねます。最後に区切り線とボタンを左から順に描きます。ボタン領域の背景はクリア色をそのまま使います。 [fluent/mod.rs L101–L107](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L101-L107) [fluent/mod.rs L165–L234](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L165-L234) [draw/list.rs L114–L126](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L114-L126)

### ボタンを層ごとに描く

アクセントを使えるのは次の条件を満たす既定ボタンだけです。他のボタンにフォーカスが移ると既定ボタンの強調は消え、移動先も通常色のままです。進捗画面のキャンセルは常に通常色です。冒頭のコメント「accent follows focus」を読む際はこの条件に注意します。 [fluent/mod.rs L218–L231](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L218-L231)

```text
accent = progress is absent
         and index == n - 1
         and (focus is absent or focus == n - 1)
pressed = (pointer_down and contains_pointer) or key_pressed
look = pressed ? pressed_style : (hovered ? hover_style : rest_style)
```

押したまま外へ出ると押下表示が消え、別の部品を押している間はホバーが抑制されます。ボタンごとに `fluent.bg` と `fluent.acc_bg` を追跡します。表示中の塗りは 150 ms で線形に遷移し、非表示側は目標変更に即応します。枠と文字は即時切り替えです。初回は目標値で表示し、中断時は表示中の値から再開します。 [gui/ui.rs L158–L164](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L158-L164) [fluent/widgets.rs L14–L20](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L14-L20) [fluent/widgets.rs L51–L69](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L51-L69) [gui/anim.rs L189–L209](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/anim.rs#L189-L209)

枠ありなら外側を特殊な辺の色で角丸半径 4 に塗り、該当する上辺または下辺を 1 内側へずらして通常の枠色を半径 4 で重ねます。元の矩形の四辺を 1 ずつ内側に寄せ、現在の塗り色で半径 3 の面を描きます。アクセント押下時は半径 4 の一層です。リングにはボタンのフォーカス、表示許可、アクティブウィンドウの三条件が必要です。内側の中心線は外へ 0.5、半径 4.5、幅 1、外側は外へ 2、半径 6、幅 2 です。最後にラベル全体を中央に置きます。高さ 32 のボタンで高さ 19 のラベルは上端から 6.5 です。 [fluent/widgets.rs L63–L83](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L63-L83) [gui/theme.rs L312–L327](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L312-L327) [gui/ui.rs L400–L409](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/ui.rs#L400-L409)

### 組み込みアイコンの形状

32 四方の枠内で (15, 17) を中心に半径 15 の円を塗ります。以下は中心からの相対座標です。記号色を円の色と事前合成し、ダークで斜線の交点が二重に暗くなるのを防ぎます。 [fluent/widgets.rs L146–L187](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L146-L187)

| アイコン | 形状 |
|---|---|
| 情報 | 点の中心 (0, −5.5)、半径 1.6。縦棒は x=−1〜1、y=−0.94〜5.94 |
| 警告 | 縦棒は x=−1〜1、y=−5.94〜0.94。点の中心 (0, 5.5)、半径 1.6 |
| エラー | 中心に置く一辺 9.9 の正方形の対角線二本。端点は各軸 ±4.95、幅 2、平端 |

### 一つの行で二種類の進捗を表示する

確定モードは中央に高さ 1、半径 0.5 のトラックを描きます。目標を 0〜1 に制限し、変化は 250 ms の `cubic-bezier(0,0,0,1)` で補間します。現在値と列幅の積が正のときだけ左からその幅を高さ 4、半径 2 で塗ります。初期値は即時表示します。不確定モードでは確定側の目標をゼロにするため、通常は復帰時にゼロから伸びます。 [fluent/widgets.rs L20–L26](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L20-L26) [fluent/widgets.rs L89–L121](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L89-L121) [gui/anim.rs L189–L209](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/anim.rs#L189-L209)

不確定モードは移動する二本だけを描きます。秒単位で `t = (now − since) mod 2`、`E = cubic-bezier(0.4,0,0.6,1)` とし、表の位置と長さに列幅を掛けます。可視区間を求めてから端を丸め、出入りの途中でも丸い形を保ちます。時間に対応する曲線のパラメータをニュートン法で最大 8 回、必要なら二分法で最大 64 回反復して求め、縦座標を評価します。 [fluent/widgets.rs L106–L140](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L106-L140) [gui/anim.rs L23–L88](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/anim.rs#L23-L88)

| 区間 | 動作時間 | 左端の相対位置 | 長さの比率 |
|---|---|---|---:|
| 1 | 0 ≤ t < 1.5 | `−0.4 + 1.6 × E(t / 1.5)` | 0.4 |
| 2 | 0.75 ≤ t < 2 | `−0.9 + 1.896 × E((t − 0.75) / 1.25)` | 0.6 |

幅 300 で t=0 の一本目は [−120, 0] なので見えません。t=0.75 では [120, 240] で、二本目はまだ左の外側です。関数が返した本数だけでは画面に見える本数を判断できません。 [fluent/widgets.rs L111–L119](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L111-L119) [fluent/widgets.rs L206–L216](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/widgets.rs#L206-L216)

## 7. 論理座標から画面のピクセルへ

### 描画リストの再生時にピクセルへ揃える

論理ピクセル当たりの物理ピクセル数を `p = ppp`、丸め関数を `s(v) = round(v × p) / p` とします。物理幅と高さはそれぞれ `max(1, round(desired × p))` です。再生時の規則は図形ごとに異なります。 [gui/dialog.rs L609–L615](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L609-L615) [draw/list.rs L114–L162](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L114-L162)

| 図形 | 再生時の処理 |
|---|---|
| 塗り矩形・グラデーション矩形・クリップ | 四辺に個別に `s` を適用し、角丸半径は論理値を維持 |
| フォーカス枠 | 物理幅 `w = max(1, round(width × p))`。中心線の各辺を `(round(v × p − w/2) + w/2) / p` に移し、論理幅 `w/p` で描画 |
| 段落 | 配置の左上のみに `s` を適用し、個々の文字は丸めない |
| 独自画像 | 原点とサイズを別々に丸め、その和を右下とする。元画像も `round(48 × p)` で用意 |
| 進捗表示・つまみ・記号の棒・円・直線・多角形 | 浮動小数点の位置を保ちサブピクセル精度で表示 |

例 A を 150% で表示すると物理サイズは 480 × 300 です。区切り線は `round(119 × 1.5) = 179` から `round(120 × 1.5) = 180` までの 1 ピクセルです。同じ論理幅でもフォーカス枠は 2 ピクセルになります。原点 25、幅 48、倍率 1.1 の画像で両端を丸めると幅 52 になりますが、幅を単独で丸めれば元のビットマップと同じ 53 になります。 [draw/list.rs L238–L252](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L238-L252) [draw/list.rs L270–L280](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/list.rs#L270-L280) [gui/dialog.rs L221–L235](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L221-L235)

### Direct2D リソースの寿命

| 寿命 | 保持するものと再利用方法 |
|---|---|
| スレッド | `Text::shared` はスレッドローカルの `OnceCell<Rc<Text>>` に単一スレッド型 D2D ファクトリ、共有型 DirectWrite ファクトリ、フォント集合、描画設定、書式キャッシュを保持します。ハードウェア利用後のスレッド終了時にローダーロック下で解放してデッドロックするのを防ぐため、`mem::forget` で参照を一つ残します。 [draw/d2d/text.rs L85–L127](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L85-L127) [draw/d2d/text.rs L247–L261](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L247-L261) |
| ウィンドウの描画先 | `ID2D1HwndRenderTarget` を `ID2D1DeviceContext` に変換し、BGRA8 UNORM、アルファ無視、既定の描画方式でハードウェアまたは D2D ソフトウェア描画を使います。製品ビルドは即時表示を要求します。単色ブラシ、丸端線のスタイル、ビットマップ表、色成分入れ替え用バッファを保持します。 [draw/d2d/mod.rs L37–L47](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/mod.rs#L37-L47) [draw/d2d/window.rs L1–L43](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L1-L43) [draw/d2d/canvas.rs L14–L42](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L14-L42) |
| 使用中のビットマップ | 初回に画像 ID ごとに乗算済み RGBA を BGRA に並べ替え、ストライド `4 × width`、96 DPI で転送します。再利用時は使用済み印を付け、線形補間で描きます。フレーム末に未使用分を解放し、残りの印を消します。転送失敗時は警告を記録します。 [draw/d2d/canvas.rs L76–L116](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L76-L116) [draw/d2d/canvas.rs L215–L220](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L215-L220) |

`BeginDraw` 後に DPI を `96 × p`、単位変換、図形ごとのアンチエイリアス、グレースケール文字に設定します。固定値はガンマ 1.8、強調コントラスト 0.5、ClearType レベル 0、平面ピクセル配置、`NATURAL_SYMMETRIC` です。ブラシには非乗算の浮動小数点色を渡します。矩形、円、直線の API と軸に平行なハードクリップを使い、`DrawTextLayout` は計測済みの配置でカラーフォントを有効にします。DirectWrite の配置失敗時は警告を記録し、サイズゼロ、一行、配置なしとして描画を省きます。 [draw/d2d/canvas.rs L45–L80](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L45-L80) [draw/d2d/canvas.rs L123–L160](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L123-L160) [draw/d2d/canvas.rs L202–L213](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L202-L213) [draw/d2d/text.rs L115–L117](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L115-L117) [draw/d2d/text.rs L284–L294](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/text.rs#L284-L294)

### デバイス復旧の確認

サイズ変更時は既存の描画先に `Resize` を呼びます。生成、サイズ変更、`EndDraw` の失敗時には `present_retrying` が描画先とデバイスリソースを破棄し、再生成して一度だけ再試行します。再失敗時はエラーを返し、描画先を空にして次の表示時に作り直します。個別の画像転送や段落配置の失敗では再試行しません。 [draw/d2d/window.rs L46–L81](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L46-L81) [draw/d2d/canvas.rs L62–L80](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/canvas.rs#L62-L80)

形状、色、合成の確認にはテスト用 WIC メモリ描画先を使えます。ソフトウェア描画を強制し、実際のストライドに従い PBGRA から不透明 RGBA に読み戻します。上流の HWND テストは画面外に窓を作り、1 倍と 1.5 倍、サイズ変更、意図的な描画先の破棄と再描画を行い、CPU から読めるコピーで境界画素を確認します。再生成経路は検証できますが、実際のデバイス喪失やドライバ障害は別途検証が必要です。本章はソース分析と計算に基づきます。 [draw/d2d/mod.rs L12–L21](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/mod.rs#L12-L21) [draw/d2d/wic.rs L62–L92](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/wic.rs#L62-L92) [draw/d2d/window.rs L124–L184](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L124-L184)

## 8. インストーラーに移植する際の最小回帰テスト

まず A、B、C に固定の計測値を渡し、論理矩形を比較します。次に実フォントでファミリ、行数、段落の原点、倍率を記録し、折り返し、配置、丸めの差を切り分けます。以下のケースも追加します。

| 変更 | 確認項目 |
|---|---|
| 文字・画像・ボタンなしで進捗だけ | 348 × 52。短い見出しだけを加えると進捗は y=75、全高 103 |
| 独自画像のデータを無効にする | 幅 64 の空白列が消え、起点は x=24 に戻る |
| 中国語のパス、空行、RTL 段落、絵文字を混ぜる | 段落数、上端、右揃え、見出し末尾の省略を確認 |
| 三ボタン画面を 125%、150%、175% の間で移動 | 論理幅の一致と隣接辺の丸めを確認し、列幅は物理 1 ピクセルの差を許容 |
| 確定 → 不確定 → 確定 | 可視区間、トラックの消失と復帰、戻ったときの塗りの起点を確認 |
