# git 整理ログ 2026-12-12

## 基準

- 開始時 `main` = `a016786849bb07b57a8bbaba5c191477357bc113`
- 作業ツリー clean、`cargo test --lib` 474 passed / clippy 0
- bundle: `~/Closet/kuguri/backup/kuguri-preclean-20261212.bundle`
- 参照一覧: `~/Closet/kuguri/backup/refs-before.txt`（refs 34 + main SHA 1行）

## §3-0 棚卸し（要約）

- `git clean -ndx`: `target/` のみ
- ブランチ: `main` と `backup/pre-email-rewrite`（6f7e819）
- タグ: `archive/pre-squash`（lightweight）+ 上流 `v0.1.0`〜`v0.10.1` 16個（annotated, tagger Josh Rotenberg）
- stash なし、worktree は main のみ
- remote: origin（HHKK0127/Kuguri, SSH）、upstream（joshrotenberg/mcp-proxy, HTTPS）
- 著者（--all）: HHKK0127、joshrotenberg@gmail.com、bots、noreply@github.com、local@localhost
  - `local@localhost` の出所は `backup/pre-email-rewrite` と、タグが指す fork 旧コミット（main には無い）
- 500KB 超 blob: なし
- `git fsck`: `missing tree 4b825dc…`（空ツリー）を1件。`git mktree < /dev/null` で書き戻し、解消

## §3-1 安全網

- bundle 1.8M、`git bundle verify` OK（complete history）
- refs-before.txt 保存

## 削除した参照

| 種別 | 名前 | SHA |
|---|---|---|
| branch | backup/pre-email-rewrite | 6f7e81912c99ec82108c84d09a0322353c2f4b53 |
| tag (local) | archive/pre-squash | e87dfc3 |
| tag (local) | v0.1.0 … v0.10.1（16個） | 各タグの commit |
| tag (origin) | archive/pre-squash | 同上 |
| branch (origin) | dependabot/cargo/rust-dependencies-d0bf653e92 | fb8352a（open PR なしを API で確認） |

`target/` も `git clean -fdx` で削除（再ビルドで復元）。

## §3-6 前後

| 項目 | 前 | 後 |
|---|---|---|
| size-pack | 1.99 MiB | **1.81 MiB** |
| garbage | 0 bytes | 0 bytes |
| count | 274 / in-pack 2207 | 0 / in-pack（gc 後） |
| `git show-ref` | 34 | **16** |
| `git fsck` | missing tree 1件 | **exit 0**（再発なし） |

`git gc` は警告・`.git/gc.log` なし。

## 残したもの

- `upstream/*` の remote-tracking 参照（上流 main、release-plz、dependabot 等）
  - 理由: `git diff upstream/v0.10.1..main` の再取得元。タグは `git fetch upstream --tags` で復活する
- `origin/main`（先端 `a016786`）

## §3-7

- `.gitignore` に `*.profraw` / `*.orig` / `*.rej` / `.DS_Store` / `*.bundle` を追記（`/target` は既存）
- `user.email` = `HHKK0127@users.noreply.github.com` を確認
- `.git/hooks/pre-push` 実行可能を確認、`scripts/check-pii.sh` は `pii-ok`
- コミット `d710a76 chore: gitignore とローカル設定の衛生`（**未 push**）

## 受入

- `git log main --format='%ae%n%ce' | sort -u` → `HHKK0127@users.noreply.github.com` のみ
- `git ls-remote --heads --tags origin` → `refs/heads/main` のみ
- `git tag` → 空
- `git rev-parse main` → `a016786…`（不変）
- bundle verify → OK
