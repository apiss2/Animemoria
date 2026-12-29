# Animemoria
アニメに特化したスクリーンショットツールです

## 使い方 (Windows)
```powershell
cargo build --release -p animemoria-daemon -p animemoria-ui -p animemoria-native-host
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
| `Ctrl+Shift+E` | 直前の撮影の編集画面を開く |

他のアプリが使用中のショートカットは通知され、設定画面で変更できます。

### トレイメニュー
| 項目 | 動作 |
| --- | --- |
| 1行目 | 現在の状態 (待機中 / リプレイ稼働中 / 録画中の時間 / ロック中のウィンドウ) |
| 最近の撮影 | 直近8件から選んで編集画面を開く |
| ファイルを開く… | 手元の画像・動画を選んで編集画面を開く |
| 保存フォルダを開く | 保存先をエクスプローラーで開く |
| 録画開始 / 停止 | 録画の開始と停止 |
| 対象ウィンドウのロック切替 | 使用中のウィンドウを対象に固定、もう一度で解除 |
| 設定… | 保存先、比率、長さ、画質、ショートカットの変更。「適用」ですぐに反映 |
| 終了 | 常駐を終了 |

音を出していないウィンドウでは、リプレイ保存か録画のショートカットで保持を始めます。映像が5分間変わらないと保持を終えます。設定の「録画の遡り」で、録画の始点を最大10秒前にできます。

### ブラウザ拡張機能
dアニメストアと DMM TV の作品名・話数・再生位置・映像の位置を常駐プログラムへ伝えます。Chrome / Edge / Firefox に対応します。

1. `animemoria-native-host.exe` を `animemoria-daemon.exe` と同じ場所に置いて、常駐プログラムを起動します (ブラウザとの接続は起動時に登録されます)。
2. Chrome / Edge は拡張機能の管理画面で「デベロッパーモード」を有効にし、「パッケージ化されていない拡張機能を読み込む」で `extension` フォルダを指定します。Firefox は `about:debugging` の「一時的なアドオンを読み込む」で `extension\manifest.json` を指定します。
3. Firefox は拡張機能の権限画面で、対象サイトへのアクセスを許可します。

拡張機能があると、再生に合わせてリプレイの保持が始まり、タイトルバーやタブを除いた映像だけを切り出します。作品が分かる撮影は `<作品名>\<話数>` に保存します。拡張機能がない場合は、OS の再生情報かウィンドウのタイトルから分かる範囲で作品を判定し、分からなければ日付のフォルダに保存します。

### 編集画面
開いたものの種類に合わせた画面が出ます。ウィンドウに別のファイルをドロップすると、そのファイルを開き直します。

| 対象 | できること |
| --- | --- |
| 静止画 | 前後0.5秒のコマへの差し替え、切り出し (自由 / 全体 / 16:9 / 4:3、比率固定)、保存、クリップボードへコピー |
| 動画・GIF | 開始と終了の指定、切り出し、出力の切替 (MP4 / GIF / パン合成)。GIF は無限ループ / 1回再生 / 往復、横幅、容量の上限を選べます (最長15秒) |

編集して保存したものは `ピクチャ\Animemoria\edited` に入ります。設定の「撮影後に編集」を有効にすると、撮影するたびに編集画面が開きます。

#### パン合成
1. 動画を開き、開始と終了を指定します。必要なら枠で取り出す範囲を絞ります。
2. 出力で「パン合成」を選びます。「カット点を検出」で出る候補を押すと区間が入ります。
3. 「合成」を押します。
4. 結果はドラッグで移動し、拡大・縮小して継ぎ目を確認します。
    - 合成方法: 背景をきれいに / 継ぎ目でつなぐ / 基準コマのキャラを残す
    - コマを選んで、位置の微調整、除外、基準コマの指定ができます。
    - 動かないロゴや字幕が残る場合は、固定マスクの枠を追加して再合成します。
5. 「PNG保存」を押します。

ズーム、回転、フェード、複数の速さで動く背景などがある区間は「要確認」と表示され、確認して確定するまで保存できません。1回に扱える区間は、異なるコマが300枚までです (解像度が高いほど少なくなります)。

| 内容 | 場所 |
| --- | --- |
| 撮影した画像と動画 | `ピクチャ\Animemoria\<作品名>\<話数>` (作品が分からない場合は `<日付>`) |
| 設定 | `%APPDATA%\Animemoria\settings.toml` |
| 履歴、直近の撮影の前後0.5秒、ログ | `%LOCALAPPDATA%\Animemoria` |

`--home <フォルダ>` を指定して起動すると、設定・データ・画像をすべてそのフォルダに置きます。

## 使い方 (macOS)
```bash
cargo build --release -p animemoria-daemon -p animemoria-ui -p animemoria-native-host
```

`target/release/animemoria-daemon` を起動するとメニューバーに常駐します。初回は画面収録の許可が必要です。FFmpeg は実行ファイルと同じ場所の `ffmpeg`、環境変数 `ANIMEMORIA_FFMPEG`、`PATH` の順に使います。

リプレイの動作とショートカットは Windows と同じで、`Ctrl` は control キーです。登録できないショートカットは通知されます。メニューバーのアイコンからは Windows のトレイメニューと同じ操作を選べます。

対象ウィンドウのある操作スペースを表示していない間は、映像が止まったまま音声だけが記録されます。録画中に対象ウィンドウを閉じる、最小化する、非表示にすると、そこまでを保存して録画を終えます。

ブラウザ拡張機能は Windows と同じ手順で読み込みます。`animemoria-native-host` を `animemoria-daemon` と同じ場所に置くと、ブラウザとの接続が起動時に登録されます。OS の再生情報は使わないため、拡張機能がない場合はウィンドウのタイトルから作品を判定します。

| 内容 | 場所 |
| --- | --- |
| 撮影した画像と動画 | `~/Pictures/Animemoria/<作品名>/<話数>` または `<日付>` |
| 設定 | `~/Library/Application Support/Animemoria/settings.toml` |
| 履歴、直近の撮影の前後0.5秒、ログ | `~/Library/Application Support/Animemoria` |

## 開発
`cargo test --workspace` の実行には、libx264 が有効な `ffmpeg` と `ffprobe` を PATH に置いてください。

ブラウザ拡張機能のテストは Node.js で実行します。

```powershell
npm --prefix extension ci
```

```powershell
npm --prefix extension test
```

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
