# 01 · 発行済みアプリから Windows インストーラーと更新フィードを作る

[概要](README.md) · [Windows でのインストールとアンインストール](02-windows.md) · [SDK と更新](03-update.md) · [ローカル実験](06-lab.md)

[Velopack 1.3.39-g8d2844f プレビュー版のリリース記録](https://github.com/velopack/velopack/releases/tag/1.3.39-g8d2844f)に従い、ソースとテスト用サンプルをコミット `8d2844f324a69bd848719ef465b1ae12c5060524` に固定した。主に Windows ホスト上の Release ビルドの vpk、Rust 製の Setup と Update、C# SDK を調べた。過去のサンプルは読み取りのみで確認した。プレビュー版で実際に行ったパッケージ作成と上流の回帰テストの範囲は[実験記録](06-lab.md)を参照。

**Full の生成は一度だけだ。** 各処理は前処理と任意の内部署名を終えたアプリディレクトリを共有する。Full はマニフェスト付き ZIP で、Setup はそのまま Full を格納する。Delta は新旧の Full を展開したファイルツリーから作る。Portable と MSI ではそれぞれアプリディレクトリからファイルを配置し直す。この違いで再利用できる成果物とダイジェストが一致すべきファイルが決まる。[ビルド制御](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L111-L192) · [Windows 向け成果物の生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L222-L321) · [差分生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L60-L130)

## 1. ビルドの依存関係と入力の制約

以下はデータの依存関係を示す。Windows では Portable と Full、Setup と Delta をそれぞれ並行処理できるが、必ず並行するとは限らない。MSI は Setup タスクの一部で、インストーラーを無効にすると MSI も省略される。[タスクの実行と合流](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L113-L191) · [MSI の生成条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L252-L282)

```text
発行ディレクトリ + 引数 → 検証、起動ファイル特定 → 一時コピー、補助ファイル追加 → 内部署名
    ├─→ Portable.zip
    ├─→ MSI 用ファイルツリー → WiX → 外部署名
    └─→ Full.nupkg
          ├─→ Setup テンプレート + Full → 外部署名
          └─→ 旧版 Full と比較 → Delta.nupkg
全タスク完了 → 順次出力先へ移動 → assets.<channel>.json → 全 nupkg を走査し更新索引を書き直す
```

1. **発行済みディレクトリを渡す。** `--packId`、`--packVersion`、`--packDir` でアプリ、バージョン、ディレクトリを指定する。NuGet ID、セマンティックバージョン、チャネル、RID、正規表現を検証する。Windows の起動ファイルは `--mainExe` またはパッケージ ID で探し、次に `.exe` を付けて探す。見つかればスラッシュを統一した相対パスで記録する。明示指定時には別途 `.exe` 拡張子も確認する。[CLI 引数](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/PackCommand.cs#L64-L108) · [共通検証](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackOptionsValidator.cs#L9-L22) · [Windows の検証](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackOptionsValidator.cs#L10-L27) · [起動ファイルの検索](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L83-L109) · [Windows の候補パス](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L401-L407)
2. **ビルド履歴を読む。** 既定チャネルは `win`、指定値は小文字化する。出力先直下の `*.nupkg` を列挙し、内部マニフェストのチャネルで分類する。同じチャネルに目標以上のバージョンがあれば確認を求め、承認がなければ失敗する。基準パッケージは同じチャネルで目標未満の最新 Full。選択関数はパッケージ ID や CPU で再絞り込みしない。空の CI 出力先では基準がないため Delta は自動生成されない。[初期化](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L42-L74) · [チャネルの既定値](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/DefaultName.cs#L60-L71) · [走査と基準の選択](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L24-L70) · [Delta の条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L165-L178)
3. **アプリへの組み込みを調べる。** 既定では .NET アセンブリの読み込みを試み、エントリーポイント、次いでモジュールの他のメソッドの IL から `VelopackApp.Run` を探す。他でしか見つからなければ警告、最後まで見つからなければ例外になる。マネージドアセンブリを取得できない場合はそのまま戻ることがある。SDK とツールのバージョン比較も試みる。アプリは実行しないため、起動時に呼び出される保証はない。[検査の入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L47-L54) · [検査と例外](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CompatUtil.cs#L25-L79) · [IL 検索](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CompatUtil.cs#L81-L140)
4. **コピーして書き換える。** Windows では一時ディレクトリへ再帰コピーし、コピー先パスに組み込み除外規則（createdump、vshost、nupkg）と `--exclude` の正規表現を適用する。CLI の既定は PDB で、指定値が既定値を置き換える。`sq.version` を書き、更新プログラムを選ぶ。作業ルート直下で内容に `clickonce` を含む `*.application` を削除し、必要に応じて更新プログラムのアイコンを変更して `Squirrel.exe` として格納する。既定ではテンプレートから `<タイトルまたはID>_ExecutionStub.exe` も作り、メインプログラムのリソースをコピーする。[既定規則](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L31-L34) · [コピー処理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L309-L351) · [CLI の既定値](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/PackCommand.cs#L105-L120) · [Windows の前処理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L56-L122) · [ランチャーのリソース](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L323-L337) · [命名](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L409-L414)
5. **出力を選ぶ。** `--delta` は既定で `BestSpeed`、`None` で無効になる。`--noPortable` と `--noInst` はそれぞれポータブル版とインストーラーを省略する。両方の同時指定は検証で拒否される。Windows ホストでは `--msi` で MSI を追加できる。新設の `--noStub` はルートのランチャーだけを省略し、メインプログラムと更新プログラムは残す。[パッケージ設定](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/PackCommand.cs#L92-L120) · [排他制約](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackOptionsValidator.cs#L19-L22) · [Windows 固有の引数](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/WindowsPackCommand.cs#L98-L111)

**アーキテクチャの決定順に注意する。** 前処理開始時に RID のアーキテクチャが未指定なら、`sq.version` の生成、Update と任意の Stub の選択がメイン PE からの CPU 推定より先になる。Release 版の補助ファイル検索は未指定時に x86 を使う。ルートの nuspec、Setup テンプレート、WiX ネイティブモジュールは推定後に生成または選択する。このため x64 アプリでも x86 更新プログラム、`machineArchitecture` のない `sq.version`、x64 を宣言するルートマニフェストが混在し得る。`--runtime win-x64` を明示すれば全工程で統一できる。[呼び出し順](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L66-L121) · [Update の選択](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/HelperFile.cs#L9-L31) · [Setup と Stub の選択](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/HelperFile.cs#L91-L127) · [ルートマニフェスト生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L286-L304) · [明示指定のテスト](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Pack.Tests/WindowsPackTests.cs#L432-L475) · [PE からの推定](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L388-L399) · [WiX モジュール選択](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/HelperFile.cs#L51-L64)

## 2. 一つのアプリディレクトリから作る配布物

ID が `Acme`、タイトルが `Acme Desk`、起動ファイルが `Client.exe`、バージョンが `2.0.0` の例を示す。nupkg のバージョンは `ToNormalizedString()` で正規化し、Windows の既定チャネルのみチャネル接尾辞を省く。他の3種類は既定でチャネルを含み、バージョンを含まない。[命名規則](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/DefaultName.cs#L5-L71)

| 用途 | 既定チャネル | カスタムチャネルの例 |
|---|---|---|
| 完全更新とインストール用ペイロード | `Acme-2.0.0-full.nupkg` | `Acme-2.0.0-beta-x64-full.nupkg` |
| 差分更新 | `Acme-2.0.0-delta.nupkg` | `Acme-2.0.0-beta-x64-delta.nupkg` |
| 単一ファイルのインストーラー | `Acme-win-Setup.exe` | `Acme-beta-x64-Setup.exe` |
| ポータブル版 | `Acme-win-Portable.zip` | `Acme-beta-x64-Portable.zip` |
| Windows Installer | `Acme-win.msi` | `Acme-beta-x64.msi` |

### Full の内部構成

```text
Acme-2.0.0-full.nupkg
├── Acme.nuspec
├── [Content_Types].xml
├── _rels/.rels
├── setup.ico                         任意
├── splashimage.gif                   任意、入力の拡張子を維持
└── lib/app/
    ├── sq.version                    アプリ側の XML マニフェスト
    ├── Squirrel.exe                  更新プログラムのパッケージ内名称
    ├── Acme Desk_ExecutionStub.exe   既定で生成、--noStub なら省略
    ├── Client.exe
    └── その他のアプリファイルとサブディレクトリ
```

- **識別と起動。** ルートマニフェストの `package/metadata` に `id/title/description/authors/version/channel/mainExe/os/rid` が入る。タイトルと作者の既定値は ID。RID は OS バージョンを省き、必要なら `osMinVersion` と `machineArchitecture` を別記する。`--releaseNotes` 指定時は空でない Markdown とレンダリング後の HTML を CDATA で囲み、`releaseNotes` と `releaseNotesHtml` に格納する。プレビュー版の C# `UpdateManager` は `CurrentReleaseNotesMarkdown` と `CurrentReleaseNotesHtml` でインストール済みバージョンの説明を読める。[XML 生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L198-L263) · [既定値](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L404-L406) · [ローカルマニフェストの読み取り](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L80-L95) · [SDK プロパティ](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L51-L61)
- **Windows 拡張。** 作業ツリー作成前に `runtimeDependencies`、`shortcutLocations`、`shortcutAumid`、`splashProgressColor` を組み立て、空値は省く。ランタイム指定は検証済み依存 ID の一覧で、ショートカットは既定で `Desktop,StartMenuRoot`。アイコンと起動画像は ZIP 直下の独立した項目になる。[拡張項目](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L56-L64) · [依存関係の解析](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L138-L220) · [既定ショートカット](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/WindowsPackCommand.cs#L93-L96) · [リソース名](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L315-L321)
- **アイコンの格納先は2種類ある。** `--icon` の ICO 原本は `setup.ico` として同梱する。Update と Setup の PE リソースには、新しい `IcoReader` がディレクトリとフレームヘッダーを解析し、有効な PNG/DIB フレームを元のバイト列で格納する。範囲外や認識不能のフレームは飛ばし、ディレクトリが途中で切れている場合や有効なフレームがない場合はエラーにする。Stub はメインプログラムからリソースをコピーするので別のアイコンになり得る。[ディレクトリ検証](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/IcoReader.cs#L86-L132) · [フレーム処理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/IcoReader.cs#L143-L198) · [アイコンリソース](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/ResourceEdit.cs#L44-L74) · [Stub の取得元](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L323-L337)
- **アーカイブ。** 拡張子を列挙してコンテンツタイプ表を生成し、`_rels/.rels` の `R1` からルートマニフェストを参照する。C# は接尾辞で最初の nuspec を選び、必要なら最初の `Squirrel.exe` で終わる項目も読む。EasyZip は UTF-8 の項目名、スラッシュ区切り、既定で Optimal 圧縮を使う。通常ファイルの時刻は 1980-01-01 に固定し、ディレクトリ内のファイルは整列するが、サブディレクトリをスタックに積む順序は明示しない。メソッド名に Deterministic があっても、異なる実装や OS 間のバイト一致までは保証されない。[アーカイブ処理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L286-L305) · [コンテンツタイプと関連付け](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L372-L402) · [読み取り](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/NuGet/ZipPackage.cs#L18-L58) · [ZIP 書き込み](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/EasyZip.cs#L88-L205) · [パス処理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/EasyZip.cs#L207-L226)

### Portable と MSI に共通するディレクトリ規約

どちらもアプリを `current/` にコピーし、`Squirrel.exe` をルートの `Update.exe` として配置し、`current/` 内の旧名を削除する。既定ではランチャーをルートへ移し `_ExecutionStub` を外す。例では `Acme Desk.exe` になり、メインプログラムは `current/Client.exe` に残る。Portable は空の `.portable` を作って ZIP 化し、MSI は `.msi-installed` を書いて WiX を呼ぶ。どちらの作業ツリーにも基準用 Full はコピーしない。[ディレクトリ生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L252-L313) · [ランチャー名の回帰テスト](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Pack.Tests/WindowsPackTests.cs#L100-L151)

**ランチャーを省略した場合の起動先。** `--noStub` を使うと Portable は `current/Client.exe` を直接起動する。MSI のショートカット、アンインストール項目のアイコン、完了画面の起動ボタンもこのファイルを指し、ショートカットの作業ディレクトリは `current/` になる。Full 作成前に Stub 生成を省くため、旧更新プログラムが `*_ExecutionStub.exe` を探しても自動生成した Stub は復元されない。既存のルートランチャーを削除する動作や発行先に元からある同接尾辞のファイルを除外する動作はない。[生成の省略](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L98-L115) · [Full と Portable の検証](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Pack.Tests/WindowsPackTests.cs#L154-L201) · [MSI の起動先](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/MsiTemplateData.cs#L28-L37) · [更新時の同期](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L242-L245) · [接尾辞による抽出](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L271-L297) · [MSI の起動先テスト](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Packaging.Tests/MsiTests.cs#L665-L689)

MSI は対象 CPU に合わせて WiX アーキテクチャとネイティブ補助モジュールを選ぶ。製品バージョンは既定で `major.minor.patch.0`、`--msiVersion` で変更できる。アップグレード GUID とコンポーネント生成用シードは、パッケージ ID を含む別々の文字列から導出する。テンプレートは準備済みのツリー全体を CAB に格納して埋め込み、ユーザー単位、マシン単位、選択式のインストールに対応する。`VELOPACK_INSTALLDIR` による場所の変更は実行シーケンスで `NOT Installed` のときだけ適用し、保守と削除には登録済みパスを使う。既定のアンインストール項目は隠し、`msiexec.exe /x [ProductCode]` を呼ぶ項目を別に作る。[WiX パラメーター](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/MsiBuilder.cs#L138-L184) · [コンパイル](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/MsiBuilder.cs#L186-L225) · [インストール範囲](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L2-L24) · [アンインストール登録](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L101-L118) · [ファイルの取得元](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L187-L195) · [ディレクトリ指定条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L149-L177)

**MSI バージョンが同じでも更新できる。** `2.0.0-beta.1` と `2.0.0` は既定でどちらも `2.0.0.0` になる。テンプレートは同一バージョンへの更新を許可し、`InstallValidate` の後、新ファイルを書き込む前に旧製品を削除する。新パッケージが `WIX_UPGRADE_DETECTED` を検出するとチャネル修正後に `--veloapp-updated` を呼ぶ。旧製品の後処理を担うのは旧 MSI のアクションなので、移行時には旧テンプレートも確認する。[更新順](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L18-L24) · [フックと削除条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L258-L286) · [更新フック](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/wix-dll/src/lib.rs#L384-L399)

| この版の MSI を削除する状況 | カスタムアクション |
|---|---|
| メジャーアップグレード（MajorUpgrade）で `UPGRADINGPRODUCTCODE` が設定済み | `current/` の削除を試み、インストール先とユーザー別代替ディレクトリの `packages/` にある取得済み nupkg を削除する。`.betaId` などの他のファイルと `current/` 外のユーザーデータは保持する。アンインストールフックとユーザー側の清掃を省略する。[更新分岐](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/wix-dll/src/lib.rs#L149-L195) · [回帰テスト](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Packaging.Tests/MsiTests.cs#L870-L909) |
| 完全アンインストール | プロセス停止とインストール先の清掃を試みる。ユーザー権限でもショートカット、代替先、一時ディレクトリを清掃する。範囲に応じ HKCU または HKLM の `MSI:<AppId>` を削除する。テンプレートは清掃の失敗を許容する。[アクション設定](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Msi/Templates/MsiTemplate.hbs#L213-L227) · [権限別の処理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/wix-dll/src/lib.rs#L197-L255) |

## 3. Setup のバイナリ構造と署名順

### 3.1 Full の位置を求める

Setup テンプレートのコンパイル時に `#[used]` で48バイトの静的配列を確保する。配列のファイル内先頭位置を `H`、追記前のテンプレートサイズを `P`、Full のバイト長を `N` とする。以下は EXE 先頭からのオフセットで、区間は開始を含み終了を含まない。[Rust の予約領域と読み取り](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L19-L58) · [C# の書き込み](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/SetupBundle.cs#L43-L85)

| バイト区間 | 長さ | 初期値と格納後の意味 |
|---|---:|---|
| `[H, H+8)` | 8 | 全ゼロ → `P`、符号付き64ビット |
| `[H+8, H+16)` | 8 | 全ゼロ → `N`、符号付き64ビット |
| `[H+16, H+48)` | 32 | 固定マジック値を維持 |
| `[P, P+N)` | N | Full の完全なコピー。ZIP リーダーに直接渡す |
| `[P+N, EOF)` | 可変 | ペイロード外。アラインメント用データや署名関連の情報を含み得る |

```text
94 f0 b1 7b 68 93 e0 29  37 eb 34 ef 53 aa e7 d4
2b 54 f5 70 7e f5 d6 f5  78 54 98 3e 5e 94 ed 7d
```

**書き込み。** 対象アーキテクチャの Setup をコピーし、バージョンリソースと任意のアイコンを確定する。追記モードで開き、現在位置を P として N バイトをそのまま追加する。ファイルをメモリマップし、KMP で最初の `16個のゼロバイト + 固定マジック値` を探し、先頭16バイトだけを上書きする。更新日時を変更し、再びマジック値を探して16バイト前と8バイト前の値を読み、両方が非ゼロか確認する。C# のコメントには「64 bytes」とあるが、両実装とも定数は **32バイト**。位置の識別に使い、ペイロードのダイジェスト検証には使わない。[リソースと格納順](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L233-L250) · [マジック値と再読込](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/SetupBundle.cs#L8-L41) · [書き込み後の検査](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/SetupBundle.cs#L43-L118) · [検索アルゴリズム](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/SetupBundle.cs#L183-L209)

**補助プログラムのリソース。** プレビュー版は Rust テンプレートごとにコンパイル時に `OriginalFilename` を書く。Full 内の `Squirrel.exe` も元の名は `Update.exe`。その後パッケージ作成時に Setup のバージョンリソース全体を置換し、Stub にはメインプログラムのリソースをコピーする。最終ファイルの検査では両段階を区別する。x86 と x64 の補助プログラムと WiX DLL は Windows 7 用のインポート互換コードもリンクする。アプリとランタイムの互換性は別途確認が必要だ。[個別リソースのビルド](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/build.rs#L18-L71) · [リソース置換](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/ResourceEdit.cs#L76-L120) · [互換性の範囲](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/win7-shims/src/lib.rs#L1-L17)

**読み取り。** Rust は静的領域を volatile で読み、テンプレートのゼロが定数に最適化されるのを防ぐ。C# の `BitConverter.GetBytes` と Rust の `i64::from_ne_bytes` はネイティブのバイト順に依存し、対象 Windows 環境ではリトルエンディアンになる。両方が正数なら自身をマップし、`[P, P+N)` のみを渡す。署名の証明書テーブルから任意のチャネル上書き値を別に読み、認識できる最後の値を使う。デバッグビルドは `--debug` で独立したパッケージを渡せる。[フィールドの読み取り](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L30-L58) · [通常とデバッグの入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L170-L205) · [チャネル上書き](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L208-L223)

**flup への提案。** リトルエンディアン、形式バージョン、ヘッダー長、ペイロード種別とダイジェストを明記する。追記前のテンプレートだけを検索し、予約領域が一つだけか確認する。再読込で P、N と原本のダイジェストを照合する。アドレス幅の変換前に `0 < P <= fileSize` と `0 < N <= fileSize - P` を検査する。末尾にペイロードがあるという仮定も、オーバーフローし得る `P + N` の先行計算も不要になる。上流は書き込み後に非ゼロだけを確認し、実行時は正数判定後に直接スライスする。[書き込み側の検査](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/SetupBundle.cs#L16-L41) · [読み取り側の範囲](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L188-L205)

### 3.2 内部署名と外部署名の対象

| 工程 | 対象と順序 | 根拠 |
|---|---|---|
| 内部 | 前処理後に `.exe`、`.dll`、`.node` を大文字小文字を区別せず再帰検索する。フルパスに `--signExclude` を適用。更新プログラムと既定のランチャーも候補になる | [内部署名の制御](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L116-L152) · [列挙](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L35-L45) · [拡張子](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/PathUtil.cs#L85-L91) |
| 格納 | Full、Portable は処理済みファイルを読み、Delta も確定後のバイトを比較する。Setup にはリソースと Full を書いて長さを埋める。MSI 有効時は WiX の出力を作る | [ビルド依存関係](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L131-L181) · [Setup と MSI](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L231-L278) |
| 外部 | Setup と任意の MSI に同じ署名処理を呼ぶ。この一覧に ZIP、nupkg、JSON は含まれない。未設定なら警告して戻る | [外部署名](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L275-L282) · [署名設定](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L339-L375) |

`--signTemplate`、`--signParams`、`--azureTrustedSignFile` は最大一つ指定できる。Windows ではいずれも OS が `SignedAndTrusted` と判定したファイルを飛ばす。判定エラーは記録して署名を試みる。`--signParallel` の既定値は10、範囲は1～1000で、意味は方式によって異なる。[引数検証](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackOptionsValidator.cs#L15-L27) · [既定値](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Vpk/Commands/Packaging/WindowsPackCommand.cs#L69-L86) · [信頼状態](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CodeSign.cs#L24-L61) · [署名の振り分け](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L339-L375)

| オプション | 処理単位 | 実行方法 |
|---|---|---|
| `--signParams` | 1回に最大 `--signParallel` ファイル | Windows 専用。同梱の `signtool.exe sign` を実行し、終了を待って次の組へ進む。非ゼロ終了でビルドを止める。[コマンドと終了コード](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CodeSign.cs#L102-L152) |
| `--signTemplate` | `{{file}}` は1ファイルずつ、`{{file...}}` は上限ごと | 毎回元のテンプレートからパスを置換する。Windows は各パスを二重引用符で囲み `cmd.exe /S /C` に渡す。Linux、macOS で Windows 向けにビルドする場合は Bash の引用状態に合わせて置換し `bash -c` に渡す。後続の組での二重エスケープを防ぐ。[プレースホルダーと分割](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CodeSign.cs#L76-L126) · [パス処理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CodeSign.cs#L154-L193) · [シェル](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/CodeSign.cs#L234-L255) |
| `--azureTrustedSignFile` | `--signParallel` は PE の同時署名数。完了後 MSI を順次署名 | 内蔵のマネージド Authenticode 署名処理は Windows、Linux、macOS で PE に対応。MSI は Windows でのみ AzureSign.Core 経由でシステム署名 API を使う。[選別と制御](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigner.cs#L177-L245) · [MSI の逐次処理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigner.cs#L247-L279) · [MSI 署名と再検査](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/MsiAzureSigner.cs#L13-L101) |

**Azure の署名セッション。** `metadata.json` のパスを `--azureTrustedSignFile` または MSBuild の `VelopackAzureTrustedSignFile` に渡す。必須項目は `Endpoint`、`CodeSigningAccountName`、`CertificateProfileName`。既定は `DefaultAzureCredential`、`AccessToken` 指定時は固定トークンを使う。最初の署名時にセッションを作り、内部と外部で資格情報、クライアント、証明書チェーンを共有し、ビルド終了時に解放する。[MSBuild 引数](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Build/Velopack.Build.targets#L88-L94) · [メタデータと資格情報](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigningMetadata.cs#L84-L123) · [セッション再利用](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigner.cs#L70-L121) · [解放時点](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L24-L33)

PE のダイジェストをローカルで計算し、Azure に要求して署名とタイムスタンプを取得後、ファイルに書き戻す。証明書のローテーションを検出して別の新証明書を取得できれば一度再署名する。Windows 以外では PE の証明書テーブルの有無だけで署名を省略するか決める。Windows での信頼状態までは確認できない。[PE 書き込み](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/PeAuthenticodeSigner.cs#L19-L34) · [リモート要求](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigningClient.cs#L117-L175) · [証明書の更新](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigner.cs#L281-L314) · [他 OS の省略条件](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Signing/AzureTrustedSigner.cs#L158-L188)

**実装への示唆。** 本番では署名不要、署名済みで署名者が製品ポリシーに適合、署名失敗の3状態を区別する。内部バイナリ確定後に差分を生成し、外部署名後にインストーラーを再度開いて埋め込み内容を確認する。更新元の発行者認証が別途必要なら更新マニフェストにも署名し、クライアントで検証する。

### 3.3 リポジトリの過去のサンプルを読み取り専用で確認する

[LegacyTestApp-Velopack1298-Setup.exe](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/fixtures/LegacyTestApp-Velopack1298-Setup.exe)はこのコミットに残る過去のサンプルだ。マジック値はオフセット 1,763,136 に1か所だけ見つかった。16バイト前の H からリトルエンディアン整数を二つ読むと以下の値になる。

| EXE サイズ | H | P | N | P + N | ZIP の結果 |
|---:|---:|---:|---:|---:|---|
| 4,381,000 | 1,763,120 | 2,582,016 | 1,798,984 | 4,381,000 | 全12項目で CRC 一致 |

スライスの先頭は `50 4B 03 04`。`LegacyTestApp.nuspec`、`lib/app/sq.version`、`lib/app/Squirrel.exe`、`lib/app/TestApp_ExecutionStub.exe` を確認できる。このサンプルの構造は説明と一致するが、`P + N == ファイルサイズ` を一般的な解析規則にはできない。

## 4. Delta の生成、適用、失敗処理

### 4.1 ファイルの変更をどう記録するか

基準バージョンは目標未満に限る。新旧を1回ずつ展開し、相対パスで旧ファイルを索引化する。新版の `lib` 以下を走査し、新しい作業ツリー上でファイルを差分記録に置換する。このツリー全体を圧縮するのでルートマニフェストとリソースは新版を丸ごと含む。並列度は `clamp(論理プロセッサ数 − 1, 1, 8)`。この版では1ファイルでも差分生成に失敗するとビルド全体が失敗する。[バージョンとパスの前提](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L28-L56) · [展開と並列設定](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L58-L84) · [項目ごとの処理とエラー](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L86-L164)

| 新旧の関係 | Delta の項目（`lib/app/` 以下） | 適用時の意味 |
|---|---|---|
| 新版だけに `a.txt` | 原本 `a.txt` のみ、検証ファイルなし | 新規作成 |
| `b.dll` の内容が同じ | 空の `b.dll.diff` と `b.dll.shasum` | 旧ファイルを維持 |
| `c.exe` の内容が異なる | `c.exe.zsdiff` と空でない `c.exe.shasum` | 旧版を辞書に新版を生成 |
| 旧版だけに `d.dat` | 対応項目なし | 未処理パスから削除を推定 |
| `e.txt` を `f.txt` に改名 | 完全な `f.txt` だけ | 追加と削除の組み合わせ |

最初に長さを比べ、両方ゼロなら一致とする。それ以外は10 MiB 単位でメモリマップして比較する。変更時の `.shasum` は `<新ファイルの SHA1> <元のファイル名>.shasum <新ファイルのバイト数>` で、変更後のファイル全体をハッシュする。パッチと原本の大小を比較して選ぶ処理はない。[ファイル比較](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L166-L208) · [生成規則](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L99-L129) · [検証行の書式](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/ReleaseEntry.cs#L135-L143) · [ダイジェストと長さ](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/ReleaseEntry.cs#L348-L355) · [上流テスト](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Pack.Tests/WindowsPackTests.cs#L274-L311)

**読み取りによる確認。** 過去の[Clowd-3.4.288-delta.nupkg](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/fixtures/Clowd-3.4.288-delta.nupkg)には空の `.diff` と `.shasum` が1,069組、空でない `.zsdiff` と `.shasum` が11組ある。このサンプルは `lib/native/`、現行の Windows 生成処理は `lib/app/` を使う。上流の3段階の連続パッチテストでも同じサンプルを使う。[旧サンプルのテスト](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Packaging.Tests/DeltaPackageTests.cs#L8-L33) · [現行のツリー生成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L286-L304)

### 4.2 Zstandard のパラメーターとリソース消費

Windows で同梱の `zstd.exe` を探し、変更ファイルごとに次の引数を使う。[ツール検索](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/HelperFile.cs#L66-L72) · [引数の構成](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Zstd.cs#L17-L53)

```text
zstd --patch-from OLD -o PATCH --force --single-thread NEW
```

- 旧ファイルのバイト数を `L` とすると、正なら `windowLog = floor(log2(L)) + 1`、ゼロなら最終値は1。27以上で `--long=<windowLog>` を加え、30を超えると生成を拒否する。64 MiB からオプションが付き、**差分が必要な旧ファイル単体**で1 GiB 以上になると拒否される。すべての新ファイルや nupkg 全体には適用されない。[ウィンドウ計算](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Zstd.cs#L22-L43) · [最上位ビット](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Zstd.cs#L116-L126)
- `BestSize` では `-19`、`--zstd=targetLength=4096`、`--zstd=chainLog=30` を追加する。子プロセスごとは単一スレッドだがファイル間では並行できる。Rust の復号側は旧ファイル全体を辞書としてメモリに読み、バッファー経由でパッチをストリーム展開する。ウィンドウ値が27以上なら復号上限を明示する。[圧縮オプション](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Zstd.cs#L33-L52) · [ファイル間の並列処理](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackageBuilder.cs#L133-L144) · [Rust の復号](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/patch.rs#L9-L52)

**非 ASCII パス。** Windows で辞書、入力、出力のどれかのパスに非 ASCII 文字があると、C# ラッパーは辞書と入力を専用の一時ディレクトリへ移し、`dict`、`input`、`output` の相対名で zstd を呼ぶ。`zstd.exe` の ANSI 引数変換を避けるためだ。`finally` で入力を戻し、成功後に結果も戻す。`vpk` の生成と復元の両方に適用される。Rust の `Update.exe patch` は復号ライブラリを直接使う。[一時移動と復元](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Zstd.cs#L55-L114) · [非 ASCII ファイル名とディレクトリのテスト](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Packaging.Tests/ZstdTests.cs#L8-L41) · [Rust の復号入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/patch.rs#L9-L40)

### 4.3 Windows クライアントの復元経路

**C# SDK が差分列を選び Update を呼ぶ。** ローカル Full または目標バージョンの Delta がなければ Full を選ぶ。それ以外では `ローカル版 < Delta の版 <= 目標版` を満たす項目を昇順に渡す。既定で10段を超える場合や総量が Full を超える場合も Full を選ぶ。各 Delta をダウンロード後にパッケージ単位で検証し、次のコマンドを実行する。5分を超えると強制終了し、非ゼロ終了も失敗とする。通常のアプリでは差分経路の例外を捕捉して Full の取得を試みる。[方針](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L188-L213) · [既定の上限](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L118-L126) · [取得とフォールバック](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L271-L300) · [引数と待機](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L379-L451)

```text
Update.exe patch --old BASE --output TARGET.partial [--root ROOT] --delta D1 --delta D2
```

**Rust が作業ツリーを順次更新する。** ローカルキャッシュの基準 nupkg を使い、実行中の `current/` は変更しない。Update はアプリの Locator を優先して作業場所を作り、失敗時はシステムの一時ディレクトリを使う。終了後に清掃を試みる。[コマンド入口](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L229-L260) · [処理ループ](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/patch.rs#L54-L169)

```text
BASE を _work に展開
引数順に各 Delta を処理
    delta_i に展開し、この回の visited を空にする
    各相対パス r について
        lib/ の外ならメタデータを上書きし r を記録
        lib/ 内のパッチなら末尾の拡張子を外して t とし、先に t を記録
            長さゼロなら旧ファイルを保持
            空でない .zsdiff は _work/t を辞書に delta_i/t を作り、改名して _work/t を置換
            その他の空でない .diff、.bsdiff は未対応エラー
        lib/ 内の .shasum は飛ばす
        その他の lib/ 内のファイルは新規としてコピーし r を記録
    _work を列挙し、この回の visited にないファイルを削除（廃止したメタデータを含む）
最終的な _work を完全な ZIP に圧縮し TARGET.partial に出力
```

**検証の範囲。** Rust は削除失敗を致命的とせず、`.shasum` を読んで検証するコードはコメントアウトされている。再圧縮では WalkDir でファイルだけを列挙し、各ファイルを一括で読み Deflate で圧縮する。C# SDK は差分成功後に結果をそのまま移動し、この経路では再構築した ZIP と配布元 Full 全体のダイジェストを比較しない。Full の直接取得時には明示的な検証がある。[検証ファイルの省略と削除](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/patch.rs#L105-L185) · [Rust の再圧縮](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/fastzip/mod.rs#L54-L86) · [二つの成功経路](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L281-L300)

**開発ツールには別経路がある。** `DeltaPatchCommandRunner` は C# で展開し、`DeltaEmbedded` から外部 zstd を順次呼び EasyZip で再格納する。パッチ適用、旧ファイル削除、新規コピー、メタデータ同期の順だ。上流 Windows テストで1段と2段の ZIP 全体のバイト一致を検証しているのはこちらの実装で、Rust の再圧縮結果には一般化できない。[コマンド実装](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Commands/DeltaPatchCommandRunner.cs#L20-L48) · [zstd ラッパー](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaEmbedded.cs#L15-L32) · [C# の適用順](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackage.cs#L34-L115) · [未対応形式](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/Compression/DeltaPackage.cs#L120-L146) · [バイト一致テスト](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/test/Velopack.Pack.Tests/WindowsPackTests.cs#L313-L347)

**実装から分かる制約。** 新規ファイルの拡張子が `.diff`、`.zsdiff`、`.bsdiff`、`.shasum` と重なると接尾辞判定が曖昧になる。ゼロ長は旧ファイルの再利用を示すが、Rust はこの分岐で存在を再確認しない。索引には Delta の目標版だけがあり、基準版とそのダイジェストがない。1.0 と 3.0 だけが残り、3.0 のパッチが 2.0 に依存する場合、目標版の範囲だけでは連続性を確認できない。[接尾辞による分岐](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/patch.rs#L96-L138) · [フィールド定義](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackAsset.cs#L49-L77) · [差分列の選択](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L200-L212)

## 5. ビルド一覧、更新索引、リモートへのアップロード

### 5.1 ローカルの出力には3種類の一覧がある

成果物はビルド用一時ディレクトリに書き、全タスク完了後に一つずつ出力先へ上書き移動する。一時的な失敗は再試行する。今回のビルド一覧を書いてから nupkg を再走査し、`RELEASES*` に一致する旧ファイルを削除してチャネル別に索引を書き直す。一連の処理全体に原子性はない。製品ごとのリリースパイプラインには個別の出力先を使う。[合流点](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/PackageBuilder.cs#L180-L191) · [移動と書き込み](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/BuildAssets.cs#L37-L63) · [再走査と清掃](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L100-L133)

| ファイル | 内容、対象範囲、利用者 |
|---|---|
| `assets.win.json` | 今回の成果物を `RelativeFileName`、`Type` で示す配列。Full、Delta、Portable、Installer、Msi を含み得る。アップロードツールが対象の特定に使う。[構造と読み取り](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/BuildAssets.cs#L6-L41) · [保存](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/BuildAssets.cs#L58-L77) |
| `releases.win.json` | 更新クライアント向けのオブジェクトで最上位は `Assets` 配列。出力先の全バージョンの nupkg をチャネル別、バージョン降順に集め、同版は列挙値により Full が先になる。Setup、MSI、Portable は対象外。[走査](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L31-L43) · [並べ替え](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L128-L133) · [型の列挙](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackAsset.cs#L13-L35) |
| `RELEASES` | 旧クライアント移行用。他チャネルでは `RELEASES-<channel>`。ローカルではビルドメタデータ付き、またはリリースラベル要素にドットを含む版を除き、Full のみを昇順で `SHA1 ファイル名 バイト数` の形式で記す。[命名](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/CoreUtil.cs#L13-L33) · [フィルター](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L107-L126) · [行形式](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/ReleaseEntry.cs#L135-L143) · [順序](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/ReleaseEntry.cs#L319-L329) |

次は構造例で、ダイジェストと長さは仮の値だ。列挙値とセマンティックバージョンは文字列で書き、null 参照は省略する。ID、バージョン、説明は ZIP 内マニフェストから取得し、サイズと二つのダイジェストは最終 nupkg 全体に対応する。拡張子を除いた名前が `-delta` で終われば Delta なので、改名で分類も変わり得る。[項目の構築](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackAsset.cs#L49-L103) · [分類](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackAsset.cs#L125-L128) · [JSON 設定](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/SimpleJson.cs#L9-L43)

```json
{
  "Assets": [
    {
      "PackageId": "Acme",
      "Version": "2.0.0",
      "Type": "Full",
      "FileName": "Acme-2.0.0-full.nupkg",
      "SHA1": "<SHA1>",
      "SHA256": "<SHA256>",
      "Size": 123456,
      "NotesMarkdown": "更新内容",
      "NotesHTML": "<p>更新内容</p>"
    }
  ]
}
```

### 5.2 リモート索引はアップロード時に再構成する

- **オブジェクトストレージ。** `assets.<channel>.json` を読み、今回の Full と Delta だけを更新項目にしてリモート索引に統合する。同名はローカル優先。保持方針があれば新しい順に N 番目の Full の版を下限に、それ以前の全種類の項目を除く。全成果物、`noCache: true` で JSON と旧形式ファイルの順にアップロードし、最後に期限切れのオブジェクトを削除する。リモートの旧形式には最新 Full だけを載せる。[振り分け](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Core/BuildAssets.cs#L18-L30) · [重複排除と互換行](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L136-L163) · [アップロード順](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Deployment/_ObjectStore.cs#L181-L240)
- **Git Release。** 既存リリースを使うか下書きを作る。同じチャネルの JSON が既にあれば同名索引の統合を拒否する。今回の成果物をアップロード後、今回の Full と Delta からこのリリース用の JSON を生成する。既定の `win` だけ互換ファイルも追加し、設定に従い下書きを公開する。[Git への公開](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Deployment/_GitRelease.cs#L176-L239)プレビュー版の Gitea アダプターは下書きで `null` の日時を `DateTime` の既定値として読み、応答全体の逆シリアル化失敗を防ぐ。[Gitea の日時](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Deployment/Gitea.cs#L57-L80)

**ローカルの全履歴、ストレージへの統合後の履歴、個別 Git Release の成果物では対象範囲が異なる。** CI が直前の Full だけを取得して新版を作り、ローカル JSON をそのままストレージに上書きすると、それ以前のリモート Delta 項目を失うことがある。[ローカル走査](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging/ReleaseEntryHelper.cs#L31-L43) · [リモート統合](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Deployment/_ObjectStore.cs#L183-L209)

## 6. flup への提案と受け入れ条件

以下は調査結果から導いた flup の設計案であり、Velopack の実装とは区別する。

| 提案 | 実行可能な受け入れ条件 |
|---|---|
| Full、Setup、更新索引を先に実装し、他形式は個別に有効化 | 版 A の成果物だけがある場合と空のビルド先の両方で B を作り、単体で利用できる Full ができることを確認する |
| ツール選択、署名、マニフェスト生成の前に製品 ID、アーキテクチャ、チャネル、版、起動先を固定 | x64 と arm64 で同一版を作り、補助 PE、パッケージ内の両マニフェスト、索引の分離を確認する。基準パッケージを取り違えない |
| 予約名とパス規則を明示 | 大文字小文字を無視した重複、範囲外パス、補助ファイルとの衝突を拒否する。操作一覧方式なら正規の `notes.diff` をそのまま届けられる |
| ペイロード生成は1回 | 署名前後の Setup から長さ指定で Full を取り出し、独立 Full とバイト比較する。不正なヘッダーや途中で切れたペイロードは原因を特定できるエラーにする |
| ランチャーの有無を明示指定 | 有りと無しの両版から無しへ更新する。Full、Portable、MSI に自動生成 Stub がなく、ショートカットから起動でき、旧ルートの処理が移行方針どおりになる |
| Delta に元と先のファイルマニフェストのダイジェストを記録 | 基準不一致、中間パッチ不足、旧ファイル欠落、削除失敗で Full に戻る。2段適用後に更新プログラムとマニフェストも含む全ファイルの正規化パス、長さ、ダイジェストを比較する |
| ダウンロードと再構築の検証を分離 | 取得時にはアーカイブのダイジェスト、再構築後には発行者を認証した目標マニフェストを検証する。ZIP ライブラリが異なっても同一ツリーなら後者に合格する |
| ファイルの公開と可視バージョンの切り替えを分離 | 不変の版別成果物を先にアップロードし、条件付きで索引を切り替える。各工程の中断、同時公開、CDN の古い索引を模擬し、旧索引が参照する全パッケージを引き続き取得できることを確認する |
