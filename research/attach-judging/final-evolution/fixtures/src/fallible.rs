//! di-fallible: where the error type parameter shows, and what async hooks need of di.

use std::future::Future;
use std::pin::Pin;

use di_fallible::{Builder, Cx, Event, EventAsync, Registry, Scope};
use fallible_core::Window;

#[derive(Debug)]
struct AppError;

/// The scenario's mod crates are written as `fn register(builder: &mut di::Builder)`. An app
/// whose constructors may fail has a `Builder<AppError>` and cannot run them.
fn fallible_app_old_mods() {
    #[cfg(not(feature = "fallible_app_old_mods"))]
    let mut builder = Builder::new();
    #[cfg(feature = "fallible_app_old_mods")]
    let mut builder = Builder::<AppError>::fallible();
    fallible_mod_theme::register(&mut builder);
}

/// The same for the base crate: `open_window(cx: Cx<'_>, ..)` and every method of `WindowOps`
/// take the `Cx` of a registry without errors.
fn fallible_app_old_core() {
    use fallible_core::WindowOps;
    #[cfg(not(feature = "fallible_app_old_core"))]
    let registry = Builder::new().build();
    #[cfg(feature = "fallible_app_old_core")]
    let registry = Builder::<AppError>::fallible().build();
    let cx = registry.cx();
    let mut window: Scope<Window> = cx.try_create(Window::new("main")).unwrap();
    window.resize(cx, 1, 2);
}

struct Panel;
struct Popup;

/// A mod that is generic over the error type has no infallible `create`: a nested create becomes
/// `try_attach` + `try_create`. The control is written for a registry without errors.
#[cfg(not(feature = "fallible_create_in_generic_mod"))]
fn fallible_create_in_generic_mod(builder: &mut Builder) {
    builder.attach(|cx, _: &mut Panel| cx.create(Popup));
}
#[cfg(feature = "fallible_create_in_generic_mod")]
fn fallible_create_in_generic_mod<X: 'static>(builder: &mut Builder<X>) {
    builder.attach(|cx, _: &mut Panel| cx.create(Popup));
}

enum Load {}
impl EventAsync for Load {
    type Parent = Panel;
    type Args<'a> = u32;
}

/// An async emit borrows the scope until its future is done or dropped.
async fn fallible_emit_async_holds_scope(registry: &Registry) {
    let cx = registry.cx();
    let mut scope = cx.create(Panel);
    let mut loaded = 0;
    let emit = scope.emit_async::<Load>(cx, &mut loaded);
    #[cfg(feature = "fallible_emit_async_holds_scope")]
    let exclusive = &mut *scope;
    emit.await;
    #[cfg(not(feature = "fallible_emit_async_holds_scope"))]
    let exclusive = &mut *scope;
}

struct Cache {
    hits: u32,
}

/// Without async hooks in di: a sync event whose arguments collect futures. A hook cannot put a
/// future there that keeps the child it was lent; the control copies what it needs out first.
enum Collect {}
impl Event for Collect {
    type Parent = Panel;
    type Args<'a> = Vec<Pin<Box<dyn Future<Output = u32> + 'a>>>;
}

fn fallible_async_hook_through_sync_event(builder: &mut Builder) {
    builder.attach(|_, _: &mut Panel| Cache { hits: 0 }).on::<Collect>(|_, _, cache, futures| {
        #[cfg(not(feature = "fallible_async_hook_through_sync_event"))]
        let cache = Cache { hits: cache.hits };
        futures.push(Box::pin(async move { cache.hits }));
    });
}
