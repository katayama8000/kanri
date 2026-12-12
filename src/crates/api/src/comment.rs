use crate::{ApiError, blocking};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use kanri_command::comment::CommentCommands;
use kanri_domain::{Error, comment::Comment};
use kanri_query::comment::CommentQueries;
use serde::Deserialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone)]
struct CommentState {
    commands: CommentCommands,
    queries: CommentQueries,
}

pub fn router(commands: CommentCommands, queries: CommentQueries) -> Router {
    Router::new()
        .route("/issues/{id}/comments", get(list).post(post))
        .with_state(CommentState { commands, queries })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Post {
    body: String,
}

#[derive(Deserialize)]
struct List {
    limit: Option<u32>,
    offset: Option<u32>,
}

async fn post(
    State(state): State<CommentState>,
    Path(issue_id): Path<String>,
    Json(input): Json<Post>,
) -> Result<(StatusCode, Json<Comment>), ApiError> {
    let comment = blocking(move || {
        let duration = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| Error::Storage(Box::new(e)))?;
        let created_at =
            u64::try_from(duration.as_millis()).map_err(|e| Error::Storage(Box::new(e)))?;
        state.commands.post(
            uuid::Uuid::new_v4().to_string(),
            issue_id,
            input.body,
            created_at,
        )
    })
    .await?;
    Ok((StatusCode::CREATED, Json(comment)))
}

async fn list(
    State(state): State<CommentState>,
    Path(issue_id): Path<String>,
    Query(input): Query<List>,
) -> Result<Json<Vec<Comment>>, ApiError> {
    blocking(move || {
        state.queries.list(
            &issue_id,
            input.limit.unwrap_or(50),
            input.offset.unwrap_or(0),
        )
    })
    .await
    .map(Json)
}
