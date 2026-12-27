# 06 · Windows で再現できる二つの実験

[概要](README.md) · [上流の形式](01-pack.md) · [上流の更新](03-update.md) · [flup の復旧手順](05-runtime.md)

## 1. Velopack で2バージョンを実際に作る

実験環境は Windows x64、ローカル NTFS、.NET SDK 11.0.100（net8.0 をビルド）、Python 3.12。NuGet の vpk と Velopack はプレビュー版 1.3.39-g8d2844f に固定した。プロジェクトルートから PowerShell で実行する。.NET 8 ターゲットパックを復元できる SDK、Python 3.10 以上、NuGet への接続またはローカルキャッシュが必要だ。

```powershell
.\lab\repro.ps1
```

[スクリプト](../../lab/repro.ps1)は %TEMP% に GUID 付き専用ディレクトリを作り、その場所を出力する。`dotnet tool install ... --tool-path` を使うため vpk のグローバル導入は不要。成果物は検査用に残す。パッケージ作成ツールと同梱の Update.exe **patch** を実行する。生成した Setup の実行、Probe の導入、公開、署名設定、ショートカットや削除登録の操作は行わない。`-Vpk` で同版の tool-path 内の vpk.exe を指定できる。この版の vendor 構成に依存する。

### 実験条件

1. 入口で `Velopack.VelopackApp.Build().Run()` だけを呼ぶ最小アプリを win-x64 のフレームワーク依存型で発行。packId を FlupProbe、起動先を Probe.exe と意図的に変える。
2. 固定シードで生成した262,144バイトの `测试 data.bin` と gone.txt を加えて 1.0.0 を作る。出力とビルド結果を残し、バイナリ先頭1バイトの変更、gone.txt 削除、added.txt 追加後に 1.0.1 を作る。
3. `vpk delta patch` とクライアントの `Update.exe patch` で同じ 1.0.0 Full に同じ Delta を適用する。別々の新規ファイルに出力し、配布用 Full は上書きしない。
4. [検査ツール](../../lab/inspect_vp.py)が releases.win.json から長さと SHA-256 を読み、Setup のヘッダーと埋め込み内容を確認する。各 ZIP をパス別に展開後のダイジェスト、重複、マニフェストのコピー、追加と削除で比較し、圧縮長の差を出力する。この実験の小さな信頼済みサンプル専用で、本番の PE/ZIP 解析には使わない。
5. 独立した nostub で `--noStub --releaseNotes notes.md` を指定して同じ版を作る。Full に `_ExecutionStub.exe` がなく Squirrel.exe が残り、Portable 直下に FlupProbe.exe がなく Update.exe と current/Probe.exe があることを確認する。sq.version の Markdown と HTML にもテストのタイトルが入る。すべて合格した。

### 一度の再実行で得た測定値

| 対象 | 長さ（バイト） | 結果 |
|---|---:|---|
| FlupProbe-1.0.0-full.nupkg | 3,291,011 | フィードの長さと SHA-256 に一致 |
| FlupProbe-1.0.1-full.nupkg | 3,291,013 | フィードと一致、13ファイル |
| FlupProbe-1.0.1-delta.nupkg | 3,778 | フィードと一致 |
| FlupProbe-win-Setup.exe | 11,723,653 | ヘッダー先頭 5,303,968、Full 先頭 8,432,640 |
| rebuilt.nupkg | 3,291,013 | vpk で復元。13項目と今回は ZIP 全体も一致 |
| native.nupkg | 3,290,999 | Update.exe で復元。13項目は一致、ZIP 全体は相違 |

今回の Full 原本の SHA-256 は `e35333b8e0a8daa6d27d1ce5e7359f9cdf709479e91d9ff75d358faf7c16e4f3`、ネイティブ復元結果は `dea8741145aba756183bee02efa5bb8f46be3bd2de510cdb4f10b9f910fd8962`。別の一時ディレクトリでは Full が3,291,014バイトで、復元結果は同じく14バイト短かった。**環境をまたぐテストに長さやハッシュの固定値を使わない。**

#### 14バイトの差はどこにあるか

| 項目 | 原本の圧縮長 | ネイティブ復元後の圧縮長 | 差 |
|---|---:|---:|---:|
| Squirrel.exe | 2,596,718 | 2,596,704 | 14 |

今回は Squirrel.exe の圧縮長だけが変わり、展開内容は完全に一致した。14はこのサンプルの測定値にすぎない。アーカイブの一致とファイルツリーの一致を別々に判定し、目標マニフェストを認証してから再構築ツリーを検証する。

#### その他の観察

- 未署名 Setup は `8,432,640 + 3,291,013 = 11,723,653` で、対象範囲は独立 Full とバイト単位で一致した。署名後にこの等式を前提にしない。
- `测试 data.bin.zsdiff` は52バイト、sq.version.zsdiff は26バイト。Probe.dll などの未変更項目には空の .diff と .shasum があり、added.txt は原本のまま、gone.txt は目標一覧から消えた。ネイティブログにも旧ファイル削除が記録された。変更はランダムデータの1バイトと少量のメタデータだけで、実アプリの比率は推定できない。
- 出力先には Full 2個、Delta 1個、今回の Setup と Portable、assets.win.json、releases.win.json、RELEASES がある。assets は今回の4種類、releases JSON は Full 2個と Delta 1個、旧 RELEASES は Full 2個を列挙した。
- ネイティブ patch が作るのはローカル用 Full まで。ショートカット、レジストリ、昇格、依存物取得、強制終了、アンインストールの説明は[ソース分析](02-windows.md)に基づき、この実験では実行していない。

**プレビュー版の上流テストの確認**

固定コミットの Velopack 作業ツリーで Windows x64 の Rust 1.96.0 を使い、以下を実行した。ディレクトリ置換と退避4件、Setup 引数2件、Rust ファイル名3件、Delta 進捗1件に合格した。単体テストであり、導入済み製品への更新は行っていない。

```powershell
cargo test --locked -p velopack_bins --features windows --lib apply_windows_impl::tests
cargo test --locked -p velopack_bins --features windows --bin setup exe_args
cargo test --locked -p velopack --lib get_safe_filename
cargo test --locked -p velopack --lib scale_progress
```

固定した[xdialog 4.1.2](https://github.com/velopack/xdialog/tree/e7772b0101097112b38e54de378bcdd580d3bca2)クレートのコピーで次の2件にも合格した。最初は自前描画の作成時に障害を入れ、TaskDialog の代替実装で初回要求、後続メッセージ、進捗の経路と、Fluent 明示時の自動切り替え無効を検証する。次は画面外の HWND で Direct2D 描画、リサイズ、描画先の再作成を検証する。GPU のない実機や Windows 7 の外観は未確認だ。

```powershell
cargo test --locked --features "win32-direct,_test-hooks" --test fallback
cargo test --locked --features "win32-direct,_test-hooks" --lib draws_resizes_and_recreates
```

## 2. flup の版選択規則を単独で検証する

```powershell
python .\lab\recovery_test.py
```

[復旧実験](../../lab/recovery_test.py)は標準ライブラリだけを使い、各ケースで一時ディレクトリを作成、終了後に清掃する。子は指定箇所で `os._exit(77)` により即時終了し、親は記録を2回読み、選択結果と再読込時の一貫性を調べる。ファイルは小さなペイロードで表し、Ready は模擬チェックポイントとする。

| 障害箇所 | 件数 | 期待結果 |
|---|---:|---|
| stage 作成、書き込み、確定後 | 3 | 旧版 |
| trial オープン、半分書き込み、フラッシュ後 | 3 | 旧版 |
| 模擬起動、Ready 受信後 | 2 | 旧版 |
| stable オープン、半分書き込み後 | 2 | trial の previous から旧版を復元 |
| stable フラッシュ、Shell 更新段階 | 2 | 新版 |
| 確定後のツリー破損、状態ダイジェスト破損、2回の改名の間 | 3 | 復元、要修復、current 不在をそれぞれ確認 |

実行結果は **15/15 合格**。12件は子の終了で状態書き込みの境界を検証し、3件は通常のファイルシステムの検査だ。最後のケースは最初の改名だけを模擬し、実際の Velopack 導入先には触れていない。

このモデルには本番 Launcher、署名方針、ロック競合、実際の正常性確認 IPC、復元記録の再書き込み、DB 移行、Shell 修復、アンインストールを実装していない。プロセス終了と突然の電源断も異なる。全体の条件は[第5章のテストマトリクス](05-runtime.md)を参照。
