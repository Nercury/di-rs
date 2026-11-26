// Check 2: why the same mistake gives different errors. `Sub` has only axum's blanket
// `impl<T: Clone> FromRef<T> for T`, so for `Sub: FromRef<?S>` inference picks `?S = Sub` and
// the error lands on `with_state` instead of naming the missing `Sub: FromRef<AppState>`.
use axum::Router;
use axum::extract::{FromRef, State};
use axum::routing::get;

#[derive(Clone)]
struct Sub;

#[derive(Clone)]
struct Other;

fn feature_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    Sub: FromRef<S>,
{
    Router::new().route("/", get(|State(_): State<Sub>| async {}))
}

#[derive(Clone, FromRef)]
struct AppState {
    other: Other,
}

fn main() {
    let _app: Router = Router::new()
        .merge(feature_routes())
        .with_state(AppState { other: Other });
}
