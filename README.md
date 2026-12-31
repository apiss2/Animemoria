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

他のアプリが使用中のショートカットは通知され、設定画面で変更できます。

保存の完了通知をクリックすると、その画像・動画の編集画面が開きます。

### トレイメニュー
| 項目 | 動作 |
| --- | --- |
| 1行目 | 現在の状態 (待機中 / リプレイ稼働中 / 録画中の時間) |
| 最近の撮影 | 直近8件から選んで編集画面を開く |
| 録画開始・停止 | 録画を開始、もう一度で停止して MP4 で保存 (最長60秒) |
| 保存フォルダを開く | 保存先をエクスプローラーで開く |
| 設定… | 設定画面を開く |
| 終了 | 常駐を終了 |

音を出していないウィンドウでは、リプレイ保存か録画の操作で保持を始めます。映像が5分間変わらないと保持を終えます。

### 設定画面
保存先、比率 (自動 / 16:9 / 4:3 / 切り出しなし)、外観 (ライト / ダーク)、撮影後に編集、リプレイ長、ビットレート (12〜50 Mbps)、ショートカットを変更し、「適用」で反映します。「初期値に戻す」は入力欄を初期値にします。

`settings.toml` では次の値も変更できます。

| キー | 内容 | 初期値 |
| --- | --- | --- |
| `delay_seconds` | スクリーンショットで遡る秒数 (0〜0.5) | `0.15` |
| `record_lead_seconds` | 録画の始点を遡る秒数 (0〜10) | `0` |

### ブラウザ拡張機能
dアニメストアの作品名・話数・再生位置・映像の位置を常駐プログラムへ伝えます。Chrome / Edge / Firefox に対応します。

1. `animemoria-native-host.exe` を `animemoria-daemon.exe` と同じ場所に置いて、常駐プログラムを起動します (ブラウザとの接続は起動時に登録されます)。
2. Chrome / Edge は拡張機能の管理画面で「デベロッパーモード」を有効にし、「パッケージ化されていない拡張機能を読み込む」で `extension` フォルダを指定します。Firefox は `about:debugging` の「一時的なアドオンを読み込む」で `extension\manifest.json` を指定します。
3. Firefox は拡張機能の権限画面で、対象サイトへのアクセスを許可します。

拡張機能があると、再生に合わせてリプレイの保持が始まり、タイトルバーやタブを除いた映像だけを切り出します。作品が分かる撮影は `<作品名>\<話数>` に保存します。拡張機能がない場合は、OS の再生情報かウィンドウのタイトルから分かる範囲で作品を判定し、分からなければ日付のフォルダに保存します。

### 編集画面
ウィンドウに画像・動画をドロップすると、そのファイルを開きます。

| 対象 | できること |
| --- | --- |
| 静止画 | 左右の矢印ボタンまたは左右キーで前後0.5秒のコマへ差し替え、保存、コピー |
| 動画・GIF | 下部のバーで再生位置の移動と、両端のつまみで開始・終了の指定。上部のバーから GIF、パン合成、保存 (MP4) |

- 切り抜きボタンを押すと切り出し枠が出て、ドラッグと比率 (自由 / 全体 / 16:9 / 4:3 / 比率固定) で範囲を指定します。
- 上部のバーのボタンは、ポインタを重ねると名前が表示されます。
- GIF は無限ループ / 1回再生 / 往復、横幅、容量の上限を選んで保存します (最長15秒)。

編集して保存したものは、元のファイルと同じフォルダに `<元の名前>-edit` で入ります。設定の「撮影後に編集」を有効にすると、撮影するたびに編集画面が開きます。

#### パン合成
1. 動画を開き、開始と終了を指定します。必要なら切り出し枠で取り出す範囲を絞ります。
2. 「パン合成」を押すと、指定した区間を合成します。
3. 結果はドラッグで移動し、上部の縮小・全体表示・拡大で確認します。
4. 仕上がりがぶれて見えるときは再合成ボタンを押します。もう一度押すと標準に戻ります。
5. 保存ボタンは保存してコピーし、コピーボタンはコピーだけします。戻るボタンで動画の編集に戻ります。

1回に扱える区間は、異なるコマが300枚までです (解像度が高いほど少なくなります)。

| 内容 | 場所 |
| --- | --- |
| 撮影した画像と動画 | `ピクチャ\Animemoria\<作品名>\<話数>` (作品が分からない場合は `<日付>`) |
| 設定 | `%APPDATA%\Animemoria\settings.toml` |
| 履歴、直近の撮影の前後0.5秒 (20件・2GB・7日まで)、ログ | `%LOCALAPPDATA%\Animemoria` |

`--home <フォルダ>` を指定して起動すると、設定・データ・画像をすべてそのフォルダに置きます。

## 使い方 (macOS)
```bash
cargo build --release -p animemoria-daemon -p animemoria-ui -p animemoria-native-host
```

`target/release/animemoria-daemon` を起動するとメニューバーに常駐します。初回は画面収録の許可が必要です。FFmpeg は実行ファイルと同じ場所の `ffmpeg`、環境変数 `ANIMEMORIA_FFMPEG`、`PATH` の順に使います。

リプレイの動作とショートカットは Windows と同じで、`Ctrl` は control キーです。登録できないショートカットは通知されます。メニューバーのアイコンからは Windows のトレイメニューと同じ操作を選べます。通知は画面右上に表示され、保存の完了通知をクリックすると編集画面が開きます。

対象ウィンドウのある操作スペースを表示していない間は、映像が止まったまま音声だけが記録されます。録画中に対象ウィンドウを閉じる、最小化する、非表示にすると、そこまでを保存して録画を終えます。

ブラウザ拡張機能は Windows と同じ手順で読み込みます。`animemoria-native-host` を `animemoria-daemon` と同じ場所に置くと、ブラウザとの接続が起動時に登録されます。OS の再生情報は使わないため、拡張機能がない場合はウィンドウのタイトルから作品を判定します。

| 内容 | 場所 |
| --- | --- |
| 撮影した画像と動画 | `~/Pictures/Animemoria/<作品名>/<話数>` または `<日付>` |
| 設定 | `~/Library/Application Support/Animemoria/settings.toml` |
| 履歴、直近の撮影の前後0.5秒 (20件・2GB・7日まで)、ログ | `~/Library/Application Support/Animemoria` |

## 開発
`pre-commit install --hook-type pre-commit --hook-type pre-push` で、コミット時に整形・lint・UI 文言・拡張機能を、プッシュ時に全テスト・カバレッジ・CRAP を検査します。  
プッシュ前の手動検査は `pre-commit run --all-files --hook-stage pre-push` です。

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
