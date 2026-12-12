use crate::{ApiError, blocking};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use kanri_command::project::ProjectCommands;
use kanri_domain::project::Project;
use kanri_query::project::ProjectQueries;
use serde::Deserialize;

#[derive(Clone)]
struct ProjectState {
    commands: ProjectCommands,
    queries: ProjectQueries,
}

pub fn router(commands: ProjectCommands, queries: ProjectQueries) -> Router {
    Router::new()
        .route("/projects", get(list).post(create))
        .route("/projects/{id}", get(show))
        .with_state(ProjectState { commands, queries })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    key: String,
    name: String,
}

#[derive(Deserialize)]
struct List {
    limit: Option<u32>,
    offset: Option<u32>,
}

async fn create(
    State(state): State<ProjectState>,
    Json(input): Json<Create>,
) -> Result<(StatusCode, Json<Project>), ApiError> {
    let id = uuid::Uuid::new_v4().to_string();
    let item = blocking(move || state.commands.create(id, input.key, input.name)).await?;
    Ok((StatusCode::CREATED, Json(item)))
}
async fn show(
    State(state): State<ProjectState>,
    Path(id): Path<String>,
) -> Result<Json<Project>, ApiError> {
    blocking(move || state.queries.get(&id)).await.map(Json)
}
async fn list(
    State(state): State<ProjectState>,
    Query(input): Query<List>,
) -> Result<Json<Vec<Project>>, ApiError> {
    blocking(move || {
        state
            .queries
            .list(input.limit.unwrap_or(50), input.offset.unwrap_or(0))
    })
    .await
    .map(Json)
}
