# Animemoria
アニメに特化したスクリーンショットツールです

## 開発
`cargo test --workspace` の実行には、libx264 が有効な `ffmpeg` と `ffprobe` を PATH に置いてください。

Windows の実機テストは、出力先を指定してデスクトップセッションで実行します。

```powershell
$env:ANIMEMORIA_DEVICE_OUT = "$env:TEMP"
$env:ANIMEMORIA_BROWSER = "C:\Program Files\Google\Chrome\Application\chrome.exe"
cargo test --release -p animemoria-capture --test device -- --ignored --test-threads=1
```
