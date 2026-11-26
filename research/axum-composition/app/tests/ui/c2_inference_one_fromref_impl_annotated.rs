// Check 2: as `c2_inference_one_fromref_impl`, with the router's state annotated up front.
// `merge` takes `R: Into<Router<S>>`, so the feature call gets its own state parameter, still
// inferred as `Sub`; the error becomes a missing `From<Router<Sub>>` conversion.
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
    let _app: Router = Router::<AppState>::new()
        .merge(feature_routes())
        .with_state(AppState { other: Other });
}
