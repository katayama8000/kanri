use crate::{ApiError, blocking};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    routing::{get, put},
};
use kanri_command::issue::IssueCommands;
use kanri_domain::issue::{Issue, ListIssues, Status};
use kanri_query::issue::IssueQueries;
use serde::{Deserialize, Serialize};

#[derive(Clone)]
struct AppState {
    commands: IssueCommands,
    queries: IssueQueries,
}

pub fn router(commands: IssueCommands, queries: IssueQueries) -> Router {
    Router::new()
        .route("/health", get(|| async { StatusCode::NO_CONTENT }))
        .route("/issues", get(list).post(create))
        .route("/issues/{id}", get(show).patch(edit))
        .route("/issues/{id}/assignee", put(set_assignee))
        .route(
            "/issues/{id}/subtasks",
            get(list_subtasks).post(create_subtask),
        )
        .route("/issues/by-key/{key}", get(show_by_key))
        .with_state(AppState { commands, queries })
}

#[derive(Deserialize)]
struct Create {
    title: String,
    #[serde(default)]
    description: String,
    project_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    version: u64,
    title: Option<String>,
    description: Option<String>,
    status: Option<Status>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetAssignee {
    version: u64,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    user_id: Option<String>,
}

#[derive(Serialize)]
struct Committed {
    id: String,
    version: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateSubtask {
    title: String,
    #[serde(default)]
    description: String,
}

#[derive(Deserialize)]
struct Page {
    limit: Option<u32>,
    offset: Option<u32>,
    cursor: Option<i64>,
    status: Option<Status>,
    project_id: Option<String>,
}
async fn create(
    State(state): State<AppState>,
    Json(input): Json<Create>,
) -> Result<(StatusCode, Json<Committed>), ApiError> {
    let id = uuid::Uuid::new_v4().to_string();
    let response = blocking(move || {
        if let Some(project_id) = input.project_id {
            let assignment = state.commands.create_in_project(
                &id,
                &project_id,
                input.title,
                input.description,
            )?;
            return Ok(Committed {
                id,
                version: 1,
                key: Some(assignment.key),
            });
        }
        let version = state.commands.create(&id, input.title, input.description)?;
        Ok(Committed {
            id,
            version,
            key: None,
        })
    })
    .await?;
    Ok((StatusCode::CREATED, Json(response)))
}
async fn edit(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<Edit>,
) -> Result<Json<Committed>, ApiError> {
    blocking(move || {
        let version = state.commands.edit(
            &id,
            input.version,
            input.title,
            input.description,
            input.status,
        )?;
        Ok(Committed {
            id,
            version,
            key: None,
        })
    })
    .await
    .map(Json)
}
async fn set_assignee(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<SetAssignee>,
) -> Result<Json<Committed>, ApiError> {
    blocking(move || {
        let version = state
            .commands
            .set_assignee(&id, input.version, input.user_id)?;
        Ok(Committed {
            id,
            version,
            key: None,
        })
    })
    .await
    .map(Json)
}

async fn show(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Issue>, ApiError> {
    blocking(move || state.queries.get(&id)).await.map(Json)
}
async fn show_by_key(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> Result<Json<Issue>, ApiError> {
    blocking(move || state.queries.get_by_key(&key.to_ascii_uppercase()))
        .await
        .map(Json)
}

async fn create_subtask(
    State(state): State<AppState>,
    Path(parent_id): Path<String>,
    Json(input): Json<CreateSubtask>,
) -> Result<(StatusCode, Json<Committed>), ApiError> {
    let id = uuid::Uuid::new_v4().to_string();
    let response = blocking(move || {
        let assignment =
            state
                .commands
                .create_subtask(&id, &parent_id, input.title, input.description)?;
        Ok(Committed {
            id,
            version: 1,
            key: assignment.map(|assignment| assignment.key),
        })
    })
    .await?;
    Ok((StatusCode::CREATED, Json(response)))
}

async fn list(
    State(state): State<AppState>,
    Query(page): Query<Page>,
) -> Result<(HeaderMap, Json<Vec<Issue>>), ApiError> {
    list_page(state, page, None).await
}

async fn list_subtasks(
    State(state): State<AppState>,
    Path(parent_id): Path<String>,
    Query(page): Query<Page>,
) -> Result<(HeaderMap, Json<Vec<Issue>>), ApiError> {
    list_page(state, page, Some(parent_id)).await
}

async fn list_page(
    state: AppState,
    page: Page,
    parent_id: Option<String>,
) -> Result<(HeaderMap, Json<Vec<Issue>>), ApiError> {
    let page = blocking(move || {
        let request = ListIssues {
            limit: page.limit.unwrap_or(50),
            offset: page.offset,
            cursor: page.cursor,
            status: page.status,
            project_id: page.project_id,
        };
        match parent_id {
            Some(id) => state.queries.list_subtasks(&id, request),
            None => state.queries.list(request),
        }
    })
    .await?;
    let mut headers = HeaderMap::new();
    if let Some(cursor) = page.next_cursor {
        headers.insert("x-next-cursor", HeaderValue::from(cursor));
    }
    Ok((headers, Json(page.issues)))
}
