use kanri_command::CommandHandler;
use kanri_infrastructure::Sqlite;
use kanri_query::QueryHandler;
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tokio::sync::Notify;

pub async fn run() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let rebuild = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [arg] if arg == "rebuild" => true,
        _ => return Err(std::io::Error::other("usage: kanri [rebuild]").into()),
    };
    let wake = Arc::new(Notify::new());
    let notify = wake.clone();
    let path = std::env::var_os("KANRI_DB_PATH").unwrap_or_else(|| "kanri.sqlite3".into());
    let db = Sqlite::open(path, move || notify.notify_one())?;
    if rebuild {
        db.rebuild()?;
        println!("Issue read model rebuilt from the event log.");
        return Ok(());
    }
    db.catch_up()?;

    let bind: SocketAddr = std::env::var("KANRI_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()?;
    if !bind.ip().is_loopback() {
        return Err(std::io::Error::other(
            "Kanri is an unauthenticated local prototype; use a loopback address",
        )
        .into());
    }
    let listener = tokio::net::TcpListener::bind(bind).await?;
    let repo = Arc::new(db.clone());
    let app = kanri_api::router(CommandHandler::new(repo.clone()), QueryHandler::new(repo));
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = wake.notified() => {},
                _ = tokio::time::sleep(Duration::from_millis(250)) => {},
            }
            let db = db.clone();
            match tokio::task::spawn_blocking(move || db.catch_up()).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => eprintln!("issue projection will retry: {error}"),
                Err(error) => eprintln!("issue projection task failed: {error}"),
            }
        }
    });
    println!("Kanri listening on http://{}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}
