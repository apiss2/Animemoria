# 設定と保存先

## 設定画面
| 項目 | 内容 |
| --- | --- |
| 保存先 | 画像と動画を保存するフォルダ。入力するか、「選択…」で選びます |
| 比率 | 撮影の切り出し方 (自動 / 16:9 / 4:3 / なし) |
| 外観 | ライト / ダーク (初期値) |
| 撮影後に編集 | 撮影するたびに編集画面を開く |
| 保存時に元をゴミ箱へ | 撮影を編集して保存した後、元のファイルをゴミ箱へ移動する (初期値はオン) |
| コマ選択範囲 | スクリーンショットを差し替えられる前後の秒数 (0.5 / 1 (初期値) / 2 / 3 秒) |
| リプレイ長 | リプレイで保存する秒数 (5〜60) |
| ビットレート | 動画の画質 (12 / 16 / 24 / 36 / 50 Mbps) |
| 匿名統計を送信 | 撮影した場面の匿名の統計を送る (初期値はオン) |
| スクリーンショット / リプレイ保存 | ショートカット。ボタンを押してから、使うキーを押します。`Esc` で取り消します。入力を待つ間、ショートカットは働きません |

項目は「撮影・録画」「ショートカット」「一般」に分かれています。変更はすぐに反映されます。保存先の入力は、`Enter` を押すか入力欄を離れると反映されます。「初期値に戻す」はすべての項目を初期値にします。

ショートカットには、`Ctrl`、`Alt` (macOS は `Option`)、`Command` のいずれかを含めます。`F1`〜`F24` は単独でも使えます。`Shift` と数字や記号の組み合わせは、画面からは登録できません。`settings.toml` に書いてください。

他のアプリが使用中のショートカットは登録できず、通知されます。

録画中にビットレートを変えると、録画を保存して終えます。

## 匿名統計の送信
初期値はオンで、設定画面の「匿名統計を送信」でオフにできます。オンの間は、dアニメストアで作品と再生位置が分かった撮影 (編集して保存したものを含む) について、次の項目だけを送ります。

- 作品名と話数
- 再生位置 (5 秒刻み) と撮影した時刻 (1 時間刻み)
- サービス、撮影の種類、判定の確かさ、アプリの版
- 端末で作る鍵から決まる匿名の ID

画像、動画、音声、URL、ファイルの場所、ウィンドウの題名は送りません。送れない間の分は 7 日まで持ち、つながると送ります。送り先が設定されていなければ、通信しません。

送ったデータは次のコマンドで消せます。先に「匿名統計を送信」をオフにしてください。オンのままだと、以後の撮影は新しい ID で送られます。

```powershell
animemoria-daemon --delete-telemetry
```

消えるのは 90 日以内の記録です。それより前の分は、ID を持たない件数としてだけ残ります。

## settings.toml
常駐の停止中に編集してください。次の起動で反映されます。知らないキーや範囲外の値があると、起動できません。

| キー | 値 | 初期値 |
| --- | --- | --- |
| `save_root` | フォルダ名またはフルパス。フォルダ名はピクチャの中に作ります | `"Animemoria"` |
| `delay_seconds` | スクリーンショットで遡る秒数 (0〜0.5) | `0.15` |
| `replay_seconds` | リプレイで保存する秒数 (5〜60) | `15` |
| `record_lead_seconds` | 録画の始点を遡る秒数 (0〜10) | `0` |
| `candidate_seconds` | 差し替えられる前後の秒数 (`0.5` / `1.0` / `2.0` / `3.0`) | `1.0` |
| `delete_source_on_save` | 編集して保存した後に元をゴミ箱へ移動 (`true` / `false`) | `true` |
| `bitrate_mbps` | 動画のビットレート (`12` / `16` / `24` / `36` / `50`) | `16` |
| `aspect` | `"auto"` / `"wide"` / `"standard"` / `"uncropped"` | `"auto"` |
| `edit_mode` | `"later"` / `"immediately"` (撮影後に編集) | `"later"` |
| `theme` | `"light"` / `"dark"` | `"dark"` |
| `telemetry_enabled` | 匿名統計の送信 (`true` / `false`) | `true` |
| `telemetry_endpoint` | 統計の送り先。`https://` の URL、または `http://127.0.0.1` / `http://localhost` (パスは付けません) | なし (配布版に組み込まれた送り先) |
| `shortcuts` | `screenshot` と `save_replay` のキー。同じキーは割り当てられません | 下の例 |

`shortcuts` を書くときは、両方を指定します。

```toml
[shortcuts]
screenshot = "Ctrl+Shift+S"
save_replay = "Ctrl+Shift+R"
```

macOS の初期値は `Cmd+Shift+S` と `Cmd+Shift+R` です。

## 保存先

### Windows
| 内容 | 場所 |
| --- | --- |
| 画像と動画 | `ピクチャ\Animemoria\<作品名>` |
| 設定 | `%APPDATA%\Animemoria\settings.toml` |
| 履歴 | `%LOCALAPPDATA%\Animemoria\history.db` |
| 撮影の前後のコマ | `%LOCALAPPDATA%\Animemoria\cache` |
| ログ | `%LOCALAPPDATA%\Animemoria\logs` |

### macOS
| 内容 | 場所 |
| --- | --- |
| 画像と動画 | `~/Pictures/Animemoria/<作品名>` |
| 設定 | `~/Library/Application Support/Animemoria/settings.toml` |
| 履歴 | `~/Library/Application Support/Animemoria/history.db` |
| 撮影の前後のコマ | `~/Library/Application Support/Animemoria/cache` |
| ログ | `~/Library/Application Support/Animemoria/logs` |

- 作品が分からない場合は、日付 (`2026-01-31` の形) のフォルダに保存します。
- ファイル名は `第03話_12m34s_20260131-213045.png` の形で、話数・再生位置・撮影日時の順です。分からない項目は省きます。再生位置が 1 時間以上のときは `1h05m23s` の形です。同じ名前があれば末尾に `-2`、`-3` を付けます。
- 撮影の前後のコマは、20 件・2GB・7 日を超えると古いものから消えます。
- ログは 7 日分を残します。

## 起動オプション
| コマンド | 動作 |
| --- | --- |
| `animemoria-daemon --home <dir>` | 設定・データ・画像をすべて `<dir>` の中の `config`・`data`・`pictures` に置く (ブラウザ拡張機能との接続は登録しません) |
| `animemoria-daemon --delete-telemetry` | 送った統計データを消す (`--home <dir>` を併用できます) |
| `animemoria-ui --settings` | 設定画面を開く |
| `animemoria-ui --edit <id\|path>` | 撮影の番号かファイルを指定して、編集画面を開く |

`animemoria-ui` は常駐の起動中に使います。
