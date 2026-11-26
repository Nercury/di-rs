// Check 2: the app never calls `with_state`, so the router still misses its state when it is
// served. (Compile-only: nothing here runs or binds a port.)
use axum::Router;
use axum::extract::FromRef;

#[derive(Clone, FromRef)]
struct AppState {
    users: users::UsersState,
}

async fn serve() {
    let app: Router<AppState> = Router::new().merge(users::fromref::routes());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

fn main() {
    drop(serve());
}
