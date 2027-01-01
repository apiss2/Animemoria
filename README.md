# Animemoria
アニメに特化したスクリーンショットツールです

## できること
- スクリーンショットを PNG で保存し、クリップボードへコピー
- 直近の場面をさかのぼって MP4 で保存 (リプレイ)
- 最長 60 秒の録画
- 動画の切り出しと GIF 作成
- 横や縦に流れる場面を 1 枚の画像にまとめる (パン合成)
- 作品ごとのフォルダへ自動整理し、話数・再生位置・日時をファイル名に記録

## 動作環境
- Windows 11 または macOS 15 以降
- `ffmpeg`。次の順に探して使います。
  1. 実行ファイルと同じ場所
  2. 環境変数 `ANIMEMORIA_FFMPEG`
  3. `PATH`
  4. `/opt/homebrew/bin` と `/usr/local/bin` (macOS)

## 使い始める

### インストーラ (Windows)
1. `Animemoria-v<バージョン>-windows-x64-setup.exe` を実行します。管理者権限は要りません。
2. インストール先の既定は `%LOCALAPPDATA%\Programs\Animemoria` です。Windows の起動時に自動で開始するときは、「Windows の起動時に自動で開始する」を選びます。
3. 完了画面かスタートメニューの `Animemoria` から起動します。

更新するときは、新しいインストーラを実行します。

アンインストールは、「設定」の「アプリ」の「インストールされているアプリ」で `Animemoria` を選んで行います。起動中の Animemoria は終了し、ブラウザとの接続と自動開始の登録も削除します。設定、履歴、撮影したファイルは残ります。

ブラウザ拡張機能は、インストール先の `extension` フォルダを読み込みます。

### 配布アーカイブ (Windows)
1. `Animemoria-v<バージョン>-windows-x64.zip` を展開します。
2. `Animemoria` フォルダの `animemoria-daemon.exe` を起動します。

アンインストールは、常駐を終了して `Animemoria` フォルダを削除します。

`ffmpeg.exe` が入っていないインストーラとアーカイブでは、[動作環境](#動作環境)の `ffmpeg` を用意します。

### 配布イメージ (macOS)
1. `Animemoria-v<バージョン>-macos-<arch>.dmg` を開きます。
2. 開いたウィンドウで `Animemoria.app` を `Applications` へドラッグします。
3. `Applications` の `Animemoria.app` を起動します。

開発元を確認できないという警告で開けないときは、「システム設定」の「プライバシーとセキュリティ」で「このまま開く」を押します。

`Animemoria.app/Contents/Resources` に `FFMPEG-LICENSE.txt` があるアプリは `ffmpeg` を同梱しているので、別に用意する必要はありません。

### ソースからビルド
```powershell
cargo build --release -p animemoria-daemon -p animemoria-ui -p animemoria-native-host
```

`target/release` にできる次の 3 つを、同じフォルダに置いて使います。

## 起動
| 実行ファイル | 役割 |
| --- | --- |
| `animemoria-daemon` | 常駐して撮影する本体。これを起動します |
| `animemoria-ui` | 編集画面と設定画面 |
| `animemoria-native-host` | ブラウザ拡張機能との接続 |

- Windows: `animemoria-daemon.exe` を起動すると、タスクトレイに常駐します。
- macOS: `animemoria-daemon` を起動すると、メニューバーに常駐します。初回は画面収録の許可が必要です。アプリを更新したあとに許可を求められる場合は、システム設定の「画面収録」の一覧から Animemoria を一度「−」で削除して、許可し直してください。

起動中にもう一度起動すると、設定画面が開きます。

## ショートカット
| Windows | macOS | 動作 |
| --- | --- | --- |
| `Ctrl+Shift+S` | `Command+Shift+S` | スクリーンショット |
| `Ctrl+Shift+R` | `Command+Shift+R` | リプレイを保存 |

## 匿名統計
dアニメストアで作品と再生位置が分かった撮影について、作品名、話数、再生位置などを匿名で送ります。画像と動画は送りません。設定画面の「匿名統計を送信」でオフにできます。送る項目は [設定と保存先](docs/settings.md) を参照してください。

## ガイド
- [使い方](docs/usage.md)
- [設定と保存先](docs/settings.md)
- [ブラウザ拡張機能](docs/extension.md)
- [開発とテスト](docs/development.md)

## ライセンス
`MIT OR Apache-2.0` ([LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE))
