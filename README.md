# Animemoria
アニメに特化したスクリーンショットツールです

## 使い方 (Windows)
```powershell
cargo build --release -p animemoria-daemon -p animemoria-ui
```

`target\release\animemoria-daemon.exe` を起動するとタスクトレイに常駐します。FFmpeg は実行ファイルと同じ場所の `ffmpeg.exe`、環境変数 `ANIMEMORIA_FFMPEG`、`PATH` の順に使います。

音声を再生しているウィンドウがあるとリプレイの保持が始まり、再生が止まってから5分間は直前の場面を保存できます。

| ショートカット | 動作 |
| --- | --- |
| `Ctrl+Shift+S` | スクリーンショットを PNG で保存し、クリップボードへコピー |
| `Ctrl+Shift+R` | 直近のリプレイを MP4 で保存 |
| `Ctrl+Shift+A` | 比率を切り替え (自動 / 16:9 / 4:3 / 切り出しなし) |
| `Ctrl+Shift+L` | 使用中のウィンドウを対象に固定、もう一度で解除 |
| `Ctrl+Shift+E` | 設定画面を開く |

他のアプリが使用中のショートカットは通知され、設定画面で変更できます。トレイのメニューからは設定画面、対象ウィンドウのロック切替、終了を選べます。

| 内容 | 場所 |
| --- | --- |
| 撮影した画像と動画 | `ピクチャ\Animemoria\<日付>` |
| 設定 | `%APPDATA%\Animemoria\settings.toml` |
| 履歴、直近の撮影の前後0.5秒、ログ | `%LOCALAPPDATA%\Animemoria` |

`--home <フォルダ>` を指定して起動すると、設定・データ・画像をすべてそのフォルダに置きます。

## 使い方 (macOS)
```bash
cargo build --release -p animemoria-daemon -p animemoria-ui
```

`target/release/animemoria-daemon` を起動するとメニューバーに常駐します。初回は画面収録の許可が必要です。FFmpeg は実行ファイルと同じ場所の `ffmpeg`、環境変数 `ANIMEMORIA_FFMPEG`、`PATH` の順に使います。

リプレイの動作とショートカットは Windows と同じで、`Ctrl` は control キーです。登録できないショートカットは通知されます。メニューバーのアイコンからは設定画面、対象ウィンドウのロック切替、終了を選べます。

| 内容 | 場所 |
| --- | --- |
| 撮影した画像と動画 | `~/Pictures/Animemoria/<日付>` |
| 設定 | `~/Library/Application Support/Animemoria/settings.toml` |
| 履歴、直近の撮影の前後0.5秒、ログ | `~/Library/Application Support/Animemoria` |

## 開発
`cargo test --workspace` の実行には、libx264 が有効な `ffmpeg` と `ffprobe` を PATH に置いてください。

Windows の実機テストは、出力先を指定してデスクトップセッションで実行します。

```powershell
$env:ANIMEMORIA_DEVICE_OUT = "$env:TEMP"
$env:ANIMEMORIA_BROWSER = "C:\Program Files\Google\Chrome\Application\chrome.exe"
cargo test --release -p animemoria-capture --test device -- --ignored --test-threads=1
```

macOS の実機テストは、画面収録を許可したターミナルで実行します。

```bash
ANIMEMORIA_DEVICE_OUT="$TMPDIR" cargo test --release -p animemoria-capture --test device_macos -- --ignored --test-threads=1
```
