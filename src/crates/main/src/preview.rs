use axum::{Router, response::Html, routing::get};

pub fn router() -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../../../../web/index.html")) }),
        )
        .route(
            "/preview/style.css",
            get(|| async {
                (
                    [("content-type", "text/css; charset=utf-8")],
                    include_str!("../../../../web/style.css"),
                )
            }),
        )
        .route(
            "/preview/app.js",
            get(|| async {
                (
                    [("content-type", "text/javascript; charset=utf-8")],
                    include_str!("../../../../web/app.js"),
                )
            }),
        )
}
