# Animemoria
アニメに特化したスクリーンショットツールです

## できること
- スクリーンショットを PNG で保存し、クリップボードへコピー
- 直近の場面をさかのぼって MP4 で保存 (リプレイ)
- 最長 60 秒の録画
- 動画の切り出しと GIF 作成
- 横や縦に流れる場面を 1 枚の画像にまとめる (パン合成)
- 作品と話数ごとのフォルダへ自動整理

## 動作環境
- Windows 11 または macOS 15 以降
- `ffmpeg`。次の順に探して使います。
  1. 実行ファイルと同じ場所
  2. 環境変数 `ANIMEMORIA_FFMPEG`
  3. `PATH`
  4. `/opt/homebrew/bin` と `/usr/local/bin` (macOS)

## 使い始める

### 配布アーカイブ (Windows)
1. `Animemoria-v<バージョン>-windows-x64.zip` を展開します。
2. `Animemoria` フォルダの `animemoria-daemon.exe` を起動します。

`ffmpeg.exe` が入っていないアーカイブでは、[動作環境](#動作環境)の `ffmpeg` を用意します。

### 配布イメージ (macOS)
1. `Animemoria-v<バージョン>-macos-<arch>.dmg` を開きます。
2. 開いたウィンドウで `Animemoria.app` を `Applications` へドラッグします。
3. `Applications` の `Animemoria.app` を起動します。

開発元を確認できないという警告で開けないときは、「システム設定」の「プライバシーとセキュリティ」で「このまま開く」を押します。

`Animemoria.app/Contents/Resources/legal` に `FFMPEG-LICENSE.txt` があるアプリは `ffmpeg` を同梱しているので、別に用意する必要はありません。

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
- macOS: `animemoria-daemon` を起動すると、メニューバーに常駐します。初回は画面収録の許可が必要です。

起動中にもう一度起動すると、設定画面が開きます。

## ショートカット
| キー | 動作 |
| --- | --- |
| `Ctrl+Shift+S` | スクリーンショット |
| `Ctrl+Shift+R` | リプレイを保存 |

macOS の `Ctrl` は control キーです。

## ガイド
- [使い方](docs/usage.md)
- [設定と保存先](docs/settings.md)
- [ブラウザ拡張機能](docs/extension.md)
- [開発とテスト](docs/development.md)

## ライセンス
`MIT OR Apache-2.0` ([LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE))
