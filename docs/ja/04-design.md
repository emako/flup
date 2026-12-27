# 04 · flup の Windows インストーラー設計案

[概要](README.md) · [上流の更新実装](03-update.md) · [実行と復旧](05-runtime.md) · [実験](06-lab.md)

本章と次章は初版の仕様レビュー用の提案だ。以下の形式は上流独自の仕様とは別に設計した。開始時点でワークスペースは空で、言語、ABI、対象 OS、旧パッケージ互換性の制約も未定だった。実装に向けて変更可能な既定値を置く。

## 1. 設計上の選択とコスト

| 選択 | 理由 | コストと見直し条件 |
|---|---|---|
| Windows 10/11、ローカル NTFS、現在のユーザー | 通常はアプリと同じ権限で書き込める | Program Files、ドメイン管理、共有導入には別のマシン単位の設計が必要 |
| x64 から検証し、配布物をアーキテクチャ別に分離 | Windows 1台で一連の動作を確認できる | ARM64 はネイティブツール、検出、署名、実機検証を用意して別配布 |
| 独自 ZIP、マニフェスト、フィード | NuGet、旧 Squirrel、他 OS の過去の仕様を扱わずに済む | Velopack の更新元は直接利用できず、移行にアダプターが必要 |
| ルートの Launcher と不変の版別ディレクトリ | 使用中のバイナリを改名、上書きせず、復旧入口を外に保つ | 実体パスは変わり得る。Shell、プロトコル、自動起動は Launcher に統一 |
| 初版は Full、差分は転送量削減の手段 | 識別、配布元の信頼性、障害復旧を先に解決 | 転送量が多い。実際の版の履歴から差分の効果を測って導入 |
| ネイティブ保守プログラムと薄い SDK | 導入、修復時にアプリの .NET、WebView、Electron が動く前提を避ける | 小さく安定した起動 ABI と署名配布手順の維持が必要 |
| 明示的な正常性確認 | CreateProcess 成功だけでは画面表示やデータ利用を確認できない | アプリに起動プロトコルを組み込む。未対応なら手動確認のみ |

**実装の候補。** ネイティブ部分は Rust と windows クレート、ビルダーは同じ Rust ワークスペースか .NET CLI、最初の SDK 例は C# とする。アプリ言語は限定しない。新規環境で単独起動し同じプロトコルを守れるなら、チームの経験に応じ C++ や .NET NativeAOT に置換できる。常駐サービス、ドライバー、定期タスク、グローバル PATH の変更は不要だ。

## 2. プロセスの境界とリポジトリの構成

```mermaid
flowchart LR
  subgraph Build[配布側]
    App[発行ディレクトリ] --> Pack[flup pack]
    Pack --> F[署名付きファイル一覧と Full]
    F --> S[単一の Setup.exe]
    F --> Pub[flup publish]
    Pub --> Store[静的 HTTPS 配布元]
  end
  subgraph User[ユーザー側]
    S --> E[保守エンジン]
    L[固定 Launcher] --> A[確認済みアプリ]
    A --> SDK[薄い SDK]
    SDK --> W[保守プロセス]
    W --> E
    Store --> W
    E --> V[独立した版別ツリー]
    E --> R[二つの状態スロットと導入情報]
    L --> R
    E --> H[ショートカットとアンインストール登録]
    H --> L
  end
```

| モジュール | 公開する機能 | 責務の制約 |
|---|---|---|
| format | 上限付きデコード、識別、パス、ハッシュ、Setup ヘッダー、版比較 | 通信、起動、レジストリ書き込みなし |
| trust | VerifyManifest、VerifyFeed、VerifyPe が外部から偽造できない検証済みオブジェクトを返す | JSON 解析だけで検証済みにしない |
| pack | 発行先 → PE 署名 → マニフェスト → Full → Setup → 公開計画 | 他製品や別 CPU の基準を探さず、クライアント状態を読まない |
| source | GetFeed、FetchObject、ストリームと進捗 | 保存先や起動コマンドを決めない |
| planner | 検証済みフィード、ローカル状態、方針から目標、取得計画、拒否理由を返す | 表形式でテストできる純粋関数。ディスク変更なし |
| storage | 専用作業ツリー、個別検証、確定、二つのスロットの読み書き、保持対象に基づく GC | ディレクトリ名の最新版を確定版と見なさない |
| engine | install、stage、apply、repair、uninstall を直列実行 | 検証済み製品参照とオブジェクトのダイジェストだけ受理 |
| win32 | Known Folder、ハンドル、NTFS、プロセス、COM、レジストリ、署名 | Win32 エラー値をそのまま engine に渡す |
| setup / worker | 埋め込みインストールと独立保守に同じ engine をリンク | UI はイベント購読と明示的な選択の送信に限定 |
| launcher | 固定 ABI、状態読込、入口検証、中断検出、復旧または起動 | 通常起動はオフラインで完結。取得、Delta、複雑な UI を含めない |
| sdk | 起動時の通信、進捗購読、終了調整、更新要求 | 版の参照変更やアプリの展開をしない |

**ダイアログ。** Rust なら[Velopack の xdialog 4.1.2 の選択方法](02-windows.md)を推奨する。Setup と Worker のメインスレッドが XDialogBuilder を実行し、処理スレッドはメッセージ、確認、進捗、閉じる要求だけを送る。Auto は Windows 10/11 で Direct2D と DirectWrite による Fluent 描画を優先し、ソフトウェア描画も許す。ループ、ウィンドウ、初回フレームの作成失敗時に Win32 TaskDialog へ移る。サイレントでは空の進捗処理を使う。確認画面を作れない場合は明確な状態を返し、上書きや削除の同意と見なさない。ソフトウェア描画、初回失敗後のセッション切り替え、キャンセル、サイレントで UI が出ないことをテストする。

最小依存関係は `setup/worker → engine → planner/storage/source/win32 → format`。Launcher は状態読み取り、最小限の検証、プロセス操作だけをリンクする。バイナリを別々にビルド、テストし、特に旧 Launcher が新 Worker の起動記録を読めるか確認する。

## 3. 識別情報とディレクトリ

- productId は小文字 ASCII の `[a-z][a-z0-9-]{0,62}` とし、タイトルや exe 名から導出せず Windows の予約デバイス名を拒否する。publisherId も同様とし信頼の基点に結び付ける。導入、更新、修復、削除には現在の SID、publisherId、productId、instanceId（既定 `main`）の組を使う。
- channel と arch は配布物の選択に使う。同一インスタンスのチャネル変更は原則要確認。テスト版の併設は別 instanceId にし、場所、ロック、AUMID、削除キー、データを分ける。初版では CPU 変更は明示移行とする。SemVer 2.0 でプレリリースも表示し、文字列順にしない。同順位で内容が違えば無断上書きを拒み、再発行時は版を上げる。
- ローカル状態の generation、配布連番 sequence、表示版 version、内容の SHA-256 を区別する。ロールバックでも generation を増やし、信頼済み sequence は下げない。内容参照には小文字16進64桁をすべて使う。図では短縮する。

```text
LocalAppData\Flup\
  locks\<installKey>.lock                    ルート外の排他ハンドル。削除時も残す
  cleanup\<transactionId>\                   一時清掃ツールとアンインストール受付記録
  apps\<publisherId>\<productId>\<instanceId>\
    Launcher.exe                             製品アイコン付きの固定入口
    installation.json                        初期 ID、ルート版、インスタンス情報
    state\state.0   state\state.1             世代付きの選択記録2件
    state\trust\...                           受理済み配布連番と信頼ポリシー版
    state\transactions\<tx>.json              進捗、修復情報。単独では起動を許可しない
    state\shell.json                          作成したリンク、値、ユーザーによる削除
    state\quarantine\...                      失敗した版と再試行方針
    engines\<engineDigest>\Worker.exe         版別のツール
    versions\<manifestDigest>\
      manifest.json   manifest.p7s
      app\Probe.exe   app\...                読み取り専用。実行中の書き込み禁止
    stage\<tx>\...                            versions と同一ボリューム。未完成時の起動禁止
    cache\<objectDigest>.partial              キャッシュ専用
    cache\<objectDigest>.full
    logs\...
LocalAppData\<publisherId>\<productId>\<instanceId>\Data\   独立して管理するアプリデータ
```

installKey は各値に長さを前置した4要素の SHA-256 でよい。Known Folder と検証したローカル ID から全パスを決め、状態には ID とダイジェストだけを保存する。配布元の絶対パスは使わない。ディレクトリ項目とダイジェストが一致するときだけ再利用する。同じダイジェストの破損ツリーを修復する際は旧プロセスを止め、破損先を隔離し新コピーを確定する。隔離できなければ現状を保ち使用中と報告する。実行中のツリーは上書きしない。

## 4. 配布物と配信プロトコル v1

### 4.1 Full

通常の ZIP に Store または Deflate、厳密な UTF-8 パスを使う。初版を ZIP32 に限る場合は上限超過を CI でエラーにし、切り詰めない。管理項目は `manifest.json`、`manifest.p7s`、`app/**`、`engine/Worker.exe` のみ。Launcher は Setup が提供し、アプリ更新では上書きしない。Worker は Full から検証して engines に分離する。以下の山括弧は仮の値で、そのまま署名発行できない。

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

- files は全実行時ファイルを正規化 UTF-8 パスのバイト昇順に並べる。自己参照を避け署名とマニフェスト自身は除く。entry は表内かつ app 配下の通常 PE に限る。Worker の配置は固定し実 PE と配布先の CPU を照合する。build とサイズは例示値だ。
- manifestDigest は manifest.json 原本の SHA-256。Full の objectDigest は別に算出する。展開時に署名済み一覧と照合し、過不足、サイズ相違、パス衝突を拒否する。実行時は app、外置き Worker、版別ディレクトリの元マニフェストと署名まで検証する。
- UTF-8、BOM なし、重複キー禁止、整数範囲制限とし、不正な列挙値や未知の必須機能は拒否する。**元のバイト列に署名する。** 検証前に再シリアル化しない。フィールド順、時刻の取得元、ZIP 項目順、圧縮設定を固定する。署名タイムスタンプで結果が変わり得るので配布した原本を保存する。

### 4.2 単一ファイルの Setup

PE に専用の `.flup` セクションを確保する。リソース変更後にセクションを特定し、Full を追記して記録を埋め、最後に外側全体へ署名する。末尾から ZIP 境界を推測しない。Velopack のヘッダーとは非互換だ。

| オフセット | 幅 | リトルエンディアンの定義 |
|---|---:|---|
| 0 | 8 | ASCII `FLUPPKG1` |
| 8 | 2 | headerVersion = 1 |
| 10 | 2 | headerSize = 96 |
| 12 | 4 | flags = 0、未知ビットは拒否 |
| 16 | 8 | payloadOffset、絶対ファイル位置、u64 |
| 24 | 8 | payloadLength、u64 |
| 32 | 32 | Full の SHA-256 生バイト |
| 64 | 32 | manifest.json の SHA-256 生バイト |

PE 署名とセクション表の範囲 → 唯一の正規 .flup → ヘッダー版、長さ、予約ビット → ペイロードが PE 生データ後かつ証明書表と重複しないこと → `offset ≤ fileSize && length > 0 && length ≤ fileSize - offset` → 範囲限定のストリームハッシュ → マニフェスト署名と製品一致 → 個別展開の順で読む。PE と内容の署名は別々に検証する。ヘッダーのダイジェストだけでは出所を認証できない。署名前はテンプレートに旧署名がないこと、署名後は記録、独立 Full との一致、PE 発行者を確認する。証明書とパディングは ZIP から外す。

### 4.3 フィードと公開手順

publisher/product/channel/arch ごとに `/acme/probe/stable/x64/feed.json` のような HTTPS 入口を用意する。CDN で新旧キャッシュが混在しないよう `{"payload":"<base64>","cms":"<base64>"}` で署名と内容を一緒に返す。デコード後の署名対象を示す。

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

| 工程 | 条件と失敗時の扱い |
|---|---|
| ビルド | 製品、CPU、チャネルを固定し入口と Worker を検証。全 PE の最終変更後に署名し、マニフェストを生成、署名して Setup と CDN 共通の Full を1回作る |
| 事前確認 | 空の場所で読み直し、署名、ダイジェスト、全差分の生成と再適用、目標ファイル集合を確認。必要なら VM に実際に導入 |
| アップロード | クライアントが `/objects/sha256/<digest>` を組み立てる。可変別名での上書きを禁じ、オブジェクトを先に配置し再読込で確認 |
| 公開 | 前の ETag で署名済みフィードを条件付き置換。競合時は再取得、再計算、再署名。フィードは短期、内容は長期キャッシュ。未提供オブジェクトを参照しない |
| 段階配信 | ローカルのランダムな導入 ID と目標ダイジェストから安定した 0～9999 の値を得て basis points と比較。既定で ID は送らない。撤回は大きい sequence で署名し、不具合版の導入済み端末には上位修正版を優先 |
| 保持 | 有効なフィード、段階配信、直近の復元点、オフライン期間から GC の保持対象を求め、猶予期間後に削除。目標 Full は常に選択可能にする |

### 4.4 信頼モデル

通信経路、ミラー、キャッシュでの差し替え、誤配布、古い応答、破損、パス逸脱を想定する。同じユーザーを完全に制御するプロセスは Launcher、ロック、状態を変更できる。ユーザーが書ける場所を高権限導入の供給元にしない。

1. 初回は信頼できる経路で入手した署名済み Setup を使う。クライアントに配布方針、許可した公開鍵 ID、配布元 URL を組み込む。PE は[WinVerifyTrust](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-winverifytrust)の戻り値0だけを受理し、発行者の方針にも照合する。丸ごと置換されたランチャーには自己検査だけでは対処できない。
2. マニフェストとフィードは用途別に CMS 分離署名を使う。[CryptVerifyDetachedMessageSignature](https://learn.microsoft.com/en-us/windows/win32/api/wincrypt/nf-wincrypt-cryptverifydetachedmessagesignature)等で原文を検証し、証明書、公開鍵、用途、アルゴリズム、製品範囲を確認する。同梱された任意の署名者を信頼しない。オンライン失効確認、タイムスタンプ、オフライン許容範囲を定める。新版が確認不能なら現行の確認済み版を保つ。
3. 署名、種別、schema、ID、CPU、有効期限、保存済み sequence を検証する。同番号は同じ payload ダイジェストに限る。フィード別の最大番号を永続化してから計画を実行し、破損時は0扱いせず信頼記録を復旧する。再取得、手動切り替え、ロールバック時にも認可を再確認する。期限切れでは新計画を拒否し既存版のオフライン起動は許す。
4. 現用と予備の公開鍵を初版前に登録し、ルート鍵はオフライン保管する。両方を信頼する移行版を配り普及を確認後に署名を切り替える。安全に方針を更新できない端末は新しい署名済み Setup で修復する。厳格な用途には[TUF 仕様](https://theupdateframework.github.io/specification/latest/)のメタデータ、しきい値、鍵更新方式を全面採用する。単一フィード案は TUF の保証全体を提供しない。
5. 配布元は登録済み HTTPS と管理下の転送先だけを許し、キャッシュも再検証する。初回起動前に他の読み込み可能なコードがないか確認する。フックは通常権限で動かし、任意の導入スクリプトや昇格コマンドは受け付けない。

## 5. 入力制限と Windows パス

pack とクライアントで同じ検証器を使う。[Windows ファイル命名規則](https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file)と[再解析ポイント](https://learn.microsoft.com/en-us/windows/win32/fileio/reparse-points)を参照。

- `/` 区切りの相対 UTF-8 パスのみ受理する。ドライブ名、ルート、UNC、デバイス名前空間、バックスラッシュ、コロン、空要素、ドット要素、末尾の空白や点、制御文字、拡張子付きも含む予約名を拒否する。初版は NFC 必須。大文字小文字を無視した重複、ファイルとディレクトリの接頭辞衝突、ZIP 重複、ルート予約名を調べ、新規作成専用で開く。
- 新しい専用ディレクトリに展開し、リンク、デバイスファイル、再解析ポイントを拒否する。各階層の実ディレクトリを開き、最終ハンドルが選択したルートとボリューム内にあるか再確認する。文字列の前方一致だけに頼らず検査後の差し替えを防ぐ。ZIP 項目から Launcher や state への直接書き込みを禁止する。
- 暫定上限はフィード 4 MiB、マニフェスト 8 MiB、50,000ファイル、単体 2 GiB、展開後合計 8 GiB。ZIP32 の制約も守る。ストリーム展開中にバイト数を数え宣言値や総量超過で停止し、CRC とダイジェストを確認する。長さの加算、割り当て、オフセットのオーバーフローも検査する。
- ボリューム別に空きを見積もる。cache と stage が同一なら追加量は残り取得量 + 新ツリー展開量 + パッチ作業の最大量 + ツール複製 + 余裕。旧ツリーを二重計上せず、確認前の回収も見込まない。確認後の書き込み失敗にも備える。
- 長いパスは Setup、展開処理、Worker、Launcher、Shell、アプリを通して検証する。最長想定ルートでビルド時に警告し、切り詰めで対処しない。

## 6. 差分を段階的に導入する案

初版は Full 取得 → 長さとダイジェストの照合 → マニフェスト検証 → 新ツリー作成とする。次に manifestDigest 間の有向辺を導入する。

1. 同製品、同 CPU、同チャネルで上位版へ進む辺だけ許す。確認済み原本のダイジェストを照合し、`copy / replace / patch` を目標パスごとに一度だけ指定する。目標にないファイルは作らない。パッチにアルゴリズム版、元のダイジェスト、出力上限を付け、旧ツリーの上書きとハードリンクを禁じる。
2. 各辺に次の署名済みマニフェストと必要データを付ける。Delta を検証後、次の一覧から中間ツリーを作り個別照合して進む。出力は署名済み目標の管理ファイルだけとし、ツールの終了コードだけで判断しない。
3. 検証済み現行ダイジェストから最大3段で転送量最小の経路を求める。暫定条件は Full の70%未満で空きが十分なこと。実測で調整する。Full 100 MiB、A→B 12、B→C 17、A→C 35 MiB なら通常29、B が検証不能なら35、A がなければ100を選ぶ。
4. 辺の欠落、基準破損、未対応方式、合成失敗では中間ツリーを隔離し、同じ信頼済み目標 Full を最大1回試す。キャンセルなら中止、フィードや目標の信頼検証失敗なら拒否する。削減バイト、CPU 時間、メモリとディスクのピークを分けて記録し維持の価値を判断する。
