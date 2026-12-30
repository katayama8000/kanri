use crate::{ApiError, blocking};
use axum::{
    Extension, Json, Router,
    extract::{Path, Query},
    http::{HeaderMap, HeaderValue, StatusCode},
    routing::{get, put},
};
use kanri_command::issue::IssueCommands;
use kanri_domain::issue::{Issue, ListIssues, Status};
use kanri_domain::planning::{DueDate, Planning, PlanningPatch, Priority};
use kanri_query::issue::IssueQueries;
use serde::{Deserialize, Serialize};

pub fn router() -> Router {
    Router::new()
        .route("/health", get(|| async { StatusCode::NO_CONTENT }))
        .route("/issues", get(list).post(create))
        .route("/issues/{id}", get(show).patch(edit))
        .route("/issues/{id}/activity", get(activity))
        .route("/issues/{id}/assignee", put(set_assignee))
        .route(
            "/issues/{id}/subtasks",
            get(list_subtasks).post(create_subtask),
        )
        .route("/issues/by-key/{key}", get(show_by_key))
}

#[derive(Deserialize)]
struct Create {
    title: String,
    #[serde(default)]
    description: String,
    #[serde(flatten)]
    planning: Planning,
    project_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    version: u64,
    title: Option<String>,
    description: Option<String>,
    status: Option<Status>,
    #[serde(default, deserialize_with = "provided")]
    priority: Option<Option<Priority>>,
    #[serde(default, deserialize_with = "provided")]
    due_date: Option<Option<DueDate>>,
}

fn provided<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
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
    priority: Option<Priority>,
    due_date: Option<DueDate>,
}

#[derive(Deserialize)]
struct Page {
    q: Option<String>,
    assignee_id: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
    cursor: Option<i64>,
    status: Option<Status>,
    project_id: Option<String>,
}
async fn create(
    Extension(commands): Extension<IssueCommands>,
    Json(input): Json<Create>,
) -> Result<(StatusCode, Json<Committed>), ApiError> {
    let id = uuid::Uuid::new_v4().to_string();
    let response = blocking(move || {
        if let Some(project_id) = input.project_id {
            let assignment = commands.create_in_project(
                &id,
                &project_id,
                input.title,
                input.description,
                input.planning,
            )?;
            return Ok(Committed {
                id,
                version: 1,
                key: Some(assignment.key),
            });
        }
        let version = commands.create(&id, input.title, input.description, input.planning)?;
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
    Extension(commands): Extension<IssueCommands>,
    Path(id): Path<String>,
    Json(input): Json<Edit>,
) -> Result<Json<Committed>, ApiError> {
    blocking(move || {
        let version = commands.edit(
            &id,
            input.version,
            input.title,
            input.description,
            input.status,
            PlanningPatch {
                priority: input.priority,
                due_date: input.due_date,
            },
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
    Extension(commands): Extension<IssueCommands>,
    Path(id): Path<String>,
    Json(input): Json<SetAssignee>,
) -> Result<Json<Committed>, ApiError> {
    blocking(move || {
        let version = commands.set_assignee(&id, input.version, input.user_id)?;
        Ok(Committed {
            id,
            version,
            key: None,
        })
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct ActivityPage {
    #[serde(default)]
    after_version: u64,
    limit: Option<u32>,
}

async fn activity(
    Extension(queries): Extension<IssueQueries>,
    Path(id): Path<String>,
    Query(page): Query<ActivityPage>,
) -> Result<Json<Vec<kanri_domain::activity::Activity>>, ApiError> {
    blocking(move || queries.activity(&id, page.after_version, page.limit.unwrap_or(50)))
        .await
        .map(Json)
}

async fn show(
    Extension(queries): Extension<IssueQueries>,
    Path(id): Path<String>,
) -> Result<Json<Issue>, ApiError> {
    blocking(move || queries.get(&id)).await.map(Json)
}
async fn show_by_key(
    Extension(queries): Extension<IssueQueries>,
    Path(key): Path<String>,
) -> Result<Json<Issue>, ApiError> {
    blocking(move || queries.get_by_key(&key.to_ascii_uppercase()))
        .await
        .map(Json)
}

async fn create_subtask(
    Extension(commands): Extension<IssueCommands>,
    Path(parent_id): Path<String>,
    Json(input): Json<CreateSubtask>,
) -> Result<(StatusCode, Json<Committed>), ApiError> {
    let id = uuid::Uuid::new_v4().to_string();
    let response = blocking(move || {
        let assignment = commands.create_subtask(
            &id,
            &parent_id,
            input.title,
            input.description,
            Planning {
                priority: input.priority,
                due_date: input.due_date,
            },
        )?;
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
    Extension(queries): Extension<IssueQueries>,
    Query(page): Query<Page>,
) -> Result<(HeaderMap, Json<Vec<Issue>>), ApiError> {
    list_page(queries, page, None).await
}

async fn list_subtasks(
    Extension(queries): Extension<IssueQueries>,
    Path(parent_id): Path<String>,
    Query(page): Query<Page>,
) -> Result<(HeaderMap, Json<Vec<Issue>>), ApiError> {
    list_page(queries, page, Some(parent_id)).await
}

async fn list_page(
    queries: IssueQueries,
    page: Page,
    parent_id: Option<String>,
) -> Result<(HeaderMap, Json<Vec<Issue>>), ApiError> {
    let page = blocking(move || {
        let request = ListIssues {
            q: page
                .q
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
            assignee_id: page.assignee_id,
            limit: page.limit.unwrap_or(50),
            offset: page.offset,
            cursor: page.cursor,
            status: page.status,
            project_id: page.project_id,
        };
        match parent_id {
            Some(id) => queries.list_subtasks(&id, request),
            None => queries.list(request),
        }
    })
    .await?;
    let mut headers = HeaderMap::new();
    if let Some(cursor) = page.next_cursor {
        headers.insert("x-next-cursor", HeaderValue::from(cursor));
    }
    Ok((headers, Json(page.issues)))
}
