# イベントの検証

Kanriではイベントログが正本。読み取り用の表は作り直せても、誤ったイベントが正本に残ると、再生しても正しい状態には戻らない。最初のLean検証では、最も種類の多い **Issueのイベント列を正しく再生できること** に絞る。画面やHTTPは検証対象にしない。

```mermaid
flowchart LR
    A["Issueのイベント列<br/>Created → 変更イベント…"] --> B["Leanの仕様<br/>不変条件の証明・期待値の生成"]
    A --> C["実際のRust実装<br/>Issue::replay"]
    B --> D["状態・エラーを照合"]
    C --> D
```

## Issueイベントには何が入るか

イベントは、その時点のIssue全体ではなく「何が起きたか」を1件ずつ記録する。SQLiteの `issue_events` では、`issue_id` がどのIssueか、`version` がそのIssue内の何件目か、`position` が全Issueを通じたログ上の順番を表す。変更そのものは `payload` にJSONで入り、`type` で種類を見分ける。

| Rustのイベント型 | `payload` の中身（`type` 以外） | 再生すると |
| --- | --- | --- |
| `Created` (`created`) | `title`、`description`、`initial_status`。Project所属なら `assignment`（`project_id`、`key`、`number`）、サブタスクなら `parent_id` | Issueができる。新規作成の状態は `backlog`、担当者は未設定 |
| `TitleChanged` (`title_changed`) | 新しい `title` | タイトルを置き換える |
| `DescriptionChanged` (`description_changed`) | 新しい `description` | 説明を置き換える |
| `StatusChanged` (`status_changed`) | 新しい `status` | ステータスを置き換える |
| `AssigneeChanged` (`assignee_changed`) | `assignee_id`（ユーザーID、解除なら `null`） | 担当者を設定または解除する |

ここで `Created` の `assignment` はProject所属と課題キーの採番情報。担当者を指す `assignee_id` とは別物。

### 保存される履歴の例

同じIssueに次の3件があるとする。表は保存されたJSONの `payload` 部分だけを示す。

| 版 | `payload` |
| --- | --- |
| 1 | `{"type":"created","title":"検索を作る","description":"タイトルから探せるようにする","initial_status":"backlog"}` |
| 2 | `{"type":"title_changed","title":"課題検索を作る"}` |
| 3 | `{"type":"status_changed","status":"in_progress"}` |

1→2→3の順に再生すると、版3でタイトルは「課題検索を作る」、状態は `in_progress`。説明は版1のままで、担当者も未設定のまま。タイトルとステータスを1回の編集で変えても、実際に変わった項目ごとに1件ずつ追記するので、版番号は2つ進む。

実装は [IssueEvent と Issue::replay](src/crates/domain/src/issue.rs)、テーブルは [issue_events](database.md#issue_events) を参照。

## 何を守るか

| ルール | 検証方法 |
| --- | --- |
| 空の履歴からはIssueを作らない。変更が作成より先に来たら拒否する。作成が途中で再登場しても拒否する | Leanの定義と証明、Rustとの照合 |
| 版番号は作成で1。以降は受理したイベント1件ごとに1増え、再生した版はイベントの総数になる | Leanで任意の長さについて証明、Rustとの照合 |
| タイトル、説明、ステータス、担当者の変更は、対象の項目と版番号だけを変える。Issue ID・Project ID・課題キー・親Issue IDは作成以降変わらない | Leanで証明、Rustとの照合 |
| 順番どおりに再生する。同じ項目を後から変更したら後の値が残り、担当者の解除で値が空になる | Leanで末尾に追加した変更が最後に適用されることを証明、Rustとの照合 |

照合は、作成2パターン（通常／所属・親あり）、タイトル、説明、5つのステータス、担当者の設定と解除を使い、長さ0〜4の全16,105列を比較する。不正な順序も除外せず、再生結果の全項目か、返るエラーの種類を比較する。文字列の値や長さが無限にあるため、これはRust全体の形式証明ではない。

## 今回の検証範囲に含めないこと

- **コマンドからのイベント生成**：タイトルの入力検証や、値が変わらないときにイベントを発行しないことは別のルール。今回の証明は、渡されたイベント列の再生を扱う。例えば同じ担当者のイベントが実際にログにあれば、再生時は2件として数える。
- **保存時の整合性**：バージョン競合時の追記拒否、JSONの旧形式、投影とチェックポイントの再構築はSQLiteを使う統合テストで確認する。トランザクションの原子性もSQLite側の責務で、今回のLean証明には含めない。Leanの拒否は型付きイベントを再生した結果であり、SQLiteへの任意の直接書き込みを防ぐという意味ではない。
- **Project・Commentのイベント**：今回はそれぞれ1種類で、Issueのような変更イベント列はない。既存の統合テストは継続し、変更や削除などのイベントを追加する場合は、再生のルールを先に定義する。

Leanで証明するのは仕様モデル。Rust側は実際の処理で使う `Issue::replay` を呼ぶ有限の照合で、RustからLeanへ自動変換して証明するわけではない。すべての定理が通り、全ケースで結果が一致して初めて合格とする。どちらかが失敗したら、検証コマンドも失敗させる。

## 実装後の実行方法（予定）

Leanの版を `proofs/lean-toolchain` に固定し、リポジトリのルートから `make verify-events` で証明とRust照合をまとめて実行できるようにする。実際のDBやダミーデータには触らない。このPRでは文書のみを追加し、コマンドや証明は後続の変更に分ける。

Issueイベントの種類や再生規則を変えたら、この文書・Lean仕様・Rust照合を同じ差分で更新する。Leanの一般的な仕組みは[公式リファレンス](https://lean-lang.org/doc/reference/latest/)を参照。
