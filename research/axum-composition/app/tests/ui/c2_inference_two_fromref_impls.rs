// Check 2: the same program as `c2_inference_one_fromref_impl` plus one unrelated struct that
// derives `FromRef`. The second impl for `Sub` makes `Sub: FromRef<?S>` ambiguous, so
// `with_state` fixes `?S = AppState` and the error names the missing impl. A feature crate's
// private impls change the diagnostics its users get.
use axum::Router;
use axum::extract::{FromRef, State};
use axum::routing::get;

#[derive(Clone)]
struct Sub;

#[derive(Clone)]
struct Other;

#[derive(Clone, FromRef)]
struct Unrelated {
    sub: Sub,
}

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
    let _unrelated = Unrelated { sub: Sub };
    let _app: Router = Router::new()
        .merge(feature_routes())
        .with_state(AppState { other: Other });
}
