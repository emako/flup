## 設計を左右する 5 つの調査結果

| Velopack 1.3.39-g8d2844f の挙動 | flup の設計方針 |
|---|---|
| Windows 10/11 の xdialog 4.1.2 は Fluent を優先し、Direct2D のソフトウェア描画も使えます。初期化や初回描画に失敗すると Win32 TaskDialog に切り替えます。 | 表示だけ切り替え、インストール処理を再実行しません。 |
| Setup は Full を埋め込み、保守ツールをアプリの外に配置します。 | 同じ成果物をインストールと更新に使います。 |
| アプリ終了前にダウンロード処理が Update.exe を置き換える場合があります。 | 保守ツールとアプリを一緒に版管理し、旧プロトコルにも対応します。 |
| 2 回目の名前変更が失敗すると復元を試み、復元失敗時はバックアップを残します。強制終了で処理が中断する可能性は残ります。 | 新版の起動確認まで検証済みの旧版を保持します。 |
| 復元した 13 ファイルの内容は一致し、ネイティブ版の ZIP は 14 バイト小さくなりました。 | 転送データと署名済みのファイル一覧を個別に検証します。 |

### 実装の順序

署名済み Full と Setup を作成します。オブジェクトを先に配置し、フィードを公開します。固定ランチャーと A をインストールし、B を準備したら終了を調整します。trial を保存後に Ready を待ち、互換性を確認して stable を確定します。中断時には両スロットを検証し、互換性のある確認済みの版を起動するか修復に進みます。

初期対象は Windows 10/11、x64、ローカル NTFS、ユーザー単位です。端末全体への導入、ARM64、移行、バイナリ互換性は別途検討します。04、05、08 の設計部分は提案です。

## 根拠と検証範囲

- [プレビュー版](https://github.com/velopack/velopack/releases/tag/1.3.39-g8d2844f)、[vpk](https://www.nuget.org/packages/vpk/1.3.39-g8d2844f)、[SDK](https://www.nuget.org/packages/Velopack/1.3.39-g8d2844f)、[固定したソース](https://github.com/velopack/velopack/tree/8d2844f324a69bd848719ef465b1ae12c5060524)、[Windows ガイド](https://docs.velopack.io/packaging/operating-systems/windows) を参照しました。再利用時は [MIT の表示](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/LICENSE) と依存関係のライセンスを確認してください。
- [パッケージ作成](../../lab/repro.ps1)、[検証](../../lab/inspect_vp.py)、[復旧モデル](../../lab/recovery_test.py) はテスト製品をインストールせず実行できます。[07](07-fluent.md) と [08](08-framework.md) で Windows 上の 48 枚の描画結果と UI の契約を確認できます。
- 実製品の導入、更新、削除、署名、UAC、競合、電源断、移行、MSI、ARM64 は実機または VM での検証が必要です。
