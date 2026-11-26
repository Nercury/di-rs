//! Feature crate `users`: its own state type ([`UsersState`]), routes `GET /users` and
//! `POST /users`, and the integration points the users->audit bridge approaches need.
//!
//! Routing styles (same handlers, different wiring), compared in the app crate:
//! - [`fromref`]: `routes::<S>()` generic over the app state, needs `UsersState: FromRef<S>`.
//! - [`with_state`]: `router::<S>(state)` with the state already applied.
//! - [`extension`]: handlers read `Extension<UsersState>` inserted by an app layer.
//! - [`bundle`]: `router(pool) -> Router` with state and middleware applied inside.
//!
//! Bridge approaches ("audit user actions only if audit is present"):
//! - A [`bridge_feature`]: Cargo feature `audit` adds an optional dependency on the audit crate.
//! - B lives in the `users-optional-audit` crate (hard dependency, `Option<AuditLog>` state).
//! - C [`bridge_dyn`]: an `Arc<dyn UserEvents>` the app registers; users never names audit.
//! - D [`bridge_generic`]: the app picks a `UserEvents` type at compile time.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{FromRef, State};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::get;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User {
    pub id: u64,
    pub name: String,
}

/// The entry every bridge approach records, so the checks compare like with like.
pub fn audit_entry(user: &User) -> String {
    format!("user.created {}", user.name)
}

/// Counts `UsersState` clones (measurement for check 1: how many times each composition style
/// clones a feature's state per request).
static STATE_CLONES: AtomicUsize = AtomicUsize::new(0);

/// The users feature's own state type. Handlers receive clones, so the data sits behind an
/// `Arc` to make every clone see the same users.
pub struct UsersState {
    inner: Arc<UsersInner>,
}

struct UsersInner {
    pool: db::Pool,
    users: Mutex<Vec<User>>,
}

impl Clone for UsersState {
    fn clone(&self) -> Self {
        STATE_CLONES.fetch_add(1, Ordering::SeqCst);
        UsersState {
            inner: self.inner.clone(),
        }
    }
}

#[derive(Debug)]
pub struct UsersError {
    pub reason: String,
}

impl fmt::Display for UsersError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "users store failed: {}", self.reason)
    }
}

impl std::error::Error for UsersError {}

impl UsersState {
    pub fn new(pool: db::Pool) -> Self {
        UsersState {
            inner: Arc::new(UsersInner {
                pool,
                users: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Async and fallible construction (check 5): stands in for loading users from the pool.
    pub async fn connect(pool: &db::Pool) -> Result<Self, UsersError> {
        tokio::time::sleep(db::CONNECT_DELAY).await;
        if pool.url().contains("no-users-table") {
            return Err(UsersError {
                reason: "missing users table".to_owned(),
            });
        }
        Ok(UsersState::new(pool.clone()))
    }

    pub fn create(&self, name: &str) -> User {
        let mut users = self.inner.users.lock().unwrap();
        let user = User {
            id: users.len() as u64 + 1,
            name: name.to_owned(),
        };
        users.push(user.clone());
        user
    }

    pub fn names(&self) -> Vec<String> {
        let users = self.inner.users.lock().unwrap();
        users.iter().map(|u| u.name.clone()).collect()
    }

    pub fn pool(&self) -> &db::Pool {
        &self.inner.pool
    }

    pub fn clone_count() -> usize {
        STATE_CLONES.load(Ordering::SeqCst)
    }
}

fn render_names(state: &UsersState) -> String {
    state.names().join(",")
}

fn created(user: &User) -> (StatusCode, String) {
    (StatusCode::CREATED, user.id.to_string())
}

/// Style: routes generic over the app state `S`; the app provides `UsersState` via `FromRef`.
pub mod fromref {
    use super::*;

    pub fn routes<S>() -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
        UsersState: FromRef<S>,
    {
        Router::new().route("/users", get(list).post(create))
    }

    pub async fn list(State(state): State<UsersState>) -> String {
        render_names(&state)
    }

    pub async fn create(State(state): State<UsersState>, name: String) -> (StatusCode, String) {
        created(&state.create(&name))
    }
}

/// Style: the feature applies its own state; generic `S` lets the app merge it anywhere.
pub mod with_state {
    use super::*;

    pub fn router<S>(state: UsersState) -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
    {
        fromref::routes().with_state(state)
    }
}

/// Style: handlers read `Extension<UsersState>`; nothing at compile time ties the routes to the
/// layer that inserts it.
pub mod extension {
    use super::*;
    use axum::Extension;

    pub fn routes<S>() -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
    {
        Router::new().route("/users", get(list).post(create))
    }

    async fn list(Extension(state): Extension<UsersState>) -> String {
        render_names(&state)
    }

    async fn create(Extension(state): Extension<UsersState>, name: String) -> (StatusCode, String) {
        created(&state.create(&name))
    }
}

/// Style: self-contained feature. It builds its state from what the app passes in, adds its own
/// middleware, and returns `Router` (= `Router<()>`), so the app never names `UsersState`.
pub mod bundle {
    use super::*;
    use axum::middleware;

    pub fn router(pool: db::Pool) -> Router {
        Router::new()
            .route("/users", get(fromref::list).post(fromref::create))
            .route("/users/pool", get(pool_id))
            .layer(middleware::map_response(tag_response))
            .with_state(UsersState::new(pool))
    }

    /// Variant that reports user actions to a hook (for example the users-audit bridge). The
    /// app constructs the hook, so it has to know the shared service after all.
    ///
    /// Side effect worth knowing: the private `BundleState` below derives `FromRef`, which is a
    /// second `FromRef` impl for `UsersState`. That changes the compiler errors an app gets
    /// when it forgets `UsersState` in its own state (check 2, `c2_inference_*` probes).
    pub fn router_with_events(pool: db::Pool, events: bridge_dyn::EventsHandle) -> Router {
        #[derive(Clone, FromRef)]
        struct BundleState {
            users: UsersState,
            events: bridge_dyn::EventsHandle,
        }

        bridge_dyn::routes()
            .route("/users/pool", get(pool_id))
            .layer(middleware::map_response(tag_response))
            .with_state(BundleState {
                users: UsersState::new(pool),
                events,
            })
    }

    /// Variant that opens its own pool from a url instead of receiving a shared one.
    pub fn router_from_url(url: &str) -> Router {
        router(db::Pool::open(url))
    }

    /// A conventional `/health` route, as many features would contribute.
    pub fn health_router() -> Router {
        Router::new().route("/health", get(|| async { "users ok" }))
    }

    async fn pool_id(State(state): State<UsersState>) -> String {
        state.pool().id().to_string()
    }

    async fn tag_response(mut response: Response) -> Response {
        response
            .headers_mut()
            .insert("x-feature", HeaderValue::from_static("users"));
        response
    }
}

/// Hook a bridge implements to observe users' actions (approaches C and D). Users defines it,
/// so users never depends on whoever listens.
pub trait UserEvents: Send + Sync + 'static {
    fn user_created(&self, user: &User);
}

/// The "nobody listens" hook.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoEvents;

impl UserEvents for NoEvents {
    fn user_created(&self, _user: &User) {}
}

/// Approach A: Cargo feature. With `users/audit` enabled the create handler records into
/// `audit::AuditLog` by a direct call, and the routes require the app to provide that log;
/// without the feature neither the code nor the requirement exists.
pub mod bridge_feature {
    use super::*;

    /// Whether this build of `users` contains the audit integration. Cargo decides this for the
    /// whole build graph, not per app (see the `probes` workspace).
    pub const AUDIT_COMPILED_IN: bool = cfg!(feature = "audit");

    #[cfg(feature = "audit")]
    pub fn routes<S>() -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
        UsersState: FromRef<S>,
        audit::AuditLog: FromRef<S>,
    {
        Router::new().route("/users", get(fromref::list).post(create))
    }

    #[cfg(feature = "audit")]
    async fn create(
        State(users): State<UsersState>,
        State(log): State<audit::AuditLog>,
        name: String,
    ) -> (StatusCode, String) {
        let user = users.create(&name);
        log.record(audit_entry(&user));
        created(&user)
    }

    #[cfg(not(feature = "audit"))]
    pub fn routes<S>() -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
        UsersState: FromRef<S>,
    {
        fromref::routes()
    }
}

/// Approach C: trait object registered by the app. The app state carries an `EventsHandle`;
/// the app fills it with a bridge (`users-audit`) or with `EventsHandle::none()`.
pub mod bridge_dyn {
    use super::*;

    #[derive(Clone)]
    pub struct EventsHandle(Arc<dyn UserEvents>);

    impl EventsHandle {
        pub fn new(events: impl UserEvents) -> Self {
            EventsHandle(Arc::new(events))
        }

        pub fn none() -> Self {
            EventsHandle::new(NoEvents)
        }
    }

    pub fn routes<S>() -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
        UsersState: FromRef<S>,
        EventsHandle: FromRef<S>,
    {
        Router::new().route("/users", get(fromref::list).post(create))
    }

    async fn create(
        State(users): State<UsersState>,
        State(events): State<EventsHandle>,
        name: String,
    ) -> (StatusCode, String) {
        let user = users.create(&name);
        events.0.user_created(&user);
        created(&user)
    }
}

/// Approach D: static dispatch. The app names the hook type `E` when it mounts the routes and
/// provides a value of it via `FromRef`; each `E` gets its own monomorphized handler.
pub mod bridge_generic {
    use super::*;

    pub fn routes<S, E>() -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
        UsersState: FromRef<S>,
        E: UserEvents + Clone + FromRef<S>,
    {
        Router::new().route("/users", get(fromref::list).post(create::<E>))
    }

    async fn create<E>(
        State(users): State<UsersState>,
        State(events): State<E>,
        name: String,
    ) -> (StatusCode, String)
    where
        E: UserEvents + Clone,
    {
        let user = users.create(&name);
        events.user_created(&user);
        created(&user)
    }
}

/// Async hook for static dispatch: an `async fn` in the impl, no allocation per call, but not
/// usable as `dyn` (check 4 captures the compiler error).
pub trait UserEventsAsync: Send + Sync + 'static {
    fn user_created(&self, user: &User) -> impl Future<Output = ()> + Send;
}

/// Async hook usable as `dyn`: the future has to be boxed, one heap allocation per call.
pub trait UserEventsBoxed: Send + Sync + 'static {
    fn user_created<'a>(&'a self, user: &'a User) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
}
