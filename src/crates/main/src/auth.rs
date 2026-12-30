use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use kanri_domain::Error;
use kanri_infrastructure::{
    Sqlite,
    auth::{Access, SESSION_SECONDS},
};
use serde::Deserialize;
use tokio::sync::Semaphore;

pub fn protect(api: Router, db: Sqlite) -> Router {
    let sessions = Router::new()
        .route("/session", get(current).post(login).delete(logout))
        .layer(DefaultBodyLimit::max(8192))
        .with_state(db.clone());
    api.layer(middleware::from_fn_with_state(db, require_session))
        .merge(sessions)
        .layer(middleware::from_fn(browser_guard))
}

async fn browser_guard(req: Request, next: Next) -> Result<Response, StatusCode> {
    if req
        .headers()
        .get("sec-fetch-site")
        .is_some_and(|v| v != "same-origin" && v != "none")
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut response = next.run(req).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    Ok(response)
}

fn token(headers: &HeaderMap) -> String {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(';'))
        .find_map(|s| s.trim().strip_prefix("kanri_session="))
        .unwrap_or_default()
        .to_owned()
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, StatusCode> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn identify(
    db: Sqlite,
    headers: &HeaderMap,
) -> Result<Option<kanri_domain::user::User>, StatusCode> {
    let token = token(headers);
    match blocking(move || db.access(&token)).await? {
        Access::LocalDemo => Ok(None),
        Access::SignedIn(user) => Ok(Some(user)),
        Access::SignInRequired => Err(StatusCode::UNAUTHORIZED),
    }
}

async fn require_session(
    State(db): State<Sqlite>,
    mut req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if let Some(user) = identify(db, req.headers()).await? {
        req.extensions_mut().insert(user);
    }
    Ok(next.run(req).await)
}

async fn current(
    State(db): State<Sqlite>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, StatusCode> {
    Ok(Json(identify(db, &headers).await?))
}

#[derive(Deserialize)]
struct Credentials {
    username: String,
    password: String,
}

fn cookie(value: &str, lifetime: i64) -> Response {
    (
        StatusCode::NO_CONTENT,
        [(
            header::SET_COOKIE,
            format!("kanri_session={value}; Path=/; Max-Age={lifetime}; HttpOnly; SameSite=Strict"),
        )],
    )
        .into_response()
}

async fn login(
    State(db): State<Sqlite>,
    Json(input): Json<Credentials>,
) -> Result<Response, StatusCode> {
    static SLOTS: Semaphore = Semaphore::const_new(2);
    let slot = SLOTS
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let value = blocking(move || {
        let _slot = slot;
        db.login(&input.username, &input.password)
    })
    .await?
    .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(cookie(&value, SESSION_SECONDS))
}

async fn logout(State(db): State<Sqlite>, headers: HeaderMap) -> Result<Response, StatusCode> {
    let value = token(&headers);
    blocking(move || db.logout(&value)).await?;
    Ok(cookie("", 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use tower::ServiceExt;

    async fn send(app: &Router, method: &str, path: &str, cookie: &str, body: &str) -> Response {
        app.clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header(header::COOKIE, cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_owned()))
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn credentials_protect_existing_routes_and_sessions_can_be_revoked() {
        let path = std::env::temp_dir().join(format!("kanri-{}.sqlite3", uuid::Uuid::new_v4()));
        let db = Sqlite::open(&path, || {}).unwrap();
        let app = protect(
            Router::new().route("/data", get(|| async { "ok" }).post(|| async { "ok" })),
            db.clone(),
        );
        let password = "a test passphrase";
        let body = r#"{"username":"alice","password":"a test passphrase"}"#;
        assert_eq!(send(&app, "GET", "/data", "", "").await.status(), 200);
        assert!(db.set_password("missing", "alice", password).is_err());
        for id in ["a", "b"] {
            kanri_command::user::create_user(&db, id.into(), "Same Name").unwrap();
        }
        assert!(db.set_password("a", "alice", "short").is_err());
        db.set_password("a", "alice", password).unwrap();
        assert!(db.set_password("b", "alice", password).is_err());
        for method in ["GET", "POST"] {
            assert_eq!(
                send(&app, method, "/data", "kanri_session=bad", "")
                    .await
                    .status(),
                401
            );
        }
        for wrong in [
            body.replace("alice", "unknown"),
            body.replace("test", "wrong"),
        ] {
            assert_eq!(
                send(&app, "POST", "/session", "", &wrong).await.status(),
                401
            );
        }
        for reset in [false, true] {
            let login = send(&app, "POST", "/session", "", body).await;
            assert_eq!(login.status(), 204);
            let value = login.headers()[header::SET_COOKIE].to_str().unwrap();
            assert!(value.contains("HttpOnly") && value.contains("SameSite=Strict"));
            let cookie = value.split(';').next().unwrap();
            db.rebuild().unwrap();
            assert_eq!(send(&app, "GET", "/data", cookie, "").await.status(), 200);
            let profile = send(&app, "GET", "/session", cookie, "").await;
            let bytes = axum::body::to_bytes(profile.into_body(), 1024)
                .await
                .unwrap();
            assert_eq!(&bytes[..], br#"{"id":"a","display_name":"Same Name"}"#);
            if reset {
                db.set_password("a", "alice", "updated test passphrase")
                    .unwrap();
            } else {
                assert_eq!(
                    send(&app, "DELETE", "/session", cookie, "").await.status(),
                    204
                );
            }
            assert_eq!(send(&app, "GET", "/data", cookie, "").await.status(), 401);
        }
        std::fs::remove_file(path).unwrap();
    }
}
