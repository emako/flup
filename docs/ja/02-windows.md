# 02 · Windows で Setup を開いてからアンインストールまで

[概要](README.md) · [ビルドと成果物](01-pack.md) · [SDK と更新](03-update.md)

Velopack 1.3.39-g8d2844f プレビュー版の Windows EXE 経路を追う。MSI は分岐に影響する箇所に絞る。R はインストールルート、P は Locator が最終的に選んだパッケージディレクトリを指す。例は[ローカル実験](06-lab.md)から取り、ソースから分かる挙動と実測結果を区別する。

## 1. プログラム間の起動関係

```mermaid
sequenceDiagram
  participant S as Setup.exe
  participant D as インストール先
  participant W as Windows Shell
  participant A as メインプログラム
  participant U as Update.exe
  S->>S: 自身を mmap し、内蔵 Full の nuspec を読む
  S->>S: 依存関係、空き容量、OS、CPU、上書きを確認
  S->>D: Update、任意の Stub、原本、current を配置
  S->>W: 指定されたショートカットを作成
  S->>A: --veloapp-install 1.0.1
  A-->>S: 速やかに終了
  S->>W: HKCU にアンインストール情報を登録
  opt 対話モード
    S->>A: VELOPACK_FIRSTRUN=true
  end
  W->>A: 新規 lnk は既定で current 内のアプリを指す
  Note over U,A: 別経路ではルートの Stub が Update.exe start を呼ぶ
  A->>U: apply --waitPid ... --package ...
  U->>D: 一時ディレクトリに展開して current を切り替える
  U->>A: VELOPACK_RESTART=true（再起動時）
```

既定で保守用 PE は3種類ある。Setup は初回に使うインストーラー、Update はアプリ本体の外に置く保守ツール、Stub は起動引数を転送する小さなプログラムだ。メインプログラム内の SDK は短時間のフックと更新確認を担う。4者のバージョンは異なり得るため、更新プロトコルには旧版の呼び出し元との互換性が必要になる。[setup.rs L100–206](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L100-L206) · [stub.rs L19–54](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/stub.rs#L19-L54) · [update.rs L20–73](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L20-L73) · [VelopackApp.cs L172–252](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L172-L252)

### xdialog 4.1.2 が Fluent と Win32 TaskDialog を選ぶ仕組み

Windows 10/11 では Setup と Update は既定で **xdialog 4.1.2 が自前で描画する Fluent ダイアログ**を優先し、イベントループ、ウィンドウ、初回フレームを用意できないときに Win32 TaskDialog に切り替える。ハードウェア支援が使えなくても Direct2D がソフトウェアで Fluent を描画できる場合がある。自前の描画が成立しない段階でダイアログのバックエンドを切り替える。

**DX11 はどこで使われるか。** 「DX11 版 TaskDialog」と呼ぶと `D3D11CreateDevice` や Feature Level 11 の確認を想像しやすい。この版では `ID2D1HwndRenderTarget` を作り、そこから `ID2D1DeviceContext` を取得する。xdialog がレイアウトとコントロールを描画し、文字には DirectWrite を使う。外観は WinUI 3 の ContentDialog に倣う。システムの `TaskDialogIndirect` は別経路だ。flup で DX11 の対応だけを条件にすると、使えるソフトウェア描画まで除外してしまう。[描画 API](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/mod.rs#L1-L45) · [ウィンドウの描画先](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L1-L55) · [Microsoft の HWND 描画先の説明](https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-id2d1factory-createhwndrendertarget%28constd2d1_render_target_properties_constd2d1_hwnd_render_target_properties_id2d1hwndrendertarget%29)

| 条件 | 選択 | その後の動作 |
|---|---|---|
| Windows 10/11、既定の Auto、ハードウェア使用可 | Direct2D の既定ターゲットで Fluent を描画 | システムのテーマとアクセント色を使用 |
| Auto、リモートデスクトップ、VM、ハードウェア支援なし | Fluent を試し、Direct2D のソフトウェア描画を許可 | 初期化または初回表示失敗時にシステムダイアログへ移行 |
| Auto、イベントループ作成失敗 | Win32 TaskDialogManager を登録 | 処理スレッドは続行 |
| Auto、文字処理、ウィンドウ、描画面、初回フレームの失敗 | 要求とコールバックを保持し Win32 へ渡す | 同じセッションで後から開くメッセージと進捗表示も Win32 |
| Auto、Windows 10 未満またはバージョン取得失敗 | 直接 Win32 | Fluent は試さない |
| Fluent を明示指定 | 自前描画で自動切り替えを無効化 | ウィンドウ作成失敗は呼び出し元へ通知 |
| MSI の EarlyBootstrap | init_win32_direct を呼ぶ | このカスタムアクションは Win32 を直接使う。MSI 画面全体を xdialog が描画するわけではない |

**エントリーポイントから初回フレームまで**

1. プレビュー版で xdialog が 3.1.9 から 4.1.2 になった。`Cargo.toml` は直接呼び出し用の `win32-direct` を有効にし、`Cargo.lock` は実際の版を固定する。Setup と Update の入口は引き続き `XDialogBuilder::new().run_result(real_main)`。既定は Auto と SystemDefault で、メインスレッドがイベントループを処理し、別スレッドで本処理を走らせる。[依存関係](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/Cargo.toml#L70-L76) · [バージョン固定](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/Cargo.lock#L5998-L6002) · [Setup](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L60-L70) · [Update](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L135-L145) · [Builder](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/builder.rs#L3-L48)
2. `resolve_here` は `RtlGetVersion` で取得、キャッシュした OS メジャー版が10以上なら `(Fluent, true)` を選ぶ。true はフォールバック許可を表し、Fluent 明示時は false。特定の PC だけ挙動が違えば診断用環境変数 `XDIALOG_BACKEND` を確認する。[OS バージョン](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/platform_win.rs#L97-L110) · [選択とループ作成失敗](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/mod.rs#L32-L120)
3. `Runtime::show → try_show` が新規ウィンドウと初回フレームを扱う。表示成功まで要求を保持し、失敗や構築時の panic を捕捉した場合、Auto はセッションを Win32 に変更して同じ要求を再送する。表示後にデバイスを失うと `present_retrying` はデバイス資源を解放し、描画先を再作成して一度再試行する。実行中の任意の描画失敗でも初回表示時と同じ切り替えが保証されるわけではない。[初回表示の契約](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L1-L19) · [失敗時の切り替え](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L299-L345) · [デバイス再構築](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L45-L81)
4. Win32 側はダイアログ専用スレッドを作り、必要なら v6 のアクティベーションコンテキストを有効にし、Common Controls v6 の `TaskDialogIndirect` を解決する。Win32 呼び出しの失敗も上位に通知できるようにする。[TaskDialog の管理](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/win32.rs#L1-L46) · [有効化と検索](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/win32.rs#L232-L272) · [システム呼び出し](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/win32.rs#L350-L397)

**対象のウィンドウ**

- `l18n` はタイトル、主指示、本文、アイコン、ボタンを `XDialogOptions` に変換する。メッセージには `show_message`、進捗には `show_progress_ex` を使う。サイレント時の進捗表示と進捗ウィンドウ作成失敗時は Noop を返す。進捗が表示されなくてもインストール失敗とは限らない。[メッセージ](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/l18n/src/dialogs.rs#L24-L57) · [進捗](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/l18n/src/progress.rs#L67-L101)
- 起動画像がない Setup は xdialog の進捗表示を使い、画像があれば `SplashWindow::run` を使う。MSI の `EarlyBootstrap` は WiX DLL 内で Win32 を直接初期化する。プレビュー版は Setup/Update 自身の PE のアイコングループ1と RT_ICON から ICO を再構成し、共通ダイアログに渡す。[インストール進捗](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/splash.rs#L53-L82) · [MSI 入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/wix-dll/src/lib.rs#L51-L60) · [アプリアイコン](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/app_icon.rs#L8-L79)
- xdialog はシステムの配色を読む。取得できない場合、青の既定色はダークで L2 `#4CC2FF`、ライトで D1 `#0067C0`。ダークの背景は `#202020`。対話式ハンドブックも同じダーク配色を採用し、ブラウザーで経路選択を模擬する。端末の描画デバイスは調査しない。[Fluent の配色](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L18-L24) · [色の取得と合成](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L78-L138)

**flup への提案。** メッセージ、確認、進捗を共通の要求として表現する。切り替え時に再送するのは UI 要求だけに限定し、インストール処理の再実行を防ぐ。初回フレーム確認までボタンのコールバックと進捗を保持し、切り替え後も同じ要求 ID を使い確認の二重処理を避ける。選択したバックエンド、失敗段階、エラーコード、初回表示の有無を記録する。[上流の障害注入テスト](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/tests/fallback.rs#L1-L80)

## 2. PE からパッケージを開く

1. `main → real_main → main_inner` はダイアログ基盤内で動き、正常なら終了コード0、エラーなら1になる。`--silent` は対話を無効にし、ほかに `--verbose`、`--log`、`--installto` がある。`--` 以降はアプリ引数として保持し、この版では明示的に OsString で解析する。デバッグビルドには追加の入口がある。Setup 自身が Windows 7 SP1 以上を確認し、アプリの最低 OS は別に調べる。[setup.rs L60–188](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L60-L188)
2. `header_offset_and_length` が静的予約領域からオフセットと長さを読む。Release ビルドは実行中の EXE を開いて mmap し、指定範囲を `load_bundle_from_memory` へ渡す。システム一時領域に ZIP を複製せず、署名より前のペイロードを特定できる。bundle signature は位置を示すマジック値だ。[setup.rs L19–58](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L19-L58) · [setup.rs L189–210](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L189-L210) · [bundle.rs L39–90](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L39-L90)
3. PE32/PE32+ データディレクトリの5番目にある証明書テーブルを証明書長と8バイト境界に従い走査し、チャネルタグを読める。メタデータの読み取りだけでは発行者を信頼できるかの検証は確認できない。フックと初回起動の前に**ディスク上の** `current\sq.version` の変更を試み、失敗は警告にとどめる。コピー済みの Full は元のまま残る。[setup.rs L211–299](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L211-L299) · [install.rs L215–231](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L215-L231)
4. `BundleZip.read_manifest` が nuspec から識別情報と起動先を読む。id が空、バージョンが 0.0.0、Windows で mainExe が空なら拒否し、空のタイトルには id を使う。`id/version/title/authors/mainExe`、`machineArchitecture`、`osMinVersion`、`runtimeDependencies`、`channel`、`shortcutLocations/shortcutAumid` を確認する。インストール先を特定する不変の ID、表示名、実行ファイル名を分けて扱う。[bundle.rs L201–219](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L201-L219) · [bundle.rs L443–525](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L443-L525)

## 3. 初回インストールの前提条件と確認順

| 順 | 処理 | 観察できる結果 |
|---|---|---|
| 1 | ランタイム依存関係を処理 | 後で容量不足と分かってもシステム依存物が導入済みの場合がある |
| 2 | 指定先か既定の `LocalAppData\{id}` を先に作成 | 失敗後に空ディレクトリが残り得る |
| 3 | `compressed + extracted + 50,000,000` バイトと `GetDiskFreeSpaceExW` の総空き容量を比較 | API 成功時のみ不足判定。ファイルシステムの全コストを含む値ではない |
| 4 | アプリの最低 OS、次に CPU | 未指定の項目は省略 |
| 5 | 空でなく `.dead` のない場所なら既存版の特定と上書き確認 | キャンセルでも Ok が返るので終了コードだけでは導入を確認できない |
| 6 | 承認後にルート配下のプロセスを止め、ルート全体を改名し、空のルートを再作成して Locator を構築しロック取得 | ロックは改名後で、それ以前は保護しない |

空判定は[util_common.rs L65–73](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_common.rs#L65-L73)、処理順は[install.rs L16–128](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L16-L128) · [bundle.rs L79–93](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L79-L93)を参照。x86 OS は x86、x64 は x86/x64、ARM64 は x86/ARM64 を受け付け、Windows 11 と判定した ARM64 では x64 も許す。この関数は未知の OS または対象アーキテクチャを通す。バージョン文字列の変換と下位の比較、特に build 引数と実際のマスクを合わせて確認する。[util.rs L258–327](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/util.rs#L258-L327) · [util.rs L341–370](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/util.rs#L341-L370)

プレビュー版の x86/x64 インストーラーと保守ツールには Windows 7 のインポート互換処理がある。アプリのランタイムの対応範囲は別途確認する。[互換処理の範囲](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/win7-shims/src/lib.rs#L1-L25)

### 依存物のインストールはアプリのロールバック対象外

- カンマ区切りの各値の前後の空白を除き、WebView2、定義済み .NET Framework、VC++、解析できる現行 .NET に分類する。不一致は検査対象から外れる。各種が `is_installed / get_download_url / get_exe_name / install` を実装する。Framework はレジストリの Release、VC++ は導入済みプログラム、現行 .NET は対象アーキテクチャとランタイム種別のディレクトリで major/minor が同じで build が十分な版を探す。[runtimes.rs L109–165](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L109-L165) · [runtimes.rs L197–246](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L197-L246) · [runtimes.rs L459–484](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L459-L484) · [runtimes.rs L559–622](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L559-L622)
- 足りないものをまとめて一度確認し、順次取得、実行する。ユーザーの Downloads に同名ファイルがあれば取得を飛ばす。共通引数は `/norestart`、サイレントは `/q`、対話時は `/passive /showrmui`。共通処理では 0、1638 は成功、3010 は再起動が必要、1602、1618、5100 はエラー。種類ごとの上書きもある。[prerequisite.rs L12–74](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/prerequisite.rs#L12-L74) · [runtimes.rs L83–107](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L83-L107)
- キャンセルや再起動要求による `Ok(false)` は Setup の install では `Ok(())`、apply ではエラーになる。自動配布では導入状態を再確認する。flup では再起動、キャンセル、導入失敗に別の終了コードを割り当て、依存物は専用キャッシュで再検証し、失敗時は有効版を変えない。[install.rs L28–36](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L28-L36) · [apply_windows_impl.rs L124–141](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L124-L141)

## 4. Full のファイル配置

```text
%LOCALAPPDATA%\FlupProbe\                 R
  FlupProbe.exe                           ルートの Stub。元は FlupProbe_ExecutionStub.exe
  Update.exe                              元は lib/app/Squirrel.exe
  current\
    Probe.exe                             マニフェストの mainExe
    Probe.dll、Velopack.dll、その他のアプリ資源
    sq.version                            インストール済み XML
  packages\                               P の既定値
    FlupProbe-1.0.1-full.nupkg            埋め込みパッケージ原本
    .velopack_lock                        ロック状態はハンドルで判断
    .betaId                               SDK が必要時に作成
    VelopackTemp\tmp_<乱数文字列>\        apply の作業領域とバックアップ
```

- パス定義は[locator.rs L194–239](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L194-L239) · [locator.rs L337–389](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L337-L389)にある。`get_ideal_local_nupkg_path` は id と版からローカル名を作り直す。既定の P は current と同じ階層で、通常の切り替えでは Update.exe のあるルートを移動しない。
- `install_impl` は Squirrel.exe で終わる項目を Update.exe に抽出する。全 Stub は接尾辞で選び `_ExecutionStub` を外してルートに置く。Stub の抽出失敗は警告のみ。次に P を作り、原本全体をコピーしてアプリを展開する。進捗通知は5、10、10～90への換算値、100の順で、**アンインストール登録は100の後**になる。[install.rs L189–257](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L189-L257) · [bundle.rs L273–298](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L273-L298)
- Windows では旧版互換のため先に nuspec を `sq.version` に書く。共通の展開ループは `lib/<1階層>/` を除き、ディレクトリ、選択済み更新プログラム、Stub を飛ばす。現行パッケージの `lib/app/sq.version` も通常展開する。リンク記述は対象配置後に処理する。[bundle.rs L300–395](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L300-L395)
- 展開後にメインプログラムの存在を確認し、ショートカット作成、インストールフック、アンインストール登録を行う。対話時は元のアプリ引数と初回起動用の環境変数を渡して起動する。サイレントでもインストールフックは動く。[install.rs L225–256](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L225-L256)

新しい `--noStub` はルートランチャーだけを省き、Update.exe とアプリの起動先は残る。展開時の sq.version 書き込み失敗と nuspec 不在も区別し、アクセス拒否やファイル使用中なら元のエラーを保持する。[ランチャーの省略](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L106-L119) · [書き込みエラーの分類](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L313-L325)

### 上書きインストールで復元できる範囲

旧ルートを `with_extension(random_string(16))` で決めた場所へ移す。`install_impl` 成功時は旧ルートの削除を試み、失敗時に旧ルートがあれば新プロセス停止、新ルート削除、旧ルートの復名を試す。復元中のエラーは無視する。改名後から `install_impl` に入る前の空ディレクトリ作成やロック取得で早期に戻ると復元分岐を通らない。初回は旧ルートがなく、レジストリ、ショートカット、外部ランタイムの変更を一括で戻す仕組みもない。プロセス中断時にも末尾の復元処理は走らない。[install.rs L103–168](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L103-L168)

## 5. 場所の特定、ロック、書き込み権限

| 呼び出し元 | 特定方法 | 注意点 |
|---|---|---|
| .NET アプリ | 親の Update.exe とアプリと同じ場所の sq.version を起点に、app-版形式と current 内の入れ子にも対応 | publish 直下からの起動には通常インストール情報がない。AssemblyVersion からは判定できない |
| ネイティブ Update | 自身の位置、明示した root、アプリのコンテキスト | rootDir と packageDir は異なり得る。明示引数を昇格後の子にも渡す |
| 通常更新 | R が書き込み可能ならその配下の P、制限時はユーザーの LocalAppData にある packages と Update.exe も使える | P と R が別ボリュームなら P から R へ単純に改名できない |
| portable / MSI | それぞれルートの `.portable` と `.msi-installed` | portable は Shell 統合の一部を省き、MSI は独自にアンインストールを管理 |

[WindowsVelopackLocator.cs L59–162](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L59-L162) · [locator.rs L133–184](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L133-L184) · [locator.rs L380–472](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L380-L472) · [update.rs L166–187](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L166-L187)を参照。Windows の既定ログは `%LOCALAPPDATA%\velopack\velopack_{id}.log`。ID 未解決なら共通ログ、ネイティブ側には一時ディレクトリへのフォールバックもある。[logging.rs L56–80](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/logging.rs#L56-L80) · [WindowsVelopackLocator.cs L164–176](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L164-L176)

.NET は取得時に `P\.velopack_lock` を `FileShare.None` で開きファイルをロックする。Rust は同じパスを `share_mode(0)` で排他オープンする。使用中かはハンドルの寿命で決まり、ファイルの有無からは分からない。取得、インストール、apply は個別にロックし、取得完了から apply 開始までは解放する。通常起動やアンインストールでも同じロックを持つとは限らない。[UpdateManager.cs L533–545](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L533-L545) · [LockFile.cs L118–135](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/LockFile.cs#L118-L135) · [lockfile.rs L110–131](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/lockfile.rs#L110-L131) · [locator.rs L349–356](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L349-L356)

## 6. Shell、メインプログラム、保守ツール

### 二つの起動経路

1. 新規 lnk は target と icon を `R\current\<mainExe>`、作業ディレクトリを current にして AppUserModelID も書く。`next_locations - prev_locations` にだけ作成し、ユーザーが削除した設定を極力尊重する。既存リンクは無効なリンク先を直し、アイコンと AUMID を同期し、タイトル変更時には改名候補も選ぶ。[shortcuts.rs L81–184](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/shortcuts.rs#L81-L184) · [shortcuts.rs L196–242](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/shortcuts.rs#L196-L242)
2. Stub があれば `R\<PackTitle または PackId>.exe` を直接起動できる。[PackTitle を優先し、未指定なら PackId を使う](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L409-L414)。Stub は同じ場所で Update.exe を探し、`start -- <元の引数>` を渡し、フォアグラウンドへの切り替えを許可して終了する。Update は位置の特定に失敗するとローカル Full のマニフェストを読める。旧 app-* があれば移行して PostOnly を使う。通常は mainExe または明示の exe を current を作業ディレクトリとして起動する。[stub.rs L19–54](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/stub.rs#L19-L54) · [start_windows_impl.rs L61–133](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/start_windows_impl.rs#L61-L133) · [start_windows_impl.rs L136–174](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/start_windows_impl.rs#L136-L174)

[Windows の公式説明](https://docs.velopack.io/packaging/operating-systems/windows)はルートの固定入口を紹介している。Stub を通らない場合は対象版の実際の lnk target を確認する。毎回起動時に中断を修復したい flup では全管理対象の入口を固定 Launcher に向ける。

### フックは短時間だけ動くメインプログラム

| イベント | 引数または環境変数 | 対象と制限時間 | 失敗時などの挙動 |
|---|---|---|---|
| インストール | `--veloapp-install <v>` | 新版、30秒 | 警告後に続行 |
| 更新前 | `--veloapp-obsolete <v>` | 旧版、15秒 | 呼び出し元が戻り値を無視 |
| 更新後 | `--veloapp-updated <v>` | 新版、15秒 | 呼び出し元が戻り値を無視 |
| アンインストール | `--veloapp-uninstall <v>` | 旧版、ネイティブ側の指定は60秒 | 清掃を続行 |
| 初回起動 | `VELOPACK_FIRSTRUN=true` | 通常プロセス | SDK 処理後に通常起動 |
| 更新後の再起動 | `VELOPACK_RESTART=true` | 通常プロセス | 失敗後の再起動も含め今回の自動適用を抑止 |

`run_hook` はメインプログラムを current で実行し、終了コード0を成功とし、タイムアウト時は終了を試みる。起動して待機処理を終えた後はルート配下の残存プロセスも清掃するため、コールバックで長時間動く常駐処理を起動しない。SDK は引数照合、版の解析、コールバック、終了の順に処理する。単一起動ロック、UI、DB オープンより前に呼ぶ。C# のアンインストールに関するコメントと実際の制限時間は異なる。[util.rs L19–62](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/util.rs#L19-L62) · [install.rs L244–255](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L244-L255) · [apply_windows_impl.rs L162–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L162-L172) · [apply_windows_impl.rs L184–189](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L184-L189) · [uninstall.rs L18–28](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/uninstall.rs#L18-L28) · [VelopackApp.cs L153–222](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L153-L222) · [VelopackApp.cs L227–286](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L227-L286)

### アンインストールの登録と削除順

`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\<id>` に DisplayName、DisplayVersion、DisplayIcon、InstallDate、InstallLocation、Publisher、EstimatedSize、Language、NoModify、NoRepair を記録する。削除コマンドは引用符で囲んだ Update のパスに `--uninstall`、サイレント時はさらに `--silent` を付ける。プレビュー版の EXE と MSI は更新時にプレリリースとビルドメタデータを含む SemVer を保持する。ID が変われば旧登録の削除を試み、MSI に独自の登録があれば該当する表示版だけを更新する。[registry.rs L7–108](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/registry.rs#L7-L108)

`Update.exe uninstall` または互換別名 → 位置特定 → MSI なら拒否して msiexec を案内 → プロセス停止 → 削除フック → ルート関連のショートカット削除 → ルートと `%TEMP%\velopack_<id>` の清掃 → 登録削除 → 進捗表示終了 → 必要なら自己削除用の遅延プロセス起動。プレビュー版は cmd からループバック宛て ping で約3秒待つ。標準入出力とエラーはヌルデバイスへ向け、コンソール入力への依存を避ける。複数箇所で失敗を記録するだけか無視するため、成功しても残存ファイルがあり得る。[update.rs L313–318](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L313-L318) · [uninstall.rs L6–52](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/uninstall.rs#L6-L52) · [self_delete.rs L8–30](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/self_delete.rs#L8-L30)

アプリのデータはインストールルートの外に置く。flup ではマニフェスト上の所有権、パス、再解析ポイントを個別に確認し、ルート外の信頼済み補助プロセスがハンドルを待って自己削除を行う。動的なパスをコマンドインタープリターへ埋め込まない。
