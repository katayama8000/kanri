use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use kanri_command::{comment::CommentCommands, issue::IssueCommands, project::ProjectCommands};
use kanri_domain::Error;
use kanri_infrastructure::{
    Sqlite,
    auth::{Access, SESSION_SECONDS},
};
use kanri_query::{comment::CommentQueries, issue::IssueQueries, project::ProjectQueries};
use serde::Deserialize;
use std::sync::Arc;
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
    let user = identify(db.clone(), req.headers()).await?;
    let repo = Arc::new(match &user {
        Some(user) => db.for_user(user),
        None => db,
    });
    let extensions = req.extensions_mut();
    extensions.insert(IssueCommands::new(repo.clone()));
    extensions.insert(IssueQueries::new(repo.clone()));
    extensions.insert(ProjectCommands::new(repo.clone()));
    extensions.insert(ProjectQueries::new(repo.clone()));
    extensions.insert(CommentCommands::new(repo.clone()).with_author(user.map(|u| u.id)));
    extensions.insert(CommentQueries::new(repo));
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

    async fn json(response: Response) -> serde_json::Value {
        let bytes = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn planning_patch_activity_and_subtasks_round_trip() {
        let path = std::env::temp_dir().join(format!("kanri-{}.sqlite3", uuid::Uuid::new_v4()));
        let db = Sqlite::open(&path, || {}).unwrap();
        let app = crate::app::workspace(db.clone());
        let body = r#"{"title":"Ship","priority":"high","due_date":"2028-02-29"}"#;
        for bad in [
            body.replace("high", "unknown"),
            body.replace("2028", "2027"),
        ] {
            assert_eq!(send(&app, "POST", "/issues", "", &bad).await.status(), 422);
        }
        let created = json(send(&app, "POST", "/issues", "", body).await).await;
        let url = format!("/issues/{}", created["id"].as_str().unwrap());
        let activity = format!("{url}/activity");
        let sub = send(&app, "POST", &format!("{url}/subtasks"), "", body).await;
        assert_eq!(sub.status(), 201);
        db.catch_up().unwrap();
        let initial = json(send(&app, "GET", &url, "", "").await).await;
        assert_eq!(initial["priority"], "high");
        assert_eq!(initial["due_date"], "2028-02-29");
        let sublist = json(
            send(
                &app,
                "GET",
                &format!("{url}/subtasks?q=ship&assignee_id=unassigned"),
                "",
                "",
            )
            .await,
        )
        .await;
        assert_eq!(sublist[0]["due_date"], "2028-02-29");
        for (patch, version) in [
            (r#"{"version":1,"priority":"high"}"#, 1),
            (r#"{"version":1,"priority":"medium"}"#, 2),
            (r#"{"version":2,"priority":null,"due_date":null}"#, 4),
        ] {
            let response = send(&app, "PATCH", &url, "", patch).await;
            assert_eq!(response.status(), 200);
            assert_eq!(json(response).await["version"], version);
        }
        assert_eq!(
            send(&app, "PATCH", &url, "", r#"{"version":1,"priority":"low"}"#)
                .await
                .status(),
            409
        );
        assert_eq!(
            send(
                &app,
                "PATCH",
                &url,
                "",
                r#"{"version":4,"due_date":"2027-02-29"}"#
            )
            .await
            .status(),
            422
        );
        db.catch_up().unwrap();
        let issue = json(send(&app, "GET", &url, "", "").await).await;
        assert!(issue["priority"].is_null() && issue["due_date"].is_null());
        let history = json(send(&app, "GET", &activity, "", "").await).await;
        assert_eq!(history.as_array().unwrap().len(), 4);
        assert_eq!(history[0]["action"], "created");
        assert!(history[0]["actor_id"].is_null());
        assert!(history[0]["occurred_at"].as_u64().unwrap() > 0);
        assert_eq!(history[2]["summary"], "Cleared priority");
        assert_eq!(history[3]["summary"], "Cleared due date");
        let page = json(
            send(
                &app,
                "GET",
                &format!("{activity}?after_version=1&limit=1"),
                "",
                "",
            )
            .await,
        )
        .await;
        assert_eq!(page, serde_json::json!([history[1]]));
        assert_eq!(
            send(&app, "GET", &format!("{activity}?limit=0"), "", "")
                .await
                .status(),
            400
        );
        db.rebuild().unwrap();
        assert_eq!(
            json(send(&app, "GET", &activity, "", "").await).await,
            history
        );
        assert_eq!(json(send(&app, "GET", &url, "", "").await).await, issue);
        std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn membership_controls_reads_writes_and_authorship() {
        let path = std::env::temp_dir().join(format!("kanri-{}.sqlite3", uuid::Uuid::new_v4()));
        let db = Sqlite::open(&path, || {}).unwrap();
        let app = crate::app::workspace(db.clone());
        let legacy = json(send(&app, "POST", "/issues", "", r#"{"title":"Legacy"}"#).await).await;
        let account = |id: &str| {
            kanri_command::user::create_user(&db, id.into(), id).unwrap();
            let password = "demo membership password";
            db.set_password(id, id, password).unwrap();
            format!("kanri_session={}", db.login(id, password).unwrap().unwrap())
        };
        let owner = account("owner");
        let peer = account("peer");
        let outsider = account("outsider");
        let project = json(
            send(
                &app,
                "POST",
                "/projects",
                &owner,
                r#"{"key":"APP","name":"Product"}"#,
            )
            .await,
        )
        .await;
        let id = project["id"].as_str().unwrap();
        let create = serde_json::json!({"project_id":id,"title":"Private"}).to_string();
        let issue = json(send(&app, "POST", "/issues", &owner, &create).await).await;
        assert_eq!(issue["key"], "APP-1");
        let url = format!("/issues/{}", issue["id"].as_str().unwrap());
        let comments = format!("{url}/comments");
        let post = r#"{"body":"Hello"}"#;
        db.set_membership("APP", "peer", true).unwrap();
        // Command-side authorization works before projection.
        let posted = send(&app, "POST", &comments, &peer, post).await;
        assert_eq!(posted.status(), 201);
        let comment = json(posted).await;
        assert_eq!(comment["author_id"], "peer");
        assert_eq!(
            send(
                &app,
                "POST",
                &comments,
                &peer,
                r#"{"body":"x","author_id":"owner"}"#
            )
            .await
            .status(),
            422
        );
        assert_eq!(
            send(
                &app,
                "PATCH",
                &url,
                &peer,
                r#"{"version":1,"title":"Edited"}"#
            )
            .await
            .status(),
            200
        );
        assert_eq!(
            send(
                &app,
                "POST",
                "/projects",
                &outsider,
                r#"{"key":"OTHER","name":"Other"}"#
            )
            .await
            .status(),
            201
        );
        db.rebuild().unwrap();
        assert_eq!(
            json(send(&app, "GET", &comments, &owner, "").await).await[0],
            comment
        );
        assert_eq!(
            json(send(&app, "GET", "/projects?limit=1", &peer, "").await).await[0]["id"],
            id
        );
        assert_eq!(
            json(send(&app, "GET", "/issues/by-key/APP-1", &peer, "").await).await["title"],
            "Edited"
        );
        assert_eq!(
            send(&app, "POST", "/issues", &owner, r#"{"title":"No project"}"#)
                .await
                .status(),
            400
        );
        assert_eq!(
            send(
                &app,
                "GET",
                &format!("/issues/{}", legacy["id"].as_str().unwrap()),
                &owner,
                ""
            )
            .await
            .status(),
            404
        );
        let activity = format!("{url}/activity");
        let entries = json(send(&app, "GET", &activity, &peer, "").await).await;
        assert_eq!(entries[0]["actor_id"], "owner");
        assert_eq!(entries[1]["actor_id"], "peer");
        assert_eq!(entries[1]["action"], "title");
        let search =
            format!("/issues?q=EDIT&project_id={id}&status=backlog&assignee_id=unassigned");
        assert_eq!(
            json(send(&app, "GET", &search, &peer, "").await).await[0]["id"],
            issue["id"]
        );
        let members = format!("/projects/{id}/members");
        let peer_path = format!("{members}/peer");
        let viewer = r#"{"role":"viewer"}"#;
        let admin = r#"{"role":"admin"}"#;
        assert_eq!(
            json(send(&app, "GET", "/projects", &owner, "").await).await[0]["my_role"],
            "admin"
        );
        assert_eq!(
            json(send(&app, "GET", &format!("/projects/{id}"), &peer, "").await).await["my_role"],
            "member"
        );
        assert_eq!(
            send(&app, "GET", &members, &outsider, "").await.status(),
            404
        );
        assert_eq!(
            send(&app, "PUT", &peer_path, &peer, admin).await.status(),
            403
        );
        assert_eq!(
            send(&app, "DELETE", &format!("{members}/owner"), &owner, "")
                .await
                .status(),
            403
        );
        assert_eq!(
            send(&app, "PUT", &peer_path, &owner, viewer).await.status(),
            204
        );
        db.set_membership("APP", "peer", true).unwrap();
        db.rebuild().unwrap();
        assert_eq!(
            json(send(&app, "GET", "/projects", &peer, "").await).await[0]["my_role"],
            "viewer"
        );
        assert_eq!(
            json(send(&app, "GET", &members, &peer, "").await).await[1]["role"],
            "viewer"
        );
        assert_eq!(send(&app, "GET", &comments, &peer, "").await.status(), 200);
        for (method, endpoint, body) in [
            ("PUT", peer_path.clone(), admin),
            ("POST", "/issues".into(), create.as_str()),
            ("PATCH", url.clone(), r#"{"version":2,"title":"Denied"}"#),
            (
                "PUT",
                format!("{url}/assignee"),
                r#"{"version":2,"user_id":"peer"}"#,
            ),
            ("POST", format!("{url}/subtasks"), r#"{"title":"Denied"}"#),
            ("POST", comments.clone(), post),
        ] {
            assert_eq!(
                send(&app, method, &endpoint, &peer, body).await.status(),
                403,
                "{method} {endpoint}"
            );
        }
        assert_eq!(
            send(&app, "DELETE", &peer_path, &owner, "").await.status(),
            204
        );
        assert_eq!(
            send(&app, "PUT", &peer_path, &owner, admin).await.status(),
            204
        );
        assert_eq!(
            send(&app, "DELETE", &peer_path, &owner, "").await.status(),
            204
        );
        for cookie in [&outsider, &peer] {
            assert_eq!(send(&app, "GET", &activity, cookie, "").await.status(), 404);
            assert_eq!(
                json(send(&app, "GET", &search, cookie, "").await).await,
                serde_json::json!([])
            );
            for endpoint in ["/issues".to_owned(), format!("/issues?project_id={id}")] {
                assert_eq!(
                    json(send(&app, "GET", &endpoint, cookie, "").await).await,
                    serde_json::json!([])
                );
            }
            for (method, endpoint, body) in [
                ("GET", format!("/projects/{id}"), ""),
                ("POST", "/issues".into(), create.as_str()),
                ("GET", url.clone(), ""),
                ("GET", "/issues/by-key/app-1".into(), ""),
                ("PATCH", url.clone(), r#"{"version":2,"title":"Denied"}"#),
                (
                    "PUT",
                    format!("{url}/assignee"),
                    r#"{"version":2,"user_id":"peer"}"#,
                ),
                ("GET", format!("{url}/subtasks"), ""),
                ("POST", format!("{url}/subtasks"), r#"{"title":"Denied"}"#),
                ("GET", comments.clone(), ""),
                ("POST", comments.clone(), post),
            ] {
                assert_eq!(
                    send(&app, method, &endpoint, cookie, body).await.status(),
                    404,
                    "{method} {endpoint}"
                );
            }
        }
        std::fs::remove_file(path).unwrap();
    }
}
