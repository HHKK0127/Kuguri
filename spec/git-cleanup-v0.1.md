# kuguri — git リポジトリ整理指示書 v0.1

## §0 目的と範囲

`.git` の内部を、後から履歴を辿れる状態を保ったまま痩せさせる。対象は次に限る。

1. 作業ツリーの夾雑物（未追跡・無視ファイル）
2. 参照の整理（ローカルブランチ、リモート追跡参照、stash、worktree）
3. 目的を終えたタグの退職
4. 到達不能オブジェクトの解放（reflog 期限切れ + gc）
5. リモート側の対応する後始末
6. ローカル git 設定と `.gitignore` の衛生

**履歴の書き換え（squash、reword、filter-repo）は本指示書の範囲外。** 別タスクとして切り、force push の許可を取ってから行う。

## §1 前提条件

- `main` が clean で、`git status --porcelain -uall` が空
- 直近のテストが緑（474 passed / clippy 0）で、その結果を控えてある
- `~/Closet/kuguri/spec/` の3ファイルが存在し、内容が最新
- Docker Desktop の起動状態は問わない（テストは再実行しない）
- 以降の push は許可制。各節の末尾で停止して報告する

## §2 不変条件

- **`main` の先端 SHA を動かさない。** 本整理で main に積むのは §3-7 の衛生ファイルのみ
- **リモート `main` を消さない・force push しない**
- **bundle が検証を通るまで `gc --prune=now` を打たない**
- 迷ったら削除せず残す。残すコストはほぼゼロ、消すコストは復元作業
- 各段階で「消す前の一覧」を先に取り、一覧と削除を同一ステップで行わない

## §3 手順

### §3-0 棚卸し（何も変更しない）

以下をすべて実行し、出力をそのまま記録する。

```
git status --porcelain=v1 -uall
git clean -ndx
git branch -avv
git for-each-ref refs/tags --format='%(refname) %(objecttype) %(*objectname:short) %(taggername) <%(taggeremail)> | %(contents:subject)'
git stash list
git worktree list
git remote -v
git ls-remote --heads --tags origin
git config --local --list
git log --all --format='%ae%n%ce' | sort -u
git fsck --unreachable --dangling --no-progress
git count-objects -vH
git log --all --oneline | wc -l
git log --all --format='%h %s' | head -60
```

加えて、500 KB 超の blob を列挙する。

```
git rev-list --objects --all \
 | git cat-file --batch-check='%(objecttype) %(objectname) %(objectsize) %(rest)' \
 | awk '$1=="blob" && $3>500000' | sort -k3 -nr | head -40
```

**判定基準**

- `git log --all --format='%ae%n%ce' | sort -u` が `HHKK0127@users.noreply.github.com` 以外を含む → その出所（タグ経由か、コミットか）を特定して記録
- `git clean -ndx` に、消えては困るパス（ローカル用フィクスチャ、手元の設定）が無いか確認
- stash があれば `git stash show -p stash@{n}` で中身を記録
- worktree は `main` 以外が無いことを確認
- 500 KB 超 blob に意図しないバイナリ（vendored 成果物、生成物）が無いか確認

**ここで停止して報告。**

### §3-1 安全網

```
mkdir -p ~/Closet/kuguri/backup
git bundle create ~/Closet/kuguri/backup/kuguri-preclean-$(date +%Y%m%d).bundle --all
git bundle verify ~/Closet/kuguri/backup/kuguri-preclean-*.bundle
```

続けて、全参照の SHA を `~/Closet/kuguri/backup/refs-before.txt` に保存する。

```
git show-ref > ~/Closet/kuguri/backup/refs-before.txt
git rev-parse main >> ~/Closet/kuguri/backup/refs-before.txt
```

bundle が `verify` を通らなければ以降に進まない。

### §3-2 作業ツリーの夾雑物

§3-0 の `-ndx` 出力を目視で確認した上で、**同一のオプション**で実行する。

```
git clean -fdx
```

`target/` は消えてよい（再ビルド可能）。消したくないものがあれば、先に `.git/info/exclude` か `~/Closet` 側へ退避する。

### §3-3 stash と worktree

- stash: 記録済みの patch を見て、不要と判断したものだけ `git stash drop stash@{n}`。判断が付かないものは残す
- worktree: `git worktree prune`。`main` 以外の worktree があれば `git worktree remove <path>` の前に中身を確認

### §3-4 ブランチとリモート追跡参照

```
git fetch --prune origin
git branch -vv
```

- マージ済みのローカルブランチは `git branch -d <name>`
- `-D` を使うのは未マージの理由を記録した場合のみ
- 最終状態はローカル・リモートとも `main` のみ

### §3-5 タグの退職

対象は `archive/pre-squash` と `backup/pre-email-rewrite`。退職の条件は次の3つすべて。

1. `git diff <tag>..main --stat` の差分が、当時の意図（squash / メール差し替え）で説明できる
2. §3-0 の著者・コミッタ一覧に旧アドレスが残っていない
3. bundle（§3-1）が存在し `verify` 済み

条件を満たしたら、**ローカル削除 → 報告 → 許可後にリモート削除**の順で行う。

```
git tag -d archive/pre-squash backup/pre-email-rewrite
git push origin :refs/tags/archive/pre-squash :refs/tags/backup/pre-email-rewrite
git ls-remote --tags origin
```

注記として残すこと: タグを消すと旧コミットは到達不能になるが、**GitHub 側のオブジェクトは即座には消えない**（向こうの gc 待ち）。厳密な消去が必要になった時点で、リポジトリ再作成かサポート依頼を検討する。今は追わない。

### §3-6 オブジェクトの解放

§3-5 のリモート削除を確認した後にのみ実行する。

```
git reflog expire --expire=now --all
git gc --prune=now
git count-objects -vH
git fsck --no-progress
```

`gc` 前後の `count-objects -vH` を並べて記録する。`fsck` にエラーが出たら停止。

### §3-7 衛生ファイルと設定

- `.gitignore` に次を追記（未登録のもののみ）: `/target`、`*.profraw`、`*.orig`、`*.rej`、`.DS_Store`、`*.bundle`
- `git config --local user.email` が `HHKK0127@users.noreply.github.com` であることを確認。違えば修正（履歴は書き換わらない）
- `.git/hooks/pre-push` が存在し実行可能ビットが立っていることを確認
- `.git/config` の remote URL に旧ユーザー名やトークンが残っていないことを確認
- 追記分を1コミットにまとめる。件名例: `chore: gitignore とローカル設定の衛生`

### §3-8 記録

`~/Closet/kuguri/spec/git-cleanup-log-<date>.md` に、§3-0 の出力、削除した参照の一覧と SHA、`gc` 前後のサイズ、`fsck` の結果、判断に迷って残したものを記す。

## §4 受入

すべて満たすこと。

- `git status --porcelain -uall` が空
- `git branch -avv` と `git ls-remote --heads origin` が `main` のみ
- `git tag` が空、`git ls-remote --tags origin` も空
- `git log --all --format='%ae%n%ce' | sort -u` が `HHKK0127@users.noreply.github.com` のみ
- `git fsck --no-progress` がエラーなし
- `git count-objects -vH` の size-pack が §3-0 より減少
- `git rev-parse main` が作業前と一致
- bundle が `verify` を通り、`refs-before.txt` と突き合わせて欠損なし
- `cargo test --lib` が 474 passed / clippy 0 を維持
- pre-push フックが生きており、`scripts/check-pii.sh` が `pii-ok` を返す

## §5 やらないこと

- 履歴の書き換え、squash、reword、filter-repo
- リモート `main` の削除・再作成
- `git clean -fdx` を §3-0 の確認前に実行
- bundle 検証前の `gc --prune=now`
- 未マージのブランチを理由記録なしに `-D`
- `git config --global` の変更
- 配線作業（seed / NamesLayer / tests 置換）との同一コミット化
- GitHub のオブジェクト完全消去の追跡

## §6 停止・報告規則

- §3-0、§3-1、§3-2〜§3-4、§3-5 のローカル削除後、§3-5 のリモート削除前、§3-6 後、§3-8 後に停止して報告
- 報告には実行コマンド、出力、判断、残したものとその理由を含める
- push は §3-7 の1コミットと §3-5 のタグ削除のみ。都度許可を取る
- 想定外（想定外の著者アドレス、想定外の blob、`fsck` エラー）が出たら、その場で止まる

## §7 切り戻し

- 参照だけ戻す: `git show-ref` の記録から `git update-ref refs/tags/<name> <sha>`
- 丸ごと戻す: `git clone ~/Closet/kuguri/backup/kuguri-preclean-<date>.bundle kuguri-restored` で内容を確認し、必要なら `main` を旧 SHA に `reset --hard`（リモートを既に動かしている場合のみ `--force-with-lease`、許可制）
- 消した無視ファイルは再ビルドで復元（`cargo build`）
