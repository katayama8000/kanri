use crate::{demo_seed, preview, seed, user};
use kanri_command::issue::IssueCommands;
use kanri_infrastructure::Sqlite;
use kanri_query::user::UserQueries;
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tokio::sync::Notify;

pub async fn run() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let action = match args.as_slice() {
        [] => None,
        [arg] if matches!(arg.as_str(), "rebuild" | "seed" | "seed-demo") => Some(arg.as_str()),
        [arg, _, _]
            if matches!(
                arg.as_str(),
                "set-password" | "add-member" | "remove-member"
            ) =>
        {
            Some(arg.as_str())
        }
        [arg, _, _, _] if arg == "set-role" => Some(arg.as_str()),
        [arg, _] if arg == "create-user" => Some(arg.as_str()),
        _ => {
            return Err(std::io::Error::other(
                "usage: kanri [rebuild | seed | seed-demo | create-user DISPLAY_NAME | set-password USER_ID USERNAME | add-member PROJECT_KEY USER_ID | remove-member PROJECT_KEY USER_ID | set-role PROJECT_KEY USER_ID ROLE]",
            )
            .into());
        }
    };
    let wake = Arc::new(Notify::new());
    let notify = wake.clone();
    let path = std::env::var_os("KANRI_DB_PATH").unwrap_or_else(|| "kanri.sqlite3".into());
    let db = Sqlite::open(path, move || notify.notify_one())?;
    if let [command, display_name] = args.as_slice()
        && command == "create-user"
    {
        user::create_user(&db, display_name)?;
        return Ok(());
    }
    if let Some(command @ ("add-member" | "remove-member")) = action {
        db.set_membership(&args[1], &args[2], command == "add-member")?;
        println!("Project membership updated.");
        return Ok(());
    }
    if action == Some("set-role") {
        db.set_role(&args[1], &args[2], args[3].parse()?)?;
        println!("Project role updated.");
        return Ok(());
    }
    if action == Some("set-password") {
        let password = rpassword::prompt_password("New password: ")?;
        if password != rpassword::prompt_password("Confirm password: ")? {
            return Err(std::io::Error::other("passwords do not match").into());
        }
        db.set_password(&args[1], &args[2], &password)?;
        println!("Password set. Sign-in is required for this workspace.");
        return Ok(());
    }
    if action == Some("rebuild") {
        db.rebuild()?;
        println!("Issue, activity, project, and comment read models rebuilt from the event logs.");
        return Ok(());
    }
    if action == Some("seed-demo") {
        let (projects, issues, comments, users) = demo_seed::run(&db)?;
        println!(
            "Created {projects} demo projects, {issues} demo issues, {comments} demo comments, and {users} demo users."
        );
        return Ok(());
    }
    if action == Some("seed") {
        let created = seed::run(&IssueCommands::new(Arc::new(db.clone())))?;
        db.catch_up()?;
        println!("Created {created} demo issues. Existing issues were not changed.");
        return Ok(());
    }
    db.catch_up()?;

    let bind: SocketAddr = std::env::var("KANRI_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()?;
    if !allowed_bind(bind) {
        return Err(
            std::io::Error::other("Kanri is a local prototype; use a loopback address").into(),
        );
    }
    let listener = tokio::net::TcpListener::bind(bind).await?;
    let app = workspace(db.clone()).merge(preview::router());
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = wake.notified() => {},
                _ = tokio::time::sleep(Duration::from_millis(250)) => {},
            }
            let db = db.clone();
            match tokio::task::spawn_blocking(move || db.catch_up()).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => eprintln!("projection will retry: {error}"),
                Err(error) => eprintln!("projection task failed: {error}"),
            }
        }
    });
    println!("Kanri listening on http://{}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}

pub(crate) fn workspace(db: Sqlite) -> axum::Router {
    let api = kanri_api::router()
        .merge(kanri_api::project::router())
        .merge(kanri_api::comment::router())
        .merge(kanri_api::user::router(UserQueries::new(Arc::new(
            db.clone(),
        ))));
    crate::auth::protect(api, db)
}

fn allowed_bind(addr: SocketAddr) -> bool {
    addr.ip().is_loopback()
        || (cfg!(feature = "container-bind") && addr.ip() == std::net::Ipv4Addr::UNSPECIFIED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_binding_requires_the_container_build() {
        for addr in ["127.0.0.1:8080", "[::1]:8080"] {
            assert!(allowed_bind(addr.parse().unwrap()));
        }
        for addr in ["192.168.1.2:8080", "[::]:8080"] {
            assert!(!allowed_bind(addr.parse().unwrap()));
        }
        assert_eq!(
            allowed_bind("0.0.0.0:8080".parse().unwrap()),
            cfg!(feature = "container-bind")
        );
    }
}
