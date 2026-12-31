# 設定と保存先

## 設定画面
| 項目 | 内容 |
| --- | --- |
| 保存先 | 画像と動画を保存するフォルダ |
| 比率 | 撮影の切り出し方 (自動 / 16:9 / 4:3 / 切り出しなし) |
| 外観 | ライト (初期値) / ダーク |
| 撮影後に編集 | 撮影するたびに編集画面を開く |
| リプレイ長 | リプレイで保存する秒数 (5〜60) |
| ビットレート | 動画の画質 (12 / 16 / 24 / 36 / 50 Mbps) |
| スクショ / リプレイ保存 | ショートカット |

「適用」で反映します。「初期値に戻す」は入力欄を初期値にします。反映するには続けて「適用」を押します。

他のアプリが使用中のショートカットは登録できず、通知されます。

録画中にビットレートを変えると、録画を保存して終えます。

## settings.toml
常駐の停止中に編集してください。次の起動で反映されます。知らないキーや範囲外の値があると、起動できません。

| キー | 値 | 初期値 |
| --- | --- | --- |
| `save_root` | フォルダ名またはフルパス。フォルダ名はピクチャの中に作ります | `"Animemoria"` |
| `delay_seconds` | スクリーンショットで遡る秒数 (0〜0.5) | `0.15` |
| `replay_seconds` | リプレイで保存する秒数 (5〜60) | `15` |
| `record_lead_seconds` | 録画の始点を遡る秒数 (0〜10) | `0` |
| `bitrate_mbps` | 動画のビットレート (`12` / `16` / `24` / `36` / `50`) | `16` |
| `aspect` | `"auto"` / `"wide"` / `"standard"` / `"uncropped"` | `"auto"` |
| `edit_mode` | `"later"` / `"immediately"` (撮影後に編集) | `"later"` |
| `theme` | `"light"` / `"dark"` | `"light"` |
| `shortcuts` | `screenshot` と `save_replay` のキー。同じキーは割り当てられません | 下の例 |

`shortcuts` を書くときは、両方を指定します。

```toml
[shortcuts]
screenshot = "Ctrl+Shift+S"
save_replay = "Ctrl+Shift+R"
```

## 保存先

### Windows
| 内容 | 場所 |
| --- | --- |
| 画像と動画 | `ピクチャ\Animemoria\<作品名>\<話数>` |
| 設定 | `%APPDATA%\Animemoria\settings.toml` |
| 履歴 | `%LOCALAPPDATA%\Animemoria\history.db` |
| 撮影の前後 0.5 秒 | `%LOCALAPPDATA%\Animemoria\cache` |
| ログ | `%LOCALAPPDATA%\Animemoria\logs` |

### macOS
| 内容 | 場所 |
| --- | --- |
| 画像と動画 | `~/Pictures/Animemoria/<作品名>/<話数>` |
| 設定 | `~/Library/Application Support/Animemoria/settings.toml` |
| 履歴 | `~/Library/Application Support/Animemoria/history.db` |
| 撮影の前後 0.5 秒 | `~/Library/Application Support/Animemoria/cache` |
| ログ | `~/Library/Application Support/Animemoria/logs` |

- 話数が分からない場合は `<作品名>`、作品が分からない場合は日付 (`2026-01-31` の形) のフォルダに保存します。
- 撮影の前後 0.5 秒は、20 件・2GB・7 日を超えると古いものから消えます。
- ログは 7 日分を残します。

## 起動オプション
| コマンド | 動作 |
| --- | --- |
| `animemoria-daemon --home <dir>` | 設定・データ・画像をすべて `<dir>` の中の `config`・`data`・`pictures` に置く |
| `animemoria-ui --settings` | 設定画面を開く |
| `animemoria-ui --edit <id\|path>` | 撮影の番号かファイルを指定して、編集画面を開く |

`animemoria-ui` は常駐の起動中に使います。
