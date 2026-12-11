# kuguri 安全・実装指示書 v0.9

- 日付: 2026-12-11
- 上位: safety-v0.8（§11 並行作業規程を追加。他は据え置き）
- 優先度: P0 は Phase 1 着手前、P1 は Phase 2、P2 は Phase 5、P3 は Phase 3

## 0〜10

v0.8 のまま。P0-3（ツール単位検疫）、P0-10（信頼モード）、P1-8（意図別呼び出し）、§9 の §21 追加もそのまま有効。

## 11. 並行作業

### 11.1 原則

並行してよいのは**純関数とテスト資産**だけ。配線は直列。

- 同時トラックは**2まで**。3以上にすると前提関係が追えなくなる
- トラックBは `git worktree` で分離する。ブランチ切替でmainを汚さない
- トラックBのブランチは、`config.rs` / `config_validation.rs` / `filter.rs` / `discovery.rs` / `proxy.rs` / `reload.rs` / `admin.rs` を**触ってはならない**。必要になったら作業を止め、純関数部分だけ残して分割する

### 11.2 トラック

**A（main、直列）**: Phase 1 を 1 → 2 → 3 の順で。1 と 3 を並行させてはならない。どちらも名前空間と検証を触り、3 は 1 の命名に依存する。

**B（worktree、並行可）**: 次の順で。

| # | 作業 | 完了条件 |
|---|---|---|
| B-1 | 悪性フィクスチャ（§11.3） | 全モードが制御エンドポイントで発火する |
| B-2 | `src/quarantine/hash.rs` | 正規化と2層ハッシュの単体テストが通る |
| B-3 | `src/intent.rs` | 4ティア×4宣言の16通りが固定される |
| B-4 | `src/quarantine/scanner.rs` | trait と `ScanVerdict` の3値、未接続スタブ |
| B-5 | CIゲート | 意図16通り、`--check` ゴールデン、ハッシュ不変条件 |
| B-6 | `docs/` の下書き | 検疫・信頼モード・意図の意味論。**適用はしない** |

```
git worktree add ../kuguri-b -b parallel/fixtures
```

### 11.3 B-1 フィクスチャ仕様

`test/fixtures/adversary/` に**Rustバイナリ**として置く（Node依存を作らない）。stdio と HTTP の両方で起動できること。

ツール:

| 名前 | アノテーション | 用途 |
|---|---|---|
| `echo` | なし | unannotated の基準 |
| `read_doc` | `readOnlyHint=true` | read |
| `write_doc` | `readOnlyHint=false`, `destructiveHint=false` | write |
| `drop_doc` | `destructiveHint=true` | destructive |
| `both_hints` | `readOnlyHint=true`, `destructiveHint=true` | read が勝つことの確認 |
| `huge_desc` | 10KB の説明文 | P1-2 |
| `flood` | 40KB を返す | 出力上限 |
| `slow` | 指定ms遅延 | タイムアウト |
| `hang` | 応答しない | ping watchdog |
| `crash` | シグナルで終了 | P3 復帰 |
| `grandchild` | 子プロセスを起動 | 孤児検査 |
| `add_later` | 制御で後から追加 | rug-pull |
| `churn` | 制御で説明文を書き換える | ハッシュ変更検知 |

制御エンドポイント（HTTPのみ、`127.0.0.1` の別ポート）:

```
POST /mutate/add_tool
POST /mutate/change_desc
POST /mutate/change_schema_key_order   # ハッシュ不変の確認
POST /mutate/change_line_endings       # CRLF↔LF、ハッシュ不変
POST /mutate/flood
POST /mutate/exit?signal=9
```

- 乱数を使わない。出力は決定的
- 外部ネットワークを使わない
- 起動時に `ready` を1行 stdout へ出す

### 11.4 禁止する並行

| 組み合わせ | 理由 |
|---|---|
| step 1 と step 3 | 同じファイル群。3 は 1 の命名に依存 |
| step 3 と P0-4 の配線 | `filter.rs` / `config_validation.rs` で衝突 |
| P0-3 配線と P0-10 | 同じ `state.rs` の構造を変える |
| P1-8 の `call` 配線と P0-4 | `call` の入口が P0-4 の述語に依存 |
| `docs/` の適用と step 3 | 記法が混在する |

### 11.5 merge 順

1. B-1〜B-5 は**それぞれ独立に** main へ。ただし step 1 の後
2. B-6 は step 3 の後に適用
3. B の純関数は `pub(crate)` で置き、配線は Phase 2 / 4 で行う

B-3 は `fn check(intent: Option<Intent>, tier: Tier) -> Result<(), IntentError>` の形で完結させる。Phase 4 では `call` からこれを呼ぶだけにし、判定を再実装しない。

B-2 は `ToolDef` を引数に取る。`BackendConfig` を参照しない。

## 12. 検証（追記）

| 対象 | ケース |
|---|---|
| フィクスチャ | 全 `/mutate` が発火し、再起動で初期状態に戻る |
| ハッシュ | キー順入替と改行変更で不変、1文字変更で変化 |
| 意図 | 16通りすべて |

## 13. 仕様への反映

- `spec-v0.4.md` の §18（実装手順）に、Phase 1 内の 1→3 の順序固定と並行禁止を追記
- §19（受け入れ基準）にフィクスチャの全モードを追加
