# 03 · HTTP 要求から2回のディレクトリ名変更まで

[概要](README.md) · [Windows へのインストール](02-windows.md) · [flup の設計案](04-design.md)

対象はプレビュー版 1.3.39-g8d2844f。ここでは .NET SDK と Windows ネイティブの Update.exe を追う。独自に更新を判断する Rust SDK との差は第6節、パッケージ形式は[第1章](01-pack.md)を参照。

## 1. 三つのバージョンを区別する

| 記号 | 読み取り元 | 用途 |
|---|---|---|
| I | インストール先の sq.version | 実行中のインストール版と更新の要否 |
| L | packages 内で解析できる最新の Full | 差分の基準、要求の localVersion、再起動待ちの判定 |
| T | 現在のフィードの最新 Full | 今回の目標版 |

I=1.0.0、L=1.0.2、T=1.0.3 なら、1.0.0 を実行中でも取得済みの 1.0.2 から 1.0.3 への差分だけを検討できる。キャッシュを削除すると I は変わらず L が消え、Full が必要になる。`UpdatePendingRestart` は L>I で判定するため、ダウングレードや同版でのチャネル変更には自動適用を期待できない。[UpdateManager.cs L36–49](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L36-L49) · [VelopackLocator.cs L139–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocator.cs#L139-L172) · [UpdateManager.cs L140–213](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L140-L213)

新設の `CurrentReleaseNotesMarkdown` と `CurrentReleaseNotesHtml` は I の sq.version を読む。L や T が先行していてもオフラインで現行版の説明を表示できる。説明がなければ空の場合もある。Rust の対応メソッドは `get_current_release_notes_markdown/html`。[C# プロパティ](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L49-L62) · [マニフェストの読み取り](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L85-L126) · [Rust メソッド](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L263-L275)

## 2. 更新確認とパッケージの選択

```text
UpdateManager(urlOrPath, options)
  → CreateSimpleSource(urlOrPath)
  → CheckForUpdatesAsync()
  → Source.GetReleaseFeed(log, appId, channel, stagedUserId, latestLocalFull)
  → 最新 Full を選択
  → CreateDeltaUpdateStrategy(...) または Full を直接指定
  → UpdateInfo(TargetFullRelease, IsDowngrade, BaseRelease?, DeltasToTarget)
```

- URL は SimpleWebSource、ファイルパスは SimpleFileSource。チャネルは ExplicitChannel、インストール済みマニフェスト、OS 短縮名の優先順。ダウングレード許可は既定で false、パッチ上限は10。[UpdateManager.cs L73–125](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L73-L125) · [UpdateManager.cs L547–557](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L547-L557)
- 静的 HTTP 配布では `releases.{channel}.json` に分かる範囲で arch、os、rid を付ける。L があるときだけ id と localVersion を加える。引数 stagedUserId はクエリに含めない。FileName は HTTP URL またはベース URL からの相対パスを取る。旧 RELEASES に言及するコメントより実際の呼び出しを参照する。[SimpleWebSource.cs L39–87](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Sources/SimpleWebSource.cs#L39-L87) · [CoreUtil.cs L11–25](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/CoreUtil.cs#L11-L25)
- ローカルは `*.nupkg` を走査し、個別の解析失敗は警告してバージョン降順で最初の Full を採用する。ここでは配布元の情報と照合しない。`.betaId` は段階配信用に保存する ID。[VelopackLocator.cs L139–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocator.cs#L139-L172) · [VelopackLocator.cs L189–208](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocator.cs#L189-L208)

| 入力 | .NET の結果 |
|---|---|
| Full なし、Delta のみの場合も含む | 更新なし |
| T>I | 差分方針を決定 |
| T<I でダウングレード許可 | ダウングレードとして Full を選択 |
| ダウングレード許可、既定以外のチャネルへ変更、CompareByVersion で同版 | 同じくダウングレード経路で Full |
| その他 | 更新なし |

[UpdateManager.cs L140–182](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L140-L182)は Type と Version で最新を選ぶ。PackageId やアーキテクチャでの再分類は前提にできない。静的サイトは製品とアーキテクチャ別にディレクトリを作り、チャネルごとにフィードを分ける。`ExplicitChannel` は要求先を選び、以後の既定チャネルは導入後のマニフェストで決まる。

**差分候補**には L と T の版の Delta が必要だ。`L < Delta.Version ≤ T` をすべて集め、取得時に個数と総量で再判断する。バージョン順でも起点のダイジェストがなく、終点だけでは連続性を証明できない。L=1.0.0 で 1.0.3 の Delta しか残っていなければ 1.0.1/1.0.2 の変更が欠け得る。patch の成功だけではファイル集合の正しさは分からない。[UpdateManager.cs L188–213](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L188-L213) · [UpdateManager.cs L270–298](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L270-L298) · [UpdateManager.cs L379–391](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L379-L391)

## 3. DownloadUpdatesAsync の副作用

1. UpdateInfo と Target を検証し、P 配下の排他ロックを取る。`completeFile` と `completeFile + ".partial"` を組み立てる。完成ファイルが存在すると後続の try/finally に入る前に戻り、**配布元ハッシュとの再照合を省く**。[UpdateManager.cs L248–272](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L248-L272)
2. Base があり Delta が1個以上でも `count > limit` または `sum(size) > Full.Size` なら Full にする。等値なら許可する。既定は最大10個、負数で無効化できる。[UpdateManager.cs L270–292](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L270-L292)
3. Delta を目標版順にし、既定で最大4区分を並行取得して個別に検証する。進捗の最初の70%は各パッチを同じ重みで集計するのでバイト比とは異なる。旧 Update.exe の `patch --old <L> --output <partial> [--root <R>] --delta <d1> --delta <d2> ...` を呼ぶ。5分で強制終了し、タイムアウトまたは非ゼロ終了で例外を投げる。通常は Full に戻るが単体テスト環境は例外扱いになる。[UpdateManager.cs L379–452](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L379-L452) · [EnumerableExtensions.cs L135–150](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/EnumerableExtensions.cs#L135-L150) · [update.rs L229–259](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L229-L259)
4. Full は残存 partial を消し、取得、長さと SHA256（なければ SHA1）の検証後に完成名へ移す。差分では各 Delta を検証し、再構築成功後すぐに移す。**配布 ZIP のダイジェストはローカルで再圧縮した結果にそのまま使えない。**[同一入力の二つの復元経路](06-lab.md)を参照。[UpdateManager.cs L276–300](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L276-L300) · [UpdateManager.cs L494–520](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L494-L520)
5. Windows の finally ではキャンセルされていなければ完成パッケージから新しい更新プログラムを取り出し UpdateExePath に上書きする。失敗は記録する。その後 CleanPackagesExcept で他の nupkg と partial の削除を試みる。取得失敗時にも清掃に入ることがある。再起動待ちの時点でルートの更新プログラムは新版、current は旧版、旧 Full は削除済みという状態もあり得る。[UpdateManager.cs L301–327](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L301-L327) · [UpdateManager.cs L457–488](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L457-L488)

旧 Update が新 Delta を読めなければ patch は完了しない。新 Update は旧 SDK の apply 引数と旧 sq.version を読める必要がある。両プロトコルを同時に変更するなら移行版または明示的な Full 経路が必要だ。

**ローカルパスの統一。** FileName が `releases/1.0.1/Probe-full.nupkg` なら、プレビュー版 .NET は取得と apply の両方で GetLocalPackagePath から `P\Probe-full.nupkg` を得る。Rust も Full、基準、Delta、apply を local_package_path に統一した。Windows では最終要素の無効文字を下線に置き換える。別ディレクトリの同名オブジェクトが衝突し得るため、flup では内容のダイジェストをキャッシュキーに推奨する。[C# パス](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocatorExtensions.cs#L15-L18) · [ファイル名取得](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/PathUtil.cs#L65-L83) · [Rust パス](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L700-L705) · [OS 別文字規則](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/misc.rs#L122-L154)

## 4. 切り替え時点を決める処理

| 動作 | コード経路 | 呼び出し元の責任 |
|---|---|---|
| 次回起動時に自動適用 | VelopackApp.Run は既定で autoApply=true。L>I で RESTART なしなら apply を要求して終了 | UI が一瞬表示される前に Run を呼ぶ |
| 直ちに再起動 | ApplyUpdatesAndRestart | SDK が更新プログラム起動後すぐ終了するので先に保存 |
| 直ちに終了 | ApplyUpdatesAndExit | silent=true で再起動なし。依存物不足時のサイレント処理を確認 |
| 通常終了を待つ | WaitExitThenApplyUpdates | 待機側だけを起動しアプリが自ら終了する。待機は有限 |

[VelopackApp.cs L31–38](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L31-L38) · [VelopackApp.cs L227–286](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L227-L286) · [UpdateManager.cs L337–369](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L337-L369)

I=1.0.0、T=1.0.1 の例。パスは記号で示す。SDK が実際の引数リストを作る。

```text
R\Update.exe apply --package "P\FlupProbe-1.0.1-full.nupkg"
    --waitPid 1234 --rootDir "R" --packageDir "P" -- "report 01.txt"
```

再起動しない場合は `--norestart` を渡す。サイレント指定はサブコマンドより前にも置ける。SDK はファイルがある場合だけ package 引数を加える。ネイティブ側がこれを受け取らないと P の最新 Full を探す。指定したファイルが引数構築前に消えれば、別候補の検索に進み得る。[UpdateExe.cs L54–103](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateExe.cs#L54-L103) · [apply.rs L24–69](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply.rs#L24-L69)

起動時に SDK は FIRSTRUN と RESTART を読んで消し、子孫への伝播を防ぐ。自動適用は終了を伴わないコールバックの前に判定する。起動を続けるときはインストール版とローカル最新版の Full を残し旧パッケージを清掃する。**自動適用が見るのはローカルだけ**で、ネットワーク確認はアプリ側から呼ぶ。[VelopackApp.cs L227–286](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L227-L286)

## 5. Windows の apply の順序と障害が起こり得る時点

```mermaid
sequenceDiagram
  participant A as アプリ
  participant U as Update.exe
  participant P as packages
  participant C as current
  A->>U: apply + waitPid
  A-->>U: 終了または待機完了
  U->>P: Full を探し新マニフェストを読む
  U->>U: 書き込み権限と昇格、ロック取得、依存確認
  U->>P: temp_new へ展開
  U->>C: obsolete フック、残存プロセス停止
  U->>C: rename current → temp_old
  Note over P,C: この時点では current が存在しない
  U->>P: rename temp_new → current
  alt 置換成功
    U->>C: アンインストール登録、updated フック
    U->>P: 旧ディレクトリ削除、リンク修正、保守ツール同期
  else 2回目の改名失敗
    U->>P: temp_old を current に戻す
    Note over U,P: 復元失敗でもバックアップを残しエラーを返す
  end
  opt 再起動
    U->>A: 返された Locator で起動
  end
```

1. `operation_wait` は指定 PID または親プロセスを最長60秒待ち、Err は記録して続行する。Windows の WaitTimeout は戻り値の一つで呼び出し側は中止条件にしていない。待機上限で必ず更新を中止するとは限らない。[util_common.rs L14–26](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_common.rs#L14-L26) · [process_win.rs L466–498](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/process_win.rs#L466-L498)
2. 旧 Locator から始め、新パッケージとマニフェストを読む。失敗時は起動ループを防ぐため問題のパッケージの削除を試みる。旧パスと新マニフェストで新 Locator を作る。ルートに書けず未昇格なら `apply --norestart --package ... --rootDir ... --packageDir ...` で昇格した子を起動し、親は最大10分待つ。再起動は元のプロセスが元の設定で行う。親がロックを持ったまま子を待たないよう、ロック取得は昇格判定後に行う。[apply_windows_impl.rs L58–136](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L58-L136)
3. 新しい依存物を確認する。P にランダムな一時名を二つ用意し、temp_new に展開する。失敗時はパッケージの削除を試みる。obsolete フック後にルート配下のプロセスを止める。PID を列挙し自身を除き、実行イメージのパスがルート内か判定する。外部からファイルハンドルを持つ全プロセスまでは対象にできない。[apply_windows_impl.rs L130–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L130-L172) · [util_windows.rs L35–101](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_windows.rs#L35-L101)
4. current を temp_old へ改名して退避し、失敗時は最大10回再試行する。次に temp_new を current に変え、最大30回再試行する。最終的に失敗すれば temp_old を current に戻し、最大10回再試行する。各間隔は1秒。`retry_io_ex` は最初の実行後に再試行ループに入る。[util_common.rs L28–52](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_common.rs#L28-L52) · [apply_windows_impl.rs L33–56](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L33-L56)
5. ポータブル版以外でアンインストール登録を更新する。updated フックは新 Locator を使う。Shell が改名済み旧ディレクトリを追跡する影響を抑えるため、一時領域を先に削除してリンクを直す。Update.exe が別の場所なら既定ルートへコピーし、パッケージにある Stub を抽出する。現更新プログラムのパス取得失敗は警告して成功を返し、切り替えを戻さない。[apply_windows_impl.rs L174–245](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L174-L245)
6. 再起動指定時は成功なら新 Locator、失敗またはパッケージ不在なら旧 Locator で起動を試す。どちらも RESTART を付ける。成功はプロセス作成まででアプリの正常動作は未確認だ。[apply.rs L35–70](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply.rs#L35-L70) · [util_windows.rs L104–118](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_windows.rs#L104-L118)

| 障害 | ディスクの状態 | 1.3.39-g8d2844f の処理 |
|---|---|---|
| オープン、解析、展開失敗 | current は旧版 | 該当分岐でパッケージ削除を試み、外側で再起動可能 |
| 最初の改名失敗 | 通常は旧 current が残る | 再試行後にエラー、一時領域清掃 |
| 2回目失敗、復元成功 | current に旧版が戻る | 更新エラー、新ツリー清掃、指定により旧版の起動を試行 |
| 2回目と復元が失敗 | 旧版は temp_old、current が欠け得る | 退避先を記録し新ツリーを清掃、旧ツリーを修復用に維持。旧 Locator の起動も失敗し得る |
| 2回の間でプロセス強制終了 | current 不在、一時ツリーが残り得る | 末尾の清掃は動かず、使用すべきツリーを示す永続的な手順ログもない |
| 2回目成功、新アプリ起動失敗 | 新 current が有効 | 旧ツリーは削除済みの可能性があり、正常性に基づく自動復元はない |
| レジストリやリンクの更新失敗 | 新 current が有効な場合もある | 警告して続ける箇所があり、ディスクと Shell が一時的にずれ得る |

[apply_windows_impl.rs L22–56](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L22-L56) · [apply_windows_impl.rs L248–251](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L248-L251)の `remove_temp_dirs(action.is_ok(), ...)` は成功時のみ旧バックアップを削除する。**2回目の改名失敗後に復元を試みる**のは旧版からの重要な修正だ。上流の Windows 単体テスト4件がローカルで成功し、正常切り替え、新ディレクトリ不在、新ディレクトリ内のファイルロック、失敗時のバックアップ保持を確認した。[上流の回帰テスト](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L270-L340)。二つのシステムコール間の強制終了、停電、新アプリの正常性確認は別課題だ。[Setup のルート全体の復元](02-windows.md)とも異なり、全更新に自動ロールバックがあるとは言えない。

## 6. .NET SDK と Rust SDK の実装差

| 項目 | .NET | Rust |
|---|---|---|
| 目標選択 | LINQ で最新 Full | semver を順次解析し RemoteIsEmpty と NoUpdateAvailable を区別 |
| Delta 上限 | 取得時に個数とサイズを比較 | 設定と0を10にする初期化はあるが、この版の取得経路は空でない差分列を直接試し、同じ二つの判定は見当たらない |
| 取得 | 分割して並行取得 | 順次取得、検証、改名後に patch 引数へ追加 |
| 清掃 | finally で実行 | 旧パスを先に収集し完了後に清掃 |
| アプリ統合 | VelopackApp.Run | App の起動処理でも自動適用と再起動フラグに対応 |

Rust は 0～70% を各 Delta に配分し、個別進捗をその範囲に換算する。patch 成功後は100%を通知する。転送スレッドの終了を待たないため、先行イベントが遅れて届くことがある。UI では操作と段階で遅延通知を除外できる。[進捗範囲](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L509-L550) · [転送スレッド](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L722-L744)

[manager.rs L208–227](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L208-L227) · [manager.rs L305–408](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L305-L408) · [manager.rs L417–551](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L417-L551) · [app.rs L125–203](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/app.rs#L125-L203)を比較すると、flup では判断処理を一か所にまとめ、SDK は固定プロトコルのラッパーに絞るのがよい。同じフィードから言語ごとに異なる取得計画が生じるのを避けられる。
