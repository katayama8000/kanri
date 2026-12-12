.bail on
.headers on
.mode box
.nullvalue -
PRAGMA query_only = ON;
BEGIN;

.print 'Read model · latest 20 issues'
SELECT issue_id,
       substr(json_extract(issue_json, '$.title'), 1, 60) AS title,
       CASE json_extract(issue_json, '$.status')
           WHEN 'open' THEN 'todo'
           WHEN 'closed' THEN 'done'
           ELSE json_extract(issue_json, '$.status')
       END AS status,
       json_extract(issue_json, '$.version') AS version
FROM issue_views
ORDER BY created_position DESC
LIMIT 20;

.print 'Event log · latest 20 events'
SELECT position,
       issue_id,
       version,
       json_extract(payload, '$.type') AS event,
       coalesce(json_extract(payload, '$.status'), json_extract(payload, '$.initial_status')) AS recorded_status
FROM issue_events
ORDER BY position DESC
LIMIT 20;

.print 'Projection progress'
SELECT p.position AS projected_through,
       (SELECT coalesce(max(position), 0) FROM issue_events) AS latest_position,
       (SELECT count(*) FROM issue_events WHERE position > p.position) AS pending_events
FROM issue_projection_checkpoint AS p
WHERE p.id = 1;

COMMIT;
