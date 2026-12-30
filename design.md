# Kanriの初期設計

## 目的と対象

タスク管理システムの試作として、まずはIssueの作成、編集、一覧・詳細だけでCQRSとイベントソーシングを試す。

IssueのIDはUUID。スナップショット、認証、担当者、コメント、UIは初回の範囲外。

## Issueの状態

状態は `backlog`（候補）、`todo`（着手待ち）、`in_progress`（進行中）、`done`（完了）、`canceled`（中止）の5つ。新規Issueは `backlog` で始まる。チーム別の設定や遷移制限は設けない。

作成イベントには初期状態を記録する。旧形式の作成イベントに初期状態がなければ `todo` として再生し、旧名称の `open` と `closed` はそれぞれ `todo` と `done` として読む。過去のイベントは書き換えず、既存の読み取りモデルもそのまま読める。

## 構成

[参照リポジトリ](https://github.com/katayama8000/axum-cqrs-rust) と同様に、API・コマンド・クエリ・ドメイン・インフラ・起動時の依存組み立てを別crateにする。MariaDBとRedisの代わりに、同じSQLiteファイル内の別テーブルを使う。

| crate | 役割 |
| --- | --- |
| `api` | HTTPリクエスト・レスポンスとエラーの変換 |
| `command` | Issueの作成・編集とイベントの追記 |
| `query` | 読み取りモデルを使った一覧・詳細取得 |
| `domain` | Issue、イベント、状態の再生、入出力の契約 |
| `infrastructure` | SQLiteへの保存、読み取り、投影 |
| `main` | 各crateの組み立てと投影処理の起動 |

## 書き込みと読み取りの流れ

詳しい依存関係と処理順は [architecture.md](architecture.md) の図を参照。

- **書き込み**：イベントを再生してIssueを復元し、変更をイベントとして追記する。追記時にトランザクション内で版番号を再確認するため、同じ版を同時に編集すると片方は競合になる。
- **投影**：コミット通知でバックグラウンド処理を起こし、進捗位置からイベントを読み取り、該当するIssueを再生する。読み取り用の表と進捗位置は同じトランザクションで更新する。通知は起床の合図にすぎず、定期走査と起動時の追いつきで通知漏れを拾う。
- **読み取り**：一覧・詳細は読み取り用の表だけを参照する。書き込み成功の直後は、投影が追いつくまで古い版や404が返り得る。
- **再構築**：イベントログが正本。サーバーを止めて `cargo run -- rebuild` を実行すると投影を作り直す。切断や中断の後は、次回起動時に続きから進む。

```mermaid
flowchart LR
    API["Axum API"] --> Command["Command"]
    API --> Query["Query"]
    Command --> Domain["Issue aggregate"]
    Command --> Events[("SQLite: issue_events")]
    Events --> Projection["非同期 projection"]
    Projection --> View[("SQLite: issue_views + checkpoint")]
    Query --> View
```

## Issue一覧の絞り込みとページ送り

ページ送りは、Issue作成時のイベント位置を境界にする。結果が続く場合は `X-Next-Cursor` を返し、次回は同じステータス条件で `cursor` に渡す。新しいIssueが途中で作られても前ページと重複しない。ステータス変更は各リクエスト時点の読み取りモデルに反映されるため、ページ全体は固定スナップショットではない。従来の `offset` は互換用に残すが、`cursor` とは併用しない。

`cargo run -- seed` は通常のイベント追記を使い、5つの状態を持つ合成Issueを一件ずつ投入する。IDを固定し、再実行しても既存Issueを上書きしない。

## Projectと課題キー

Projectは作成・一覧・詳細を扱う。作成イベントを `project_events` に記録し、読み取り用の `project_views` に投影する。キーは大文字に正規化し、Project間で重複させない。このフェーズでは名前やキーの変更は扱わない。

Issueは作成時にProject IDを指定できる。SQLiteの同じ書き込みトランザクションでProjectの存在を確認し、そのProjectの次の番号を決め、`APP-1` のようなキーを作成イベントに保存する。UUIDは従来どおり内部IDとして使う。読み取りモデルの再構築で番号を振り直すことはない。

Project指定のない既存Issueはそのまま残し、Project別の一覧には含めない。既存Issueの移動・後付けは対象外。

## Issueコメント

CommentはIssueと別の集約ルートにする。Commentは自分のUUIDを持ち、Issueは `issue_id` で参照する。投稿でIssueのバージョンを更新しないため、タイトル編集とコメント投稿が同じバージョンを取り合わない。

SQLiteファイルは分けない。書き込みトランザクションでIssueの作成イベントを確認し、`CommentPosted` を `comment_events` に追記する。ワーカーが `comment_views` に反映し、一覧は投稿時刻の昇順、同時刻ならイベント位置順で返す。再構築後も順番は変わらない。

まずlocalhostで投稿と一覧だけを扱う。投稿者はProjectの権限確認を導入するときに新規コメントから記録する。編集、削除、メンションは対象外。

## クレート内の配置

`domain`、`command`、`query` は `issue.rs`、`project.rs`、`comment.rs` に揃える。永続化・読み取りの接続口は対応するドメインのモジュールに置き、実装は `infrastructure` に残す。

## SQLiteの確認

テーブル構成は [database.md](database.md) に、データの流れは [architecture.md](architecture.md#sqlite-tables) に記載する。[READMEの確認コマンド](README.md#inspect-the-database) でIssueの現在値、イベント履歴、投影の進捗を読み取り専用で確認できる。

## サブタスク

サブタスクは `parent_id` を作成イベントに持つIssueとし、専用テーブルは作らない。同じSQLiteトランザクションで親を確認し、親Projectを引き継いで採番する。親が未所属なら子も未所属。親のバージョンや状態は変更しない。

まずは1階層のみ。付け替えは対象外とし、子は通常のIssue一覧にも表示する。親ごとの一覧は読み取りモデルを参照する。

## ローカルプレビュー

HTML・CSS・素のJavaScriptでプレビュー画面を用意する。Axumから配信し、ProjectとIssueの一覧、Issueの説明とコメントは既存APIから取得する。正式なフロントエンドとは別で、サブタスク作成と担当者変更以外の課題の書き込み操作はまだ追加しない。

`make demo` は通常のDBと分けた `kanri-demo.sqlite3` にダミーデータを入れて起動する。固定IDでProject・Issue・Commentを通常のコマンド経由で作成し、再投入で重複や上書きが起きないようにする。

## ローカルユーザー

同じSQLiteに `users` を作り、Kanri内部のUUIDと表示名だけ保存する。Firebaseなど外部サービスのID、メールアドレス、パスワードは持たない。まずは管理者がローカルCLIから作成し、ログイン、Project権限、コメントへの投稿者の記録は別ステップとする。

`users` は読み取りモデルではなく、ユーザー情報の正本。Issueなどの投影を再構築しても削除しない。

## Issueの担当者

Issueに担当者を一人設定できる。書き込み時はSQLiteの同じトランザクションでIssueのバージョンとローカルユーザーの存在を確認し、`AssigneeChanged` を追記する。解除もイベントとして記録し、同じ値を再設定しても新しいイベントは作らない。

プレビューではローカルユーザーから選ぶ。担当者設定はアクセス権の付与ではなく、Projectメンバー照合・コメントの投稿者記録はまだ扱わない。

## ローカル認証

担当者や将来の投稿者が認証方式に依存しないように、ログイン名とArgon2idのパスワードハッシュを `users` から分離し、ユーザーIDに紐付けて `password_credentials` に保存する。最初のパスワード設定後は全データAPIで認証を要求する。設定前は従来のデモを利用できる。

セッションは8時間で失効する。ブラウザにはHttpOnly・SameSite=StrictのCookieを渡し、SQLiteの `sessions` にはトークンのSHA-256ダイジェスト、ユーザーID、期限を保存する。パスワード再設定でそのユーザーの全セッションを削除する。Projectごとの権限確認は未実装のため、ループバック限定を維持する。

## 開発順序

フェーズと完了条件は [roadmap.md](roadmap.md) に記載する。先にバックエンドをHTTPで検証し、フロントエンドは主要な操作がAPIだけで通ってから着手する。

## このファイルの更新

APIの挙動、ドメインルール、依存関係、保存方式を変えるときは、実装と同じ変更で関連する節や図も更新する。現状と未実装の範囲を区別し、判断に必要な理由も短く残す。`design.md` だけ日本語で書き、`README.md` とほかの文書は英語で書く。
