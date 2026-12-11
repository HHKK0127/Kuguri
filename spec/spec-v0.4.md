# kuguri 実装指示書 v0.4

- 日付: 2026-12-11
- 状態: 確定
- 上位: v0.3（OpenCode 非依存の仕様）、v0.2（命名）、v0.1（初版）
- 規範キーワードは RFC 2119 準拠（〜しなければならない / 〜すべき / 〜してもよい）

## 0. この文書の使い方

これは実装者向けの指示書であり、同時に受け入れ基準である。§3 の絶対規則と §20 の決定事項は交渉不可。§21 は将来項目で、初版では実装しない。

作業前に §18 の Phase 0 から順に進め、各 Phase のゲートを通してから次へ移ること。

## 1. プロジェクト概要

`kuguri`（くぐり戸）は、登録済み MCP サーバーを普段は閉じておき、通るときだけ開けるゲートウェイ。Rust 製。`joshrotenberg/mcp-proxy` v0.10.1 のフォーク。

価値は次の4点に限定する。

1. **N エントリを1エントリに畳む** — ホスト設定と接続一覧の肥大を止める
2. **起動の遅延と回収** — 接続時に全サーバーを spawn しない
3. **検疫** — ツール定義のハッシュ承認。ホストに無い機能
4. **`search` 面によるコンテキスト削減** — 列挙を数ツールに固定する

「入切」単体は価値ではない。ホスト側にも同種の機能があるため、上の4点で説明できない機能は足さない。

## 2. ホスト前提（OpenCode）

唯一の想定ホストは OpenCode。以下は実装判断の根拠になる。

| 事実 | 帰結 |
|---|---|
| `codemode` が既定 `true`。全ツールを `tools.<server>.<tool>()` として JS から呼ばせる | kuguri の `execute` は二重サンドボックスになる。既定オフ |
| ツール名を `<server>_<tool>` に正規化し、`[A-Za-z0-9_-]` 以外を `_` に置換 | ワイヤ名は接頭辞なし。`__` は保存される |
| `disabled: true` をネイティブに持つ | kuguri の `enabled` は内側に限定する |
| `ToolListChangedNotificationSchema` を受け再列挙するが、**モデルのツール表は更新されない**（#64117） | 同一セッション内の反映を期待しない |
| 2026-07-28 で `subscriptions/listen` が切れると通知が止まる（#66072） | `protocol: "legacy"` を推奨 |
| 既定タイムアウト `startup` 30s / `catalog` 30s / `execution` 12h | 列挙は絶対に起動を待たない |
| `_meta["ai.opencode/sessionID"]` を送る | アイドル計測のキーに使う |
| `pool` 既定 true（remote） | セッションIDが無い場合はバックエンド単位へフォールバック |

## 3. 絶対規則

- R1. `tools/list` は起動を待ってはならない。キャッシュのみで応答する
- R2. 一覧のフィルタ述語と呼び出しの認可述語は同一実装でなければならない
- R3. 上流の失敗・タイムアウト・無効化は `isError: true` で返す。JSON-RPC エラーにしてはならない
- R4. `inputSchema` を改変してはならない。名前空間の付与のみ
- R5. サンドボックスは net / fs に直接触れてはならない
- R6. 設定は定義、状態は入切のみを持つ
- R7. 既定は全バックエンド無効。明示しない限り開かない
- R8. 上流の既存機能（レート制限、サーキットブレーカ、リトライ、ミラー、カナリア）を削ってはならない
- R9. `enabled` キーを設定ファイルに置いてはならない

## 4. 命名

### 4.1 識別子

| 対象 | 値 |
|---|---|
| クレート / バイナリ | `kuguri` |
| サンドボックスヘルパ | `kuguri-exec` |
| MCP サーバー名 | `kuguri` |
| 予約バックエンド名 | `kuguri` |
| 環境変数接頭辞 | `KUGURI_` |
| 管理トークン | `KUGURI_ADMIN_TOKEN` |
| 設定 | `$XDG_CONFIG_HOME/kuguri/kuguri.toml` |
| 状態 | `$XDG_STATE_HOME/kuguri/state.toml` |
| 監査 | `$XDG_STATE_HOME/kuguri/audit.jsonl` |
| キャッシュ | `$XDG_CACHE_HOME/kuguri/tools/` |

### 4.2 規範

- N1. ワイヤ名に接頭辞を付けない。ホストがサーバー名を前置する
- N2. `mcp-proxy` の名称は設定の後方互換のためだけに残す
- N3. 状態は state 配下（XDG）
- N4. メタツールとバックエンドツールは名前空間を共有しない
- N5. バックエンド名に `kuguri` を禁止

### 4.3 名前空間

- メタツール（ワイヤ名）: `search` / `describe` / `call` / `similar` / `categories` / `execute`
- OpenCode 表示: `kuguri_search` など
- バックエンドツール: `{backend}__{tool}` → 表示 `kuguri_{backend}__{tool}`
- 元名に `__` を含む場合 `_` 1個へ縮約
- 許可文字以外は `_` へ置換
- 縮約後に衝突したら起動停止（連番付与はしない）
- `{backend}__{tool}` が 64 文字超で警告、`mcp__kuguri__{...}` が 128 文字超で起動エラー（他ホスト用。OpenCode には上限なし）

### 4.4 ライセンス

`LICENSE-APACHE` / `LICENSE-MIT` を保持。`NOTICE` に mcp-proxy 由来の帰属を記載。`description` に "derived from mcp-proxy" を残す。MIT の帰属表示は消せない。

## 5. ファイル構成

新規は `src/surface.rs` / `src/state.rs` / `src/quarantine.rs` / `src/notify.rs` / `src/code/`。改変は `config.rs` / `proxy.rs` / `reload.rs` / `admin.rs` / `filter.rs` / `discovery.rs` / `audit.rs` / `main.rs`。

上流差分を小さく保つため、新機能は新規ファイルに閉じ、改変は呼び出し1行に留めること。`git remote upstream` を維持する。

## 6. 設定

### 6.1 `[kuguri]`

`name`（既定 `kuguri`）、`hot_reload`（既定 true）。

### 6.2 `[kuguri.listen]`

`host` 既定 `127.0.0.1`、`port` 必須。

### 6.3 `[kuguri.exposure]`

| キー | 型 | 既定 |
|---|---|---|
| `default_surface` | enum | `search` |
| `code.enabled` | bool | `false` |
| `code.max_timeout_ms` | u32 | 120000 |

### 6.4 `[[backends]]`

| キー | 型 | 既定 | 必須 | 制約 |
|---|---|---|---|---|
| `name` | string | — | ○ | `^[a-z0-9][a-z0-9_-]{0,31}$`、一意、`kuguri` 予約 |
| `transport` | enum | — | ○ | `stdio`/`http`/`websocket`/`wasm` |
| `command`/`args`/`env` | — | — | stdio | — |
| `url` | string | — | http/ws | — |
| `scopes` | string[] | `["*"]` | — | glob |
| `expose_tools`/`hide_tools` | string[] | `[]` | — | 排他 |
| `cost.list_tokens` | u32 | 0 | — | 順位重み |
| `idle_timeout_sec` | u32 | 1800 | — | 0=回収しない、最大 86400 |

`enabled` を書いたら検証エラー（R9）。

### 6.5 面の解決順

1. `security.tokens[].surface`
2. `[kuguri.exposure].default_surface`

`code` は `code.enabled=true` のときのみ指定可。false で指定したら 422。

### 6.6 実効可視（単一関数）

以下を全て満たす場合のみ実効可視。

1. トークンの `scopes` がいずれかのバックエンド `scopes` にマッチ
2. バックエンドが `enabled`
3. 検疫が承認済み
4. `expose_tools`/`hide_tools` を通る

## 7. 状態と検疫

### 7.1 `state.toml`

```toml
[enabled]
zword = true

[approved.zword]
hash = "sha256:..."
at = "2026-12-11T22:40:00+09:00"
```

- 未記載 = false
- 原子的書込（temp → fsync → rename）
- 設定から消えたキーは孤児として警告、`--prune` でのみ削除
- `hash` はバックエンドの正規化済みツール定義全体の SHA-256

### 7.2 検疫

- `enable` 時にハッシュを計算し `approved` へ記録
- 起動時に不一致なら `review_required` へ遷移し、呼び出しは `E_DEFINITION_CHANGED`
- `kuguri approve <name>` で現ハッシュを承認
- `hide_destructive` / `read_only_only` もハッシュ対象に含める

## 8. ライフサイクル

### 8.1 遷移表

| From | イベント | ガード | To | 副作用 |
|---|---|---|---|---|
| Disabled | enable | 存在する | Armed | ハッシュ記録、キャッシュ投入、通知 |
| Armed | `tools/call` | 実効可視 | Running | 起動・初期化 |
| Armed | ハッシュ不一致 | — | review_required | 通知 |
| review_required | approve | — | Armed | ハッシュ更新、通知 |
| Running | 呼び出し完了 | — | Running | 最終使用時刻更新 |
| Running | `idle_timeout` 経過 | `inflight==0` | Armed | 切断、通知 |
| Running | disable | — | Disabled | ドレイン後切断、通知 |
| 任意 | 設定から削除 | — | Disabled | 孤児警告 |

### 8.2 規則

- Armed→Running の同時要求は単一の初期化に合流する
- 起動失敗は Armed に戻し、指数バックオフ（1s→最大 60s）
- `idle_timeout` はツール呼び出しでのみリセット。`search`/`describe`/`similar`/`categories` では延命しない
- タイマーは `_meta["ai.opencode/sessionID"]` 単位。ID が無い、または `pool` 共有時はバックエンド単位へフォールバック

## 9. 面

### 9.1 direct

実効可視な全ツールを列挙。

### 9.2 search（既定）

`search` / `describe` / `call` / `similar` / `categories` のみ列挙。個別ツールは `call` または名前直接で呼べる。

`call` の引数: `{ ref: string, args?: object, allow_autostart?: bool }`。

### 9.3 code

`search` / `execute` のみ。個別ツールは `execute` 内からのみ呼べる。

`search` と code 内の `kuguri.search()` は同一エンジンでなければならない。BM25 索引・スコアリング・認可判定を共有する。

## 10. Code Mode

OpenCode では既定で不要。`codemode: false` のとき、および他ホスト向けに提供する。

### 10.1 `execute`

```
code: string (必須, 1..65536)
timeout_ms: int (1000..max_timeout_ms, 既定 30000)
max_tool_calls: int (1..50, 既定 50)
allow_autostart: bool (既定 false)
```

コードは `(async () => { ... })()` で包む。`return` 値が結果。

### 10.2 サンドボックス API

```js
kuguri.search(query, k?) -> Promise<Hit[]>
kuguri.describe(id) -> Promise<Schema>
kuguri.call(id, args?) -> Promise<any>
console.log(...args)
```

- 利用可: ECMAScript 組込
- 利用不可: `fetch` / `setTimeout` / `require` / `process` / FS
- 逐次実行。並列は `Promise.all` のみ
- `kuguri.call` は §6.6 の述語を通す

### 10.3 戻り値

```json
{"ok":true,"result":{},"logs":[],"calls":[{"tool":"","ms":0,"ok":true}],"truncated":false,"duration_ms":0}
```

`calls` は必須。

### 10.4 上限

| 項目 | 値 |
|---|---|
| 実行時間 | 既定 30000ms / 最大 `max_timeout_ms` |
| 呼び出し回数 | 既定 50 |
| 出力合計 | 32768 バイト |
| result 単体 | 16384 バイト |
| メモリ | 256 MiB |
| トークンあたり同時実行 | 2 |

超過は切り詰め、`truncated:true` と `…[truncated N bytes]`。時間・回数超過は `isError`。

### 10.5 ランタイム

`rquickjs`。`set_interrupt_handler` でハードタイムアウト。`eval` 無効、`Intl` 無効。

## 11. 通知

enable / disable / Armed→Running / Running→Armed / approve / 設定変更 / キャッシュ更新で `notifications/tools/list_changed` を送る。

- 100ms デバウンス
- `capabilities.tools.listChanged: true` を宣言
- 同一セッション内の反映は期待しない。`search` 面なら名前直接で回避できる
- enable 直後は `/mcps` 再読込かセッション再開を案内

## 12. エラー

`isError:true` の本文は `[CODE] message`。`structuredContent` 対応ホストには `{code,message,backend?}` も返す。

| コード | 意味 |
|---|---|
| `E_DISABLED` | 無効 |
| `E_DEFINITION_CHANGED` | 定義変更・再承認待ち |
| `E_SCOPE` | スコープ外 |
| `E_UNKNOWN_TOOL` | 未定義 |
| `E_UPSTREAM` | 上流失敗 |
| `E_TIMEOUT` | タイムアウト |
| `E_LIMIT` | 上限超過 |
| `E_SYNTAX` | 構文エラー |
| `E_START` | 起動失敗 |

`E_DISABLED` の本文は次の形でなければならない。

```
[E_DISABLED] backend "zword" is not enabled.
  Run: kuguri enable zword
  Or pass allow_autostart: true to start it for this call.
```

`allow_autostart: true` のときのみ Armed へ昇格して応答する。

## 13. 管理 API と CLI

### 13.1 API

`KUGURI_ADMIN_TOKEN` 必須、`/admin` 配下。

| Method | Path |
|---|---|
| GET | `/admin/state` |
| POST | `/admin/backends/{name}/enable` |
| POST | `/admin/backends/{name}/disable` |
| POST | `/admin/backends/{name}/approve` |
| POST | `/admin/backends/{name}/warm` |

未知の名前は 404。設定ファイル所有チェックの対象外。

### 13.2 CLI

```
kuguri enable <name>
kuguri disable <name>
kuguri approve <name>
kuguri status [--json]
kuguri --check
kuguri --prune
```

`--check` は孤児キー、名前衝突、長さ超過、`code` 指定妥当性を検証し終了コード 1。

## 14. 監査

- JSONL、`$XDG_STATE_HOME/kuguri/audit.jsonl`
- 日次ローテーション `audit-YYYYMMDD.jsonl`
- 保持は 30 日かつ 200MB の厳しい方
- 記録: 時刻、トークン ID、セッション ID、面、バックエンド、ツール、所要時間、成否、終了理由、コード全文（`execute`）
- `bearer_token` / `headers` / 環境変数値をマスク

## 15. セキュリティ

- 既定 `127.0.0.1`
- サンドボックスへ認証情報を渡さない
- `code` 面トークンは `scopes` 明示を推奨
- 実行ごとに監査レコード

## 16. 非機能

- アイドル時メモリ: バックエンドあたり 2 MiB 以下
- Armed 状態の `tools/list`: p95 20ms
- 初回 `tools/call`: 3 秒以内
- 通知遅延: 200ms 以内

## 17. OpenCode セットアップ

```jsonc
{
  "mcp": {
    "servers": {
      "kuguri": {
        "type": "remote",
        "url": "http://127.0.0.1:8081/mcp",
        "headers": { "Authorization": "Bearer {env:KUGURI_TOKEN}" },
        "protocol": "legacy"
      }
    }
  }
}
```

`codemode` は既定 true のまま。`execute` を使う場合のみ `"codemode": false`。

**kuguri は常に1エントリだけ `disabled: false` で登録し、中身は kuguri 側で閉じておく。** 個別サーバーに OpenCode の `disabled` を使うと集約の意味が消える。

## 18. 実装手順

各 Phase のゲートを通してから次へ。ゲート未通過で先に進んではならない。

| Phase | 内容 | ゲート |
|---|---|---|
| 0 | 通知伝播の検証。tower-mcp の `add_backend`/`remove_backend` が `ToolsListChanged` を発行するか読む。無ければ自前ブロードキャストを実装 | inspector で enable/disable が開いたセッションに届く |
| 1 | リネーム。crate/bin/lib `kuguri`、`KUGURI_*`、`kuguri.toml`、メタツールのフラット化、区切り `__`、NOTICE | `cargo build` と全テスト通過。`/` 残存ゼロ |
| 2 | `state.toml`、検疫、`E_DISABLED`、3 状態、API/CLI | 再起動なしでトグルが効く。一覧から即消える |
| 3 | 遅延起動、キャッシュ、アイドル回収 | 起動時 spawn ゼロ。初回呼び出しで昇格。30 分で回収 |
| 4 | `surface.rs`、`search` 面、`call` | 列挙が 5 ツール固定。`call` で全ツール到達 |
| 5 | `code` 面と `rquickjs` サンドボックス | 2 ツール面で全機能到達。全異常系が `isError` |
| 6 | 監査、メトリクス、ドキュメント | 実行あたりの呼び出し数とトークン数が計測できる |

Phase 5 は省略可能。Phase 4 までで運用を開始してよい。

## 19. 受け入れ基準

- `tools/list` が一度も spawn しない（プロセス起動カウンタで検証）
- 一覧のフィルタと `call` の認可が同じ結果を返す（プロパティテスト）
- 構文エラー、無限ループ、51 回呼び出し、32KB 超、scope 外、disabled 直呼びが全て `isError` で返り、ターンが壊れない
- `E_DISABLED` の本文に実行可能なコマンドが入っている
- `--check` が孤児キー、衝突、長さ超過を検出して終了コード 1
- `direct` 面のトークン数が上流と一致する（回帰）
- `search` 面の初期トークン数が `direct` より十分小さい（実測して README に記載）

## 20. 決定事項

| # | 論点 | 決定 |
|---|---|---|
| 1 | `default_surface` | `search` |
| 2 | `idle_timeout` | 1800 秒、ツール呼び出しのみでリセット |
| 3 | 面の数 | 3 面維持、実装は search/code 共通 |
| 4 | `code.enabled` 既定 | false |
| 5 | disabled への直呼び | `E_DISABLED`、`allow_autostart` で明示時のみ昇格 |
| 6 | 監査保持 | 30 日かつ 200MB、日次ローテーション |
| 7 | Windows | 初版除外、`cfg` で隔離 |
| 8 | メタツールの名前空間 | フラット |
| 9 | バックエンド区切り | `__` |
| 10 | ワイヤ名の接頭辞 | なし。ホストが前置 |
| 11 | OpenCode での `code` 面 | 既定無効。`codemode: false` 時のみ |
| 12 | 二重トグル | OpenCode `disabled` は外側、kuguri `enabled` は内側 |
| 13 | `protocol` | `legacy` 推奨 |

## 21. 将来項目（初版では実装しない）

- `allow_autostart` の既定を true にするプロファイル
- Windows 対応
- OAuth 認可サーバー
- Web UI
- 検疫の差分ビュー（前回承認との差分表示）

## 22. mcp-warden の扱い

`git tag prototype` を打って開発停止。BM25 のスコアリングとハッシュ承認のロジックのみ移植する。移植後は参照しない。
