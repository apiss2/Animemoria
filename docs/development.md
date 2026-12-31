# 開発とテスト

## 準備
- libx264 が有効な `ffmpeg` と `ffprobe` を `PATH` に置きます。
- `pre-commit`、`cargo-llvm-cov`、`cargo-crap`、Node.js を入れます。

```powershell
npm --prefix extension ci
```

```powershell
npm --prefix server ci
```

```powershell
pre-commit install --hook-type pre-commit --hook-type pre-push
```

## 検査
| 段階 | 内容 |
| --- | --- |
| コミット時 (`pre-commit`) | `cargo fmt`、`cargo clippy`、UI の文言 (`ui_slop`)、コメント禁止 (`no_comments`)、拡張機能のテスト、集計サーバーのテスト、ライセンス一覧生成のテスト |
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

```powershell
npm --prefix server test
```

```powershell
node --test packaging/third-party-licenses.test.mjs
```

## 統計の送り先
配布用のビルドでは、ビルド時の環境変数で既定の送り先を組み込みます。指定しないビルドは、`telemetry_endpoint` を設定しない限り通信しません。

```powershell
$env:ANIMEMORIA_TELEMETRY_ENDPOINT = "https://<送り先のホスト>"
```

```powershell
cargo build --release
```

## Windows の配布パッケージ
インストーラの作成には Inno Setup 6 が必要です。

```powershell
winget install --id JRSoftware.InnoSetup -e
```

PowerShell 7 で実行すると、`dist` に次の 2 つができます。

- `Animemoria-v<バージョン>-windows-x64.zip` (ポータブル版)
- `Animemoria-v<バージョン>-windows-x64-setup.exe` (インストーラ)

```powershell
./packaging/windows/package.ps1
```

| 引数 | 内容 |
| --- | --- |
| `-OutDir <dir>` | 出力先 |
| `-TelemetryEndpoint <url>` | 組み込む統計の送り先。指定しないときは環境変数 `ANIMEMORIA_TELEMETRY_ENDPOINT` を使います |
| `-FfmpegPath <file>` | 同梱する `ffmpeg.exe`。単体で動く静的リンク版を指定します |
| `-FfmpegLicense <file>` | `FFMPEG-LICENSE.txt` として同梱する `ffmpeg` のライセンス文 |
| `-IsccPath <file>` | 使う `ISCC.exe`。指定しないときは `PATH` と Inno Setup 6 の既定のインストール先から探し、見つからなければ止まります |
| `-SkipInstaller` | ポータブル版だけを作ります |

`-FfmpegLicense` のファイルには、LGPL の本文に加えて、同梱する FFmpeg のバージョン、入手元、公式ソースの URL を書きます。

```powershell
./packaging/windows/package.ps1 -TelemetryEndpoint "https://<送り先のホスト>"
```

## macOS の配布パッケージ
実行すると、`dist` に `Animemoria-v<バージョン>-macos-<arch>.dmg` ができます。`<arch>` は実行した Mac の `arm64` か `x64` です。

イメージを開くと `Animemoria.app` と `Applications` が並び、`Animemoria.app` を `Applications` へドラッグして導入します。拡張機能、文書、ライセンスは `Animemoria.app/Contents/Resources` に入ります。

作成中は Finder がウィンドウを開きます。実行するターミナルに Finder の操作を許可し、`Animemoria` という名前のボリュームは取り出しておきます。

アイコンとイメージの背景は、SVG を変更したあとに次のコマンドで作り直します。`rsvg-convert` が必要です。

```bash
./packaging/render-icons.sh
```

`ffmpeg` を同梱するには、LGPL 版の `ffmpeg` を作ってから指定します。`dist/ffmpeg` に `ffmpeg` と `FFMPEG-LICENSE.txt` ができます。Intel の Mac では `nasm` が必要です。

```bash
./packaging/macos/build-ffmpeg.sh
```

```bash
./packaging/macos/package.sh --ffmpeg dist/ffmpeg/ffmpeg --ffmpeg-license dist/ffmpeg/FFMPEG-LICENSE.txt
```

同梱版の `ffmpeg` は AV1 の動画を読めません。

| 引数 | 内容 |
| --- | --- |
| `--out-dir <dir>` | 出力先 |
| `--telemetry-endpoint <url>` | 組み込む統計の送り先。指定しないときは環境変数 `ANIMEMORIA_TELEMETRY_ENDPOINT` を使います |
| `--ffmpeg <file>` | 同梱する `ffmpeg`。単体で動く静的リンク版を指定します |
| `--ffmpeg-license <file>` | `legal/FFMPEG-LICENSE.txt` として同梱する `ffmpeg` のライセンス文 |
| `--sign <identity>` | 署名に使う Developer ID。指定しないときは ad-hoc 署名になります |

```bash
./packaging/macos/package.sh --telemetry-endpoint "https://<送り先のホスト>"
```

## 集計サーバー
`server/` は Cloudflare Workers と D1 で動きます。以下は `server` フォルダで実行します。

### ローカルで起動
```powershell
npx wrangler d1 migrations apply animemoria-telemetry --local
```

```powershell
npx wrangler dev --var IP_HASH_SALT:local
```

アプリの `telemetry_endpoint` に、表示された `http://127.0.0.1:<ポート>` を指定します。

アプリからの送信、記録、削除をまとめて確かめるには、リリースビルドの後に実行します。

```powershell
npm run test:e2e
```

### 公開
1. データベースを作ります。

```powershell
npx wrangler d1 create animemoria-telemetry
```

2. `wrangler.toml` を `wrangler.production.toml` にコピーし、表示された `database_id` を書きます。このファイルはコミットしません。
3. 表の作成、秘密の値の登録、公開の順に実行します。

```powershell
npx wrangler d1 migrations apply animemoria-telemetry --remote --config wrangler.production.toml
```

```powershell
npx wrangler secret put IP_HASH_SALT --config wrangler.production.toml
```

```powershell
npx wrangler deploy --config wrangler.production.toml
```

受け付ける件数の上限は `EVENTS_PER_ID_PER_HOUR` と `EVENTS_PER_IP_PER_HOUR` で変えます。90 日を超えた記録は、毎日の定時実行で件数にまとめてから消します。

### 集計
10 人未満の作品と場面は出ません。

```powershell
npx wrangler d1 execute animemoria-telemetry --remote --config wrangler.production.toml --file queries/top_works.sql
```

```powershell
npx wrangler d1 execute animemoria-telemetry --remote --config wrangler.production.toml --file queries/top_scenes.sql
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
