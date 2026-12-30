use crate::{ApiError, blocking};
use axum::{
    Extension, Json, Router,
    extract::{Path, Query},
    http::StatusCode,
    routing::{get, put},
};
use kanri_command::project::ProjectCommands;
use kanri_domain::project::{Project, ProjectMember, Role};
use kanri_query::project::ProjectQueries;
use serde::Deserialize;

pub fn router() -> Router {
    Router::new()
        .route("/projects", get(list).post(create))
        .route("/projects/{id}", get(show))
        .route("/projects/{id}/members", get(members))
        .route(
            "/projects/{id}/members/{user}",
            put(set_role).delete(remove),
        )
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
    Extension(commands): Extension<ProjectCommands>,
    Json(input): Json<Create>,
) -> Result<(StatusCode, Json<Project>), ApiError> {
    let id = uuid::Uuid::new_v4().to_string();
    let item = blocking(move || commands.create(id, input.key, input.name)).await?;
    Ok((StatusCode::CREATED, Json(item)))
}
async fn show(
    Extension(queries): Extension<ProjectQueries>,
    Path(id): Path<String>,
) -> Result<Json<Project>, ApiError> {
    blocking(move || queries.get(&id)).await.map(Json)
}
async fn list(
    Extension(queries): Extension<ProjectQueries>,
    Query(input): Query<List>,
) -> Result<Json<Vec<Project>>, ApiError> {
    blocking(move || queries.list(input.limit.unwrap_or(50), input.offset.unwrap_or(0)))
        .await
        .map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetRole {
    role: Role,
}

async fn members(
    Extension(queries): Extension<ProjectQueries>,
    Path(id): Path<String>,
) -> Result<Json<Vec<ProjectMember>>, ApiError> {
    blocking(move || queries.members(&id)).await.map(Json)
}
async fn set_role(
    Extension(commands): Extension<ProjectCommands>,
    Path((id, user)): Path<(String, String)>,
    Json(input): Json<SetRole>,
) -> Result<StatusCode, ApiError> {
    blocking(move || commands.change_member(&id, &user, Some(input.role))).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn remove(
    Extension(commands): Extension<ProjectCommands>,
    Path((id, user)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    blocking(move || commands.change_member(&id, &user, None)).await?;
    Ok(StatusCode::NO_CONTENT)
}
