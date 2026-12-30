use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use kanri_domain::Error;
use serde::Serialize;

#[derive(Serialize)]
struct Problem {
    error: &'static str,
}

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| ApiError(Error::Storage(Box::new(e))))?
        .map_err(ApiError)
}

pub(crate) struct ApiError(Error);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error) = match self.0 {
            Error::Invalid(message) => (StatusCode::BAD_REQUEST, message),
            Error::Forbidden => (StatusCode::FORBIDDEN, "insufficient project permissions"),
            Error::NotFound => (StatusCode::NOT_FOUND, "issue not found"),
            Error::Conflict => (StatusCode::CONFLICT, "issue version conflict"),
            Error::UserNotFound => (StatusCode::NOT_FOUND, "user not found"),
            Error::ProjectNotFound => (StatusCode::NOT_FOUND, "project not found"),
            Error::ProjectKeyConflict => (StatusCode::CONFLICT, "project key already exists"),
            Error::Storage(error) => {
                eprintln!("request storage error: {error}");
                (StatusCode::INTERNAL_SERVER_ERROR, "storage error")
            }
        };
        (status, Json(Problem { error })).into_response()
    }
}
