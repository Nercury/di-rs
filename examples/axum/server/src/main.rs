//! Serves the accounts service until Ctrl-C; see the crate documentation of the library.

use std::env;
use std::error::Error;

use server::Config;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut config = Config::default();
    if let Ok(url) = env::var("DATABASE_URL") {
        config.database_url = url;
    }
    let addr = env::var("ADDR").unwrap_or_else(|_| "127.0.0.1:3000".to_string());

    // `main`'s future is not required to be `Send`, so it can hold the app's scope across the
    // whole time the server runs.
    let server = server::build(config).await?;
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("listening on http://{addr}");
    axum::serve(listener, server.router.clone())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    server.shutdown().await;
    println!("stopped");
    Ok(())
}
