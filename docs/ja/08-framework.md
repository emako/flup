# 08 · xdialog のイベントループからインストーラー UI を設計する

xdialog 4.1.2 の Windows Fluent 経路を追います。1〜5 節は実装、6 節は実測、7〜9 節は flup への提案です。描画は [07](07-fluent.md)、フォールバックは [02](02-windows.md) を参照してください。**ダイアログを再構築しても、実行済みのインストール操作を繰り返してはいけません。**

## 1. スレッドの所有権、起床通知と結果

`XDialogBuilder::run_result` はアプリ本体を別スレッドに移し、元のスレッドでウィンドウを処理します。OnceLock で登録済みのハンドラーは置き換えられません。ワーカー終了時に ExitEventLoop を送ります。ページごとに builder を作らず、既存の winit ループには `winit-host` でイベントを転送し、期限を統合します。 [mod.rs L77-141](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/mod.rs#L77-L141) · [channel.rs L16-43](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/channel.rs#L16-L43) · [host.rs L1-26](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/host.rs#L1-L26)

- `InboxHandler::send` は mpsc に投入後、`wake_pending.swap(true)` で通知をまとめます。`begin_drain` は読み取り前にフラグを戻すので途中の到着も再通知できます。進捗要求自体は個別に残ります。終了時に窓と inbox を閉じ、未処理の表示要求を拒否して待機を解除します。 [channel.rs L51-122](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/channel.rs#L51-L122) · [runtime.rs L151-200](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L151-L200) · [runtime.rs L580-586](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L580-L586)

- `show_message` は ID と一度だけ返答するチャネルを作ります。プロキシでは照会・待機・await が可能です。結果がなければ UI スレッドの同期待機は `BlockingCallOnUiThread` になります。タイムアウトは TimeoutElapsed を記録して閉じるよう要求します。プロキシの破棄でも閉じます。サイレント実行を同意と扱ってはいけません。 [message.rs L121-211](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/message.rs#L121-L211) · [lib.rs L48-84](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/lib.rs#L48-L84)

- UI 以外のスレッドで進捗を開くと opened を待ちます。その後 ID で値、本文、不確定状態を送信します。UI スレッドは opened を待たないため、プロキシ取得は表示完了を保証しません。コールバックのプロキシは非所有で、true なら表示を継続し、false または panic なら閉じます。キャンセルだけ通知し、ダウンロードの終了は待ちません。 [progress.rs L110-179](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/progress.rs#L110-L179) · [dialog.rs L451-489](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L451-L489)

## 2. 非表示ウィンドウから最初の描画まで

1. Runtime はダイアログ ID と WindowId を別に管理します。文字処理、モニター倍率、高さの上限を決め、改行を正規化して進捗を 0 にします。計測後にサイズ変更不可の非表示ウィンドウを作ります。Windows では独自描画のクライアント領域にシステムの影と角丸を組み合わせます。 [runtime.rs L351-449](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L351-L449) · [dialog.rs L54-85](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L54-L85)

2. 作成途中の WindowId を retired に置き、失敗後に届く Destroyed がホストへ漏れるのを防ぎます。タイトルバーを設定し、表示前に AccessKit と WindowSurface を接続します。実際の倍率とサイズを使い、必要なら再計測します。非表示のままでは反映されないため、`set_visible(true)` の直後に `frame()` を呼びます。 [runtime.rs L445-482](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L445-L482) · [dialog.rs L268-278](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L268-L278)

3. 初回描画が成功してからコールバックとウィンドウを登録し、opened を返します。それ以前の構築失敗は Auto なら同じ要求を Win32 に渡せます。その後の描画失敗ではリソース再作成と警告が行われます。自動切り替えやインストール失敗と判断できません。`finish` は結果が空のときだけ通知します。 [runtime.rs L299-338](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L299-L338) · [runtime.rs L592-609](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L592-L609) · [dialog.rs L482-492](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L482-L492)

## 3. フレームの実行と待機

`run_pass(sizing)` は内容を DialogView に投影し、shapes と hits を再利用します。theme.ui の一回の実行で希望サイズ、部品領域、描画命令、当たり判定、ボタン順を生成します。操作状態は保持されます。倍率換算後の最大寸法差が 0.5 物理ピクセルを超えた場合だけサイズ変更を要求します。 [dialog.rs L239-323](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L239-L323)

- **自ら予約した**フレームで前回の描画成功、寸法、倍率、背景色、表示リストの一致を確認したときだけ転送を省きます。外部の再描画要求は別扱いです。判定領域とスケジュールは更新します。同文の set_text は即時復帰し、外観変更時は色の補間をリセットします。 [dialog.rs L307-323](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L307-L323) · [dialog.rs L521-558](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L521-L558)

- 基準は 16,667 µs。通常は基準とモニターの長い方の周期を採用し、滑らかな動きでは取得できればモニターに合わせます。144 Hz なら約 16.67 ms と 6.94 ms、30 Hz なら両方 33.33 ms です。照会値は約 1 秒保持します。遅れが 1 周期未満なら元の期限を維持し、それ以上なら現在から再開します。 [clock.rs L1-13](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/clock.rs#L1-L13) · [clock.rs L72-123](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/clock.rs#L72-L123) · [runtime.rs L618-630](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L618-L630)

- about_to_wait は要求とアクセシビリティ操作を処理してから各窓を調べます。期限到達なら再描画を依頼し、それ以外は直近の期限か Wait を選びます。遮蔽中や面積ゼロなら省略し、再表示時に描き直します。時間基準なのでテストでは時計を固定できます。 [runtime.rs L151-200](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L151-L200) · [runtime.rs L227-247](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L227-L247) · [event_loop.rs L114-124](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/event_loop.rs#L114-L124)

## 4. マウス、タッチ、キー操作の統合

- WinitInput は窓ごとにポインター位置、Shift、単一の接触 ID を保持します。ホイールは物理ピクセルなら倍率で割り、1 行を 40 論理ピクセルにします。タッチ中止は窓外で解放してポインターを消去します。Windows では背景の押下で枠のない窓をドラッグできます。 [input.rs L67-155](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/input.rs#L67-L155) · [runtime.rs L227-263](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L227-L263)

- 押下時に前フレームの hits を逆順で探し、最前面の ID を記録します。同じ ID の領域内で解放した場合だけ実行します。フォーカス喪失で押下を解除し、外へドラッグして離しても実行しません。次の描画前に解放される場合があるため、色だけで判定できません。 [dialog.rs L332-408](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L332-L408)

- Tab と Shift+Tab は見た目の順番で循環し、左右キーは端で止まります。Enter は連打を除外し、フォーカスがなければ既定ボタンを使います。Space は同じボタンで離したときに実行します。Esc は WindowClosed です。上下は 40、ページ移動はクライアント高の 90% です。Home/End の移動量は配置時に制限します。 [mod.rs L66-74](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L66-L74) · [keyboard.rs L74-146](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/keyboard.rs#L74-L146)

**連携上の注意。** 確認ヘルパーは `[no, yes]` の ButtonPressed(1) を肯定とします。Velopack の確認処理は `[ok_label, cancel_label]` の 0 番を肯定とします。Fluent のメッセージは最後のボタンを既定で強調します。既定、左端、肯定を独立して定義し、要求別のアクション表を使います。 [message.rs L71-88](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/message.rs#L71-L88) · [dialogs.rs L99-110](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/l18n/src/dialogs.rs#L99-L110)

## 5. アクセシビリティツリーも描画結果の一部

ルート 1 は AlertDialog または Dialog です。名前には title、空なら見出しを使い、説明には見出しと本文を連結します。2〜5 は見出し、アイコン、本文、進捗です。ボタンは `100 + API index` で表示順に並びます。有効なフォーカス先がなければルートに戻します。境界は ppp 倍し、確定進捗には四捨五入した 0〜100 と百分率を設定します。不確定進捗に数値は付けません。 [a11y.rs L30-130](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/a11y.rs#L30-L130)

AccessKit の操作をキューに入れてループを起こし、UI スレッドの activate と keyboard.focus に渡します。支援技術が有効な場合だけツリーを作り、同値の更新を省きます。標準アイコンの Information、Warning、Error は英語固定です。flup では意味情報も翻訳し、重要な警告を本文に含め、スクリーンリーダーで確認します。 [a11y.rs L142-254](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/a11y.rs#L142-L254) · [dialog.rs L439-473](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L439-L473)

## 6. 48 枚のオフスクリーン描画を実測

[07](07-fluent.md) 冒頭で倍率と状態を選びます。Windows の WIC ビットマップを対象に実際の `OffscreenDialog` で同じ Dialog 処理を走らせます。4 言語 × 2 倍率 × 6 状態、ダーク固定、システム配色なしです。t=0 で開き、入力後 0.02 秒と 0.52 秒で描画して後者を保存します。影、非クライアント領域、モニター移動、読み上げ自体は対象外です。 [offscreen.rs L52-116](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/offscreen.rs#L52-L116) · [offscreen.rs L135-182](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/offscreen.rs#L135-L182)

| 言語 | 100% の物理寸法 | 150% の物理寸法 | 左の主ボタンの論理矩形 |
|---|---|---|---|
| zh-CN | 386 × 200 | 579 × 300 | 24, 144, 165, 32 |
| zh-TW | 404 × 200 | 606 × 300 | 24, 144, 174, 32 |
| ja | 544 × 206 | 816 × 309 | 24, 150, 244, 32 |
| en | 534 × 200 | 801 × 300 | 24, 144, 239, 32 |

日本語本文は 2 行で高さ 38 となり、アイコンの 32 より 6 高くなりました。簡体字の左端は 150% で論理 24 から物理 36 になります。左が API の 1 番、初期 Enter が 1、Tab 後の Enter が 0、主ボタン内の解放が 1 になることを検証します。0.64 の進捗はツリー上 64% です。数値は文言、フォント、OS に依存します。リポジトリ直下から以下を実行します。非公開フックは検証専用です。

```powershell
cargo run --locked --manifest-path lab/fluent/Cargo.toml
```

## 7. flup が再利用する部分と自前で持つ部分

**操作の複雑さで分けます。** 確認、エラー、本文が変化する進捗には xdialog の公開 API を使えます。パス入力、同意欄、構成選択、入力検証、画面遷移には常設の窓が必要です。WinUI 3 または独自描画を選びます。`winit-host` はイベントループ統合用で、FluentTheme や Ui の拡張 API は公開しません。`__test` や画面画像を本番のコントロールに使いません。 [lib.rs L8-44](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/lib.rs#L8-L44) · [host.rs L1-26](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/host.rs#L1-L26) · [theme.rs L199-244](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L199-L244)

次の 6 つの契約に分離します。描画側が消失してもワーカーは中止の可否、進行段階、復旧方法を判断します。

```text
Engine       execute(command, tx) -> Result + ordered events
Coordinator  reduce(state, event) -> (state, effects)
ViewModel    project(state, locale, capabilities) -> immutable page
Layout       measure(page, fonts, scale, viewport) -> geometry + hits + semantics
Presenter    present(scene, surface) -> shown | transient | unavailable
Host         poll(deadline) -> input | dpi | resize | a11y | close
```

- Engine はファイル、ロック、検証、永続化を担当します。Coordinator だけが進行状態を書き換え、開始・中止・再試行を版付き命令にします。ViewModel に操作 ID、リソースキー、引数を持たせ、訳文から操作を判定しません。描画・入力・支援技術でノード ID と領域を共有します。

- Host が Windows の寿命とフォーカスを管理します。編集欄には標準コントロールを優先し、IME の変換・候補位置、クリップボード、選択範囲、読み上げ、ショートカット、ハイコントラストを検証します。xdialog のキー集合は移動と実行用なので、文字編集を単独で実現できません。 [input.rs L10-24](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/input.rs#L10-L24)

## 8. 画面遷移、キャンセルと縮退

永続トランザクションと一時的な表示状態を分離します。InstallerSnapshot は tx、generation、seq、phase、completed、total、canCancel、errorCode、allowedActions を持ちます。ViewState はスクロール、ホバー、入力途中の値、言語を持ちます。マウスの状態は永続化しません。

```text
Welcome → Options → Preflight → Staging → Switching → AwaitReady → Complete
                       ↓           ↓          ↓             ↓
                     Blocked    Canceling    Repair       Rollback
```

1. Welcome と Options は下書きだけ編集し、次へ進む際に検証して対象を固定します。Preflight でアーキテクチャ、空き容量、依存、権限を確認します。Blocked では既存アプリを削除せず再試行・編集を許可します。許諾や削除の選択肢が表示できない場合は停止して代替画面を提供します。

2. Staging は最新の進捗だけを保持し、段階ごとに毎秒 10 回を初期目安とします。エラー・確認・終了は省略しません。総量不明なら百分率を隠します。段階変更だけで進捗を初期化し、同じ段階で古い連番や逆行するバイト数を拒否します。

3. 閉じる、Esc、中止を CancelRequested に統一します。重複操作を無効化し、ワーカーの後処理完了後に Canceled とします。Switching と競合した場合はワーカーの TooLate を受けて監視を継続します。切り替えや DB 確定中はキャンセル不可とし、強制終了で代用しません。

4. AwaitReady ではまだ復旧できます。stable の永続化後にだけ成功と表示します。シェル連携だけ失敗したら利用可能・要修復とし、連携のみ再試行します。復旧先がなければ修復と匿名化ログを提示します。再接続時はスナップショットを読み、seq + 1 から購読します。

5. 操作は `(tx, generation, pageEpoch, actionId, requestId)` を持ち、同じ requestId の実行は一度だけです。再作成で pageEpoch を増やし古いクリックを無効にします。初回描画失敗時は標準確認画面に切り替えられますが、複雑な選択を省いて同意扱いにしません。同じ状態を渡して、実行命令は再送しません。

## 9. コントリビューター向けの受け入れ試験

- **ロジック。** キャンセルと切り替えの順番を入れ替え、終了結果が一度だけになることを確認します。旧世代の進捗・コールバック・キーとマウスの同時操作でも二重起動させません。翻訳で操作 ID は変えません。

- **オフスクリーン。** 100%、125%、150%、200% で画像、ボタン領域、フォーカス ID、結果、意味ツリーを比較します。折り返し、多言語混在、長いパス、進捗ゼロ、エラーも含めます。意味と配置を先に検証し、同じフォント環境で画素比較します。現行の実測は 100% と 150% です。

- **システム。** VM でモニター間の DPI、キーのみの操作、Narrator、配色変更、ハイコントラスト、RDP、ソフトウェア描画、デバイス作成失敗・喪失、UI 再接続を検証します。tx、連番、描画方式、切り替え理由、初回描画時間を記録します。ブラウザー画像では代替できません。
