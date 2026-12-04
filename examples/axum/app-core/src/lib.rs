//! The base crate of the service. It defines two parent types and the events that feature crates
//! hook into, and knows no feature:
//!
//! - [`App`] is the service as it is put together at startup. Features mod it: they merge their
//!   routes into [`App::router`], add [`Probe`]s, and keep what they run for the life of the app
//!   in a child. After every mod ran, [`router`] emits [`Wrap`], where middleware is layered
//!   around the finished set of routes. [`shutdown`] emits [`Shutdown`].
//! - [`Op`] is one unit of work inside a request: an action on a subject by an actor. Handlers
//!   run it through [`Core::run`]. Features mod it to resolve the actor, keep per-operation
//!   state, veto it ([`Authorize`]), observe its changes ([`Changed`]) and its end
//!   ([`Finished`]). Its scope dies when the operation ends.
//!
//! A `Scope` is not `Send`, and axum needs handler futures that are. [`Core::run`] therefore
//! runs each operation on a thread of a [`LocalPoolHandle`], where its scope may live across
//! `.await`; the handler awaits the result, which is `Send`.

use std::future::Future;
use std::mem;
use std::pin::Pin;
use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use di::{Cx, EventMut, Registry, Scope};
use tokio_util::task::LocalPoolHandle;

/// The service while it runs. Created once by [`start`]; its scope stays on the thread that
/// serves, and its children are dropped, newest first, when the server stops.
pub struct App {
    pub name: String,
    /// What handlers need to run operations. Features clone it into their routers' state.
    pub core: Core,
    /// The routes so far. Each feature merges its own in its constructor.
    pub router: Router,
    /// Checks of the services the app depends on, reported by whoever serves health.
    pub probes: Vec<Probe>,
}

/// A named check that answers whether a dependency is usable.
#[derive(Clone)]
pub struct Probe {
    pub name: &'static str,
    pub check: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl Probe {
    pub fn new(name: &'static str, check: impl Fn() -> bool + Send + Sync + 'static) -> Probe {
        Probe {
            name,
            check: Arc::new(check),
        }
    }
}

/// Emitted once, after every mod of [`App`] ran: the routes are complete, and a hook that
/// layers middleware on [`App::router`] wraps all of them, whatever order the features were
/// registered in.
pub enum Wrap {}

impl EventMut for Wrap {
    type Parent = App;
    type Args<'a> = ();
}

/// Emitted once when the server has stopped taking requests. Hooks are synchronous; a hook
/// that has to wait for something (a writer to flush) hands a future to
/// [`ShutdownArgs::wait_for`], and [`shutdown`] awaits all of them before it returns.
pub enum Shutdown {}

impl EventMut for Shutdown {
    type Parent = App;
    type Args<'a> = ShutdownArgs;
}

#[derive(Default)]
pub struct ShutdownArgs {
    pending: Vec<Pin<Box<dyn Future<Output = ()> + Send>>>,
}

impl ShutdownArgs {
    pub fn wait_for(&mut self, done: impl Future<Output = ()> + Send + 'static) {
        self.pending.push(Box::pin(done));
    }
}

/// Creates the app through `registry`: every feature registered there mods it.
///
/// `workers` is the number of threads that run operations, see [`Core::run`].
pub fn start(registry: &Arc<Registry>, name: &str, workers: usize) -> Scope<App> {
    let core = Core {
        registry: Arc::clone(registry),
        pool: LocalPoolHandle::new(workers),
    };
    registry.cx().create(App {
        name: name.to_string(),
        core,
        router: Router::new(),
        probes: Vec::new(),
    })
}

/// Lets the features wrap the finished routes ([`Wrap`]) and takes the router out to be
/// served. The app keeps its children.
pub fn router(cx: Cx<'_>, app: &mut Scope<App>) -> Router {
    cx.emit_mut::<Wrap>(app, &mut ());
    mem::take(&mut app.router)
}

/// Emits [`Shutdown`] and waits for what the hooks handed over. The caller drops the app
/// afterwards, which drops the features' children.
pub async fn shutdown(cx: Cx<'_>, app: &mut Scope<App>) {
    let mut args = ShutdownArgs::default();
    cx.emit_mut::<Shutdown>(app, &mut args);
    for done in args.pending {
        done.await;
    }
}

/// What a handler needs to run operations: the registry that creates them and the threads they
/// run on. Cheap to clone, `Send` and `Sync`, so it goes into a router's state.
#[derive(Clone)]
pub struct Core {
    registry: Arc<Registry>,
    pool: LocalPoolHandle,
}

impl Core {
    /// Runs one operation: creates it, lets the mods veto it, runs `work` unless one did, and
    /// emits [`Finished`] with the outcome, also for a vetoed operation. The scope of the
    /// operation, and what the mods attached to it, is dropped before this returns.
    ///
    /// `work` gets the operation's scope and may hold it across `.await`. That is why it runs
    /// on a thread of the pool instead of in the handler's future, which has to be `Send`.
    pub async fn run<R, W>(&self, op: Op, work: W) -> Result<R, OpError>
    where
        R: Send + 'static,
        W: AsyncFnOnce(Cx<'_>, &mut Scope<Op>) -> Result<R, OpError> + Send + 'static,
    {
        let registry = Arc::clone(&self.registry);
        let task = self.pool.spawn_pinned(move || async move {
            let cx = registry.cx();
            let mut op = cx.create(op);
            let mut verdict = Verdict::default();
            cx.emit_mut::<Authorize>(&mut op, &mut verdict);
            let result = match verdict.denied {
                Some(denied) => Err(denied),
                None => work(cx, &mut op).await,
            };
            let mut outcome = Outcome {
                status: match &result {
                    Ok(_) => StatusCode::OK,
                    Err(error) => error.status,
                },
            };
            cx.emit_mut::<Finished>(&mut op, &mut outcome);
            result
        });
        // A panic in a mod or in `work` ends the task; its scope was dropped while unwinding.
        task.await.unwrap_or_else(|_| {
            Err(OpError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "operation panicked",
            ))
        })
    }
}

/// Whether an operation changes state. Mods decide what each kind needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

/// One unit of work inside a request.
pub struct Op {
    /// What is done, `account.create` for one.
    pub action: &'static str,
    pub access: Access,
    /// What it is done to. The work may name it more exactly once it knows, an id for one.
    pub subject: String,
    /// The headers of the request, for mods that need them.
    pub headers: HeaderMap,
    /// Who does it, if a mod could tell.
    pub actor: Option<String>,
}

impl Op {
    pub fn new(
        action: &'static str,
        access: Access,
        subject: impl Into<String>,
        headers: HeaderMap,
    ) -> Op {
        Op {
            action,
            access,
            subject: subject.into(),
            headers,
            actor: None,
        }
    }
}

/// Emitted after the mods of an [`Op`] ran and before its work: a hook that denies the
/// operation stops the work. The first denial is the answer.
pub enum Authorize {}

impl EventMut for Authorize {
    type Parent = Op;
    type Args<'a> = Verdict;
}

#[derive(Default)]
pub struct Verdict {
    denied: Option<OpError>,
}

impl Verdict {
    pub fn deny(&mut self, error: OpError) {
        self.denied.get_or_insert(error);
    }
}

/// Emitted by the work of an operation for each change it made, through [`changed`].
pub enum Changed {}

impl EventMut for Changed {
    type Parent = Op;
    type Args<'a> = Change;
}

#[non_exhaustive]
pub struct Change {
    pub what: String,
}

/// Records a change made by the operation `op`.
pub fn changed(cx: Cx<'_>, op: &mut Scope<Op>, what: impl Into<String>) {
    cx.emit_mut::<Changed>(op, &mut Change { what: what.into() });
}

/// Emitted when an operation ended, whether its work ran or not.
pub enum Finished {}

impl EventMut for Finished {
    type Parent = Op;
    type Args<'a> = Outcome;
}

#[non_exhaustive]
pub struct Outcome {
    /// `200 OK` for work that succeeded; otherwise the status of the error.
    pub status: StatusCode,
}

/// Why an operation did not succeed; also its response.
#[derive(Debug)]
pub struct OpError {
    pub status: StatusCode,
    pub message: String,
}

impl OpError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> OpError {
        OpError {
            status,
            message: message.into(),
        }
    }
}

impl IntoResponse for OpError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({ "error": self.message })),
        )
            .into_response()
    }
}
