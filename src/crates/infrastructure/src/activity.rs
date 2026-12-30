use crate::{Sqlite, storage};
use kanri_domain::{Error, activity::Activity};
use rusqlite::{TransactionBehavior, params};

impl Sqlite {
    // A separate checkpoint lets upgrades backfill history without resetting issue views.
    pub(crate) fn project_activity_batch(&self) -> Result<usize, Error> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let mut count = 0;
        {
            let mut events = tx
                .prepare(
                    "SELECT position, issue_id, version, actor_id, occurred_at, payload
                     FROM issue_events
                     WHERE position > (SELECT COALESCE(MAX(position), 0) FROM issue_activity)
                       AND position <= (SELECT position FROM issue_projection_checkpoint WHERE id = 1)
                     ORDER BY position LIMIT 128",
                )
                .map_err(storage)?;
            let mut insert = tx
                .prepare(
                    "INSERT INTO issue_activity(position, issue_id, version, activity_json)
                     VALUES (?, ?, ?, ?)",
                )
                .map_err(storage)?;
            let mut rows = events.query([]).map_err(storage)?;
            while let Some(row) = rows.next().map_err(storage)? {
                let position: i64 = row.get(0).map_err(storage)?;
                let id: String = row.get(1).map_err(storage)?;
                let payload: String = row.get(5).map_err(storage)?;
                let activity = Activity::from_event(
                    row.get(2).map_err(storage)?,
                    row.get(3).map_err(storage)?,
                    row.get(4).map_err(storage)?,
                    serde_json::from_str(&payload).map_err(storage)?,
                );
                insert
                    .execute(params![
                        position,
                        id,
                        activity.version,
                        serde_json::to_string(&activity).map_err(storage)?
                    ])
                    .map_err(storage)?;
                count += 1;
            }
        }
        tx.commit().map_err(storage)?;
        Ok(count)
    }

    pub(crate) fn read_activity(
        &self,
        id: &str,
        after: u64,
        limit: u32,
    ) -> Result<Vec<Activity>, Error> {
        let mut conn = self.connect()?;
        let tx = conn.transaction().map_err(storage)?;
        if !tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM issue_views WHERE issue_id = ?1
                 AND (?2 IS NULL OR json_extract(issue_json, '$.project_id') IN
                    (SELECT project_id FROM project_members WHERE user_id = ?2)))",
                params![id, self.actor],
                |r| r.get::<_, bool>(0),
            )
            .map_err(storage)?
        {
            return Err(Error::NotFound);
        }
        let mut stmt = tx
            .prepare(
                "SELECT activity_json FROM issue_activity
                 WHERE issue_id = ? AND version > ? ORDER BY version LIMIT ?",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map(params![id, after, limit], |row| row.get::<_, String>(0))
            .map_err(storage)?;
        rows.map(|row| serde_json::from_str(&row.map_err(storage)?).map_err(storage))
            .collect()
    }
}
