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
| `Ctrl+Shift+V` | 録画を開始、もう一度で停止して MP4 で保存 (最長60秒) |
| `Ctrl+Shift+G` | 直近のリプレイ (最長15秒) を GIF で保存 |
| `Ctrl+Shift+A` | 比率を切り替え (自動 / 16:9 / 4:3 / 切り出しなし) |
| `Ctrl+Shift+L` | 使用中のウィンドウを対象に固定、もう一度で解除 |
| `Ctrl+Shift+E` | 編集・設定画面を開く |

他のアプリが使用中のショートカットは通知され、設定画面で変更できます。トレイのメニューからは設定画面、録画の開始と停止、対象ウィンドウのロック切替、終了を選べます。

音を出していないウィンドウでは、リプレイ保存か録画のショートカットで保持を始めます。映像が5分間変わらないと保持を終えます。設定の「録画開始のさかのぼり」で、録画の始点を最大10秒前にできます。

### 編集画面
| タブ | できること |
| --- | --- |
| 編集 | 静止画: 前後0.5秒のコマへの差し替え、切り出し (自由 / 全体 / 16:9 / 4:3、比率固定)、別名保存、クリップボードへコピー<br>動画: 開始と終了の指定、切り出し、MP4 保存、GIF 保存 (無限ループ / 1回再生 / 往復、横幅、容量の上限) |
| 最近の撮影 | 撮影したものや手元の画像・動画を開く (ウィンドウへのドロップでも開けます) |
| 設定 | 保存先、比率、長さ、画質、ショートカット |

編集して保存したものは `ピクチャ\Animemoria\edited` に入ります。設定の「撮影直後に画面を開く」を有効にすると、撮影するたびに編集画面が開きます。

| 内容 | 場所 |
| --- | --- |
| 撮影した画像と動画 | `ピクチャ\Animemoria\<日付>` |
| 設定 | `%APPDATA%\Animemoria\settings.toml` |
| 履歴、直近の撮影の前後0.5秒、ログ | `%LOCALAPPDATA%\Animemoria` |

`--home <フォルダ>` を指定して起動すると、設定・データ・画像をすべてそのフォルダに置きます。

## 開発
`cargo test --workspace` の実行には、libx264 が有効な `ffmpeg` と `ffprobe` を PATH に置いてください。

Windows の実機テストは、出力先を指定してデスクトップセッションで実行します。

```powershell
$env:ANIMEMORIA_DEVICE_OUT = "$env:TEMP"
$env:ANIMEMORIA_BROWSER = "C:\Program Files\Google\Chrome\Application\chrome.exe"
cargo test --release -p animemoria-capture --test device -- --ignored --test-threads=1
```
