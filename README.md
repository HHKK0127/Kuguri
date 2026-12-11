# kuguri

[English](#kuguri) | [日本語](#kuguri-日本語)

A small side gate for your MCP servers. **Closed by default. Opens only when you pass through.**

kuguri is an MCP gateway that keeps registered servers off until you need them, then closes them again. One endpoint in front of many servers, with quarantine, on-demand tool exposure, and an optional JavaScript execution surface.

Derived from [mcp-proxy](https://github.com/joshrotenberg/mcp-proxy) by Josh Rotenberg. See [NOTICE](NOTICE).

> **Status: v0.1.0 — Phase 0 complete.** It aggregates and proxies correctly today. The closed-by-default behaviour, quarantine, and Code Mode are not implemented yet; see [Status](#status).

## Why

Registering ten MCP servers directly puts hundreds of tool schemas into every conversation. Adding a server costs context even on days you never call it.

kuguri narrows that to four things:

1. **One entry instead of N.** Your client config and connection list stop growing.
2. **Lazy start and idle reaping.** Servers spawn on first use and are closed after 30 idle minutes.
3. **Quarantine.** A server's tool definitions are hashed; a change needs re-approval before it runs.
4. **A narrow tool surface.** Five meta-tools by default, with every backend tool reachable by name.

The name is *kuguri-do* (くぐり戸), a small gate in a garden wall that stays shut.

## How it works

```
client ──► kuguri (127.0.0.1) ──► backends
                 │
                 ├─ visibility  one predicate for list and call
                 ├─ state       enabled / disabled, quarantine hashes
                 └─ sandbox     optional JS execution surface
```

Backends are declared in a config file. Whether each one is open lives in a separate state file, so editing config and toggling at runtime never fight over the same bytes.

## Security model

Built on mcp-proxy's posture, which kuguri keeps:

- Loopback binding by default. `0.0.0.0` is opt-in.
- Origin and Host validation on by default (DNS rebinding).
- Management needs a dedicated `security.admin_token`. No bearer fallback; unset means management is off.
- Inbound credentials are never forwarded upstream.
- Sessions are bound to a credential identity; a session ID alone is not enough.
- Diagnostic views are allowlist-based: URLs, headers, env values and arguments are redacted.
- HTTP backends follow same-origin redirects only.

Added by kuguri, and not yet built:

- `state.toml` checked for owner, mode `0600`, regular file, no symlink.
- Quarantine hashes cover transport, command, URL, argument list, env and header *keys*, filters and locked args — not secret values.
- The JS sandbox gets no network, no filesystem, and no credentials. Four independent caps: wall clock, call count, output bytes, memory.
- Tool descriptions are capped and prefixed with their backend name.

**The sandbox is not a boundary against JS engine bugs.** `rquickjs` runs in-process; one memory-safety bug in QuickJS takes the process with it. It stops runaway model code, not a compromised engine.

## Install

Not published yet. Build from source:

```
git clone https://github.com/HHKK0127/Kuguri
cd Kuguri
cargo build --release
```

Requires Rust 1.90+. Linux and WSL; Windows is out of scope for v0.1.

## Quick start

`kuguri.toml`:

```toml
[kuguri]
name = "local"
separator = "/"          # Phase 1 changes this to "__"

[kuguri.listen]
host = "127.0.0.1"
port = 8081

[security]
admin_token = "${KUGURI_ADMIN_TOKEN}"

[[backends]]
name = "venice"
transport = "http"
url = "https://mcp.venice.ai/mcp"
bearer_token = "${VENICE_API_KEY}"
```

Check it, then run it:

```
kuguri --config kuguri.toml --check
kuguri --config kuguri.toml
```

Point OpenCode at it:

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

Register kuguri **once** and leave it enabled. Individual servers are opened inside kuguri, not in the client config — otherwise there is nothing to aggregate.

`protocol: "legacy"` is recommended: OpenCode's 2026-07-28 path drops `list_changed` once the `subscriptions/listen` stream ends.

## Status

| Area | State |
|---|---|
| Aggregation, stdio/HTTP/WebSocket transports | works (upstream) |
| Per-backend resilience, filters, aliases, locked args | works (upstream) |
| Auth, RBAC, admin API, audit, metrics | works (upstream) |
| Session `tools/list_changed` delivery | **done** (Phase 0) |
| Rename to `kuguri`, XDG paths, NOTICE | partial |
| `state.toml`, quarantine, `E_DISABLED` | planned (Phase 2) |
| Lazy start, tool cache, idle reaping | planned (Phase 3) |
| `search` surface, `call` | planned (Phase 4) |
| Code Mode sandbox | planned (Phase 5) |

The config table is still `[proxy]` and the namespace separator is still `/`. Both change in Phase 1, and `--check` will fail with a migration hint.

## Roadmap

| Phase | Content |
|---|---|
| 0 | Session notifications |
| 1 | Rename, `[kuguri]`, `KUGURI_*`, `__` separator, migration errors |
| 2 | `state.toml`, quarantine, three-state lifecycle, admin/CLI |
| 3 | Lazy start, cache, idle reaping |
| 4 | `search` surface, `call` |
| 5 | Code Mode sandbox |
| 6 | Audit rotation, metrics, docs |

## Docs

- `~/Closet/kuguri/spec/spec-v0.4.md` — specification
- `~/Closet/kuguri/spec/safety-v0.6.md` — safety instructions
- `docs/` — upstream documentation, largely still accurate

Upstream differences: `git diff upstream/v0.10.1..main`.

## License

Apache-2.0 OR MIT, at your option. See [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT) and [NOTICE](NOTICE).

---

# kuguri（日本語）

[English](#kuguri) | [日本語](#kuguri-日本語)

MCPサーバーのための小さなくぐり戸。**普段は閉まっていて、通るときだけ開きます。**

kuguri は、登録済みのMCPサーバーを使うときまで閉じておき、使い終わればまた閉じるゲートウェイです。多数のサーバーの手前に1つのエンドポイントを置き、検疫・オンデマンドのツール公開・任意のJavaScript実行面を備えます。

[joshrotenberg/mcp-proxy](https://github.com/joshrotenberg/mcp-proxy) のフォークです。帰属は [NOTICE](NOTICE) を参照してください。

> **状態: v0.1.0 — Phase 0 完了。** 集約とプロキシは現時点で正しく動きます。「既定で閉じる」挙動、検疫、Code Mode は未実装です。[状態](#状態) を参照。

## なぜ

MCPサーバーを10個そのまま登録すると、毎回の会話に数百のツール定義が載ります。一度も呼ばない日でも、登録しているだけでコンテキストを食います。

kuguri はそれを4点に絞ります。

1. **N件を1件に** — クライアント設定と接続一覧が増えない
2. **遅延起動とアイドル回収** — 初回利用で起動し、30分使わなければ閉じる
3. **検疫** — ツール定義をハッシュ化し、変更時は再承認が要る
4. **狭い公開面** — 既定は5つのメタツール。個別ツールは名前で到達できる

名前は「くぐり戸」から。庭の塀にある、閉じたままの小さな門です。

## 仕組み

```
クライアント ──► kuguri (127.0.0.1) ──► バックエンド
                     │
                     ├─ visibility  一覧と呼び出しで同一の述語
                     ├─ state       有効/無効、検疫ハッシュ
                     └─ sandbox     任意のJS実行面
```

バックエンドは設定ファイルに定義します。開閉の状態は別の状態ファイルに置きます。設定の編集と実行中のトグルが同じバイトを奪い合わないようにするためです。

## セキュリティモデル

mcp-proxy の姿勢を土台にし、維持します。

- 既定はループバックバインド。`0.0.0.0` は明示時のみ
- Origin / Host 検証が既定オン（DNSリバインディング対策）
- 管理には専用の `security.admin_token` が必須。ベアラへのフォールバック無し。未設定なら管理ごと無効
- 受信したクレデンシャルを上流へ転送しない
- セッションはクレデンシャル同一性に束縛。セッションIDだけでは足りない
- 診断ビューは許可リスト方式。URL・ヘッダ・環境変数・引数は伏せる
- HTTPバックエンドは同一オリジンリダイレクトのみ追従

kuguri が足すもの（未実装）。

- `state.toml` の所有者・`0600`・通常ファイル・非シンボリックリンクを検査
- 検疫ハッシュは transport・command・URL・引数・env とヘッダの**キー**・フィルタ・locked_args を含む。秘密の値は含めない
- JSサンドボックスはネットワークもFSもクレデンシャルも持たない。時間・回数・出力・メモリの4軸で独立に縛る
- ツール説明文は長さを切り、バックエンド名を前置する

**サンドボックスはJSエンジンの脆弱性に対する境界ではありません。** `rquickjs` はインプロセスで動くので、QuickJS のメモリ安全性バグ1つでプロセスごと落ちます。止められるのはモデルコードの暴走であって、エンジンの侵害ではありません。

## インストール

未公開です。ソースからビルドしてください。

```
git clone https://github.com/HHKK0127/Kuguri
cd Kuguri
cargo build --release
```

Rust 1.90 以上。Linux と WSL が対象で、Windows は v0.1 では範囲外です。

## クイックスタート

`kuguri.toml`:

```toml
[kuguri]
name = "local"
separator = "/"          # Phase 1 で "__" に変わります

[kuguri.listen]
host = "127.0.0.1"
port = 8081

[security]
admin_token = "${KUGURI_ADMIN_TOKEN}"

[[backends]]
name = "venice"
transport = "http"
url = "https://mcp.venice.ai/mcp"
bearer_token = "${VENICE_API_KEY}"
```

検証してから起動します。

```
kuguri --config kuguri.toml --check
kuguri --config kuguri.toml
```

OpenCode から接続します。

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

kuguri は**1回だけ**登録し、有効なままにします。個別サーバーの開閉はクライアント設定ではなく kuguri 側で行います。クライアント側で切ると、集約する意味がなくなります。

`protocol: "legacy"` を推奨します。OpenCode の 2026-07-28 経路は `subscriptions/listen` が切れると `list_changed` を止めるためです。

## 状態

| 領域 | 状態 |
|---|---|
| 集約、stdio/HTTP/WebSocket | 動作（上流） |
| バックエンド単位の耐性、フィルタ、別名、locked_args | 動作（上流） |
| 認証、RBAC、管理API、監査、メトリクス | 動作（上流） |
| セッションへの `tools/list_changed` 配送 | **完了**（Phase 0） |
| `kuguri` へのリネーム、XDGパス、NOTICE | 一部 |
| `state.toml`、検疫、`E_DISABLED` | 予定（Phase 2） |
| 遅延起動、ツールキャッシュ、アイドル回収 | 予定（Phase 3） |
| `search` 面、`call` | 予定（Phase 4） |
| Code Mode サンドボックス | 予定（Phase 5） |

設定テーブルはまだ `[proxy]`、区切りはまだ `/` です。どちらも Phase 1 で変わり、`--check` は移行手順を添えて落とします。

## ロードマップ

| Phase | 内容 |
|---|---|
| 0 | セッション通知 |
| 1 | リネーム、`[kuguri]`、`KUGURI_*`、`__` 区切り、移行エラー |
| 2 | `state.toml`、検疫、3状態、管理API/CLI |
| 3 | 遅延起動、キャッシュ、アイドル回収 |
| 4 | `search` 面、`call` |
| 5 | Code Mode サンドボックス |
| 6 | 監査ローテーション、メトリクス、ドキュメント |

## ドキュメント

- `~/Closet/kuguri/spec/spec-v0.4.md` — 仕様
- `~/Closet/kuguri/spec/safety-v0.6.md` — 安全指示書
- `docs/` — 上流のドキュメント。概ね有効です

上流との差分: `git diff upstream/v0.10.1..main`

## ライセンス

Apache-2.0 または MIT（選択可）。[LICENSE-APACHE](LICENSE-APACHE)、[LICENSE-MIT](LICENSE-MIT)、[NOTICE](NOTICE) を参照してください。
