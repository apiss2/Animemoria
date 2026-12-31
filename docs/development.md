# 開発とテスト

## 準備
- libx264 が有効な `ffmpeg` と `ffprobe` を `PATH` に置きます。
- `pre-commit`、`cargo-llvm-cov`、`cargo-crap`、Node.js を入れます。

```powershell
npm --prefix extension ci
```

```powershell
pre-commit install --hook-type pre-commit --hook-type pre-push
```

## 検査
| 段階 | 内容 |
| --- | --- |
| コミット時 (`pre-commit`) | `cargo fmt`、`cargo clippy`、UI の文言 (`ui_slop`)、コメント禁止 (`no_comments`)、拡張機能のテスト |
| プッシュ時 (`pre-push`) | 全テストとカバレッジ、CRAP 60 未満 |

手動で実行するときは次の 2 つです。

```powershell
pre-commit run --all-files
```

```powershell
pre-commit run --all-files --hook-stage pre-push
```

## テスト
```powershell
cargo test --workspace
```

```powershell
npm --prefix extension test
```

## 実機テスト

### Windows
デスクトップセッションで、出力先とブラウザを指定して実行します。

```powershell
$env:ANIMEMORIA_DEVICE_OUT = "$env:TEMP"
$env:ANIMEMORIA_BROWSER = "C:\Program Files\Google\Chrome\Application\chrome.exe"
cargo test --release -p animemoria-capture --test device -- --ignored --test-threads=1
```

### macOS
画面収録を許可したターミナルで実行します。

```bash
ANIMEMORIA_DEVICE_OUT="$TMPDIR" cargo test --release -p animemoria-capture --test device_macos -- --ignored --test-threads=1
```
