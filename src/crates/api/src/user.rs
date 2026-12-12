use crate::{ApiError, blocking};
use axum::{
    Json, Router,
    extract::{Query, State},
    routing::get,
};
use kanri_domain::user::User;
use kanri_query::user::UserQueries;
use serde::Deserialize;

pub fn router(queries: UserQueries) -> Router {
    Router::new().route("/users", get(list)).with_state(queries)
}

#[derive(Deserialize)]
struct List {
    limit: Option<u32>,
    offset: Option<u32>,
}

async fn list(
    State(queries): State<UserQueries>,
    Query(input): Query<List>,
) -> Result<Json<Vec<User>>, ApiError> {
    blocking(move || queries.list(input.limit.unwrap_or(50), input.offset.unwrap_or(0)))
        .await
        .map(Json)
}
