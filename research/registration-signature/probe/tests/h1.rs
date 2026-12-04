//! H1: fallible and async constructors as additive methods, one erased error type, no type
//! parameter on `Builder`, `Registry` or `Cx`.

mod common;

use std::convert::Infallible;
use std::fmt;
use std::sync::{Arc, Mutex};

use common::{panic_of, show};
use di_h1::{AsyncMod, Builder, Cx, Scope};

struct Window;
struct Bar;

#[derive(Debug)]
struct Offline;

impl fmt::Display for Offline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("offline")
    }
}

impl std::error::Error for Offline {}

/// A child that writes its name to a shared list when dropped.
struct Noted(&'static str, Arc<Mutex<Vec<&'static str>>>);

impl Drop for Noted {
    fn drop(&mut self) {
        self.1.lock().unwrap().push(self.0);
    }
}

struct First(#[allow(dead_code)] Noted);
struct Second(#[allow(dead_code)] Noted);
struct Conn;

#[test]
fn infallible_create_meets_a_fallible_mod() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| 1u8);
    builder.try_attach(|_, _: &mut Window| Ok::<Conn, Offline>(Conn));
    let registry = builder.build();
    let caught = panic_of("Cx::create meets a fallible mod", || {
        let _window = registry.cx().create(Window);
    });
    assert!(caught.message.contains("`Cx::create` cannot create"));
    assert!(caught.message.contains("h1::Conn"));
    assert!(caught.message.contains("may fail or is async"));
    // Reported where `create` was called: `create` is `track_caller`.
    assert!(caught.location.contains("tests/h1.rs"), "{}", caught.location);
    // It panics before any mod runs, also when the fallible mod would succeed: the mistake
    // shows at the first create, not at the first failure.
}

#[test]
fn infallible_create_meets_an_async_mod() {
    let mut builder = Builder::new();
    builder.attach_async(async |_, _: &mut Window| Conn);
    let registry = builder.build();
    let caught = panic_of("Cx::create meets an async mod", || {
        let _window = registry.cx().create(Window);
    });
    assert!(caught.message.contains("`Cx::create` cannot create"));
    let caught = panic_of("Cx::try_create meets an async mod", || {
        let _window = registry.cx().try_create(Window);
    });
    assert!(caught.message.contains("`Cx::try_create` cannot create"));
    assert!(caught.message.contains("`Cx::create_async`"));
}

#[test]
fn declared_infallible_is_rejected_at_build() {
    let mut builder = Builder::new();
    builder.infallible::<Window>();
    builder.try_attach(|_, _: &mut Window| Ok::<Conn, Offline>(Conn));
    builder.attach_async(async |_, _: &mut Bar| ());
    builder.infallible::<Bar>();
    let caught = panic_of("build() with a declared infallible type", || {
        let _registry = builder.build();
    });
    assert!(caught.message.contains("h1::Window` is declared at"));
    assert!(caught.message.contains("h1::Bar` is declared at"));
    assert!(caught.message.contains("the patch registered at"));
}

#[test]
fn undeclared_types_are_not_checked_at_build() {
    // Without the declaration nothing is known at build about how a type will be created.
    let mut builder = Builder::new();
    builder.try_attach(|_, _: &mut Window| Ok::<Conn, Offline>(Conn));
    let _registry = builder.build();
}

#[test]
fn a_failure_rolls_back_and_keeps_the_typed_error() {
    let dropped = Arc::new(Mutex::new(Vec::new()));
    let mut builder = Builder::new();
    let list = dropped.clone();
    builder.attach(move |_, _: &mut Window| First(Noted("first", list.clone())));
    let list = dropped.clone();
    builder.attach(move |_, _: &mut Window| Second(Noted("second", list.clone())));
    builder.try_attach(|_, _: &mut Window| Err::<Conn, Offline>(Offline));
    let registry = builder.build();
    let error = registry.cx().try_create(Window).map(|_| ()).unwrap_err();
    assert_eq!(*dropped.lock().unwrap(), ["second", "first"]);
    assert_eq!(error.parent(), std::any::type_name::<Window>());
    assert_eq!(error.child(), std::any::type_name::<Conn>());
    assert!(error.site().file().replace('\\', "/").ends_with("tests/h1.rs"));
    assert!(error.downcast_ref::<Offline>().is_some());
    assert!(error.is::<Offline>());
    assert!(!error.is::<std::io::Error>());
    let source = std::error::Error::source(&error).expect("the constructor's error");
    assert!(source.downcast_ref::<Offline>().is_some());
    show("Display of di::Error", &error);
    show("Debug of di::Error", format!("{error:?}"));
}

#[test]
fn a_fallible_mod_of_a_nested_parent_reaches_the_mod_that_creates_it() {
    // The bar's mod may fail. A mod of `Window` that creates the bar with `cx.create` panics:
    // the crate of that mod has to change to `try_attach` and `try_create`.
    let mut builder = Builder::new();
    builder.attach(|cx, _: &mut Window| cx.create(Bar));
    builder.try_attach(|_, _: &mut Bar| Err::<Conn, Offline>(Offline));
    let registry = builder.build();
    let caught = panic_of("a nested create with cx.create meets a fallible mod", || {
        let _window = registry.cx().try_create(Window);
    });
    assert!(caught.message.contains("cannot create `h1::Bar`"));

    let mut builder = Builder::new();
    builder.try_attach(|cx, _: &mut Window| cx.try_create(Bar));
    builder.try_attach(|_, _: &mut Bar| Err::<Conn, Offline>(Offline));
    let registry = builder.build();
    let error = registry.cx().try_create(Window).map(|_| ()).unwrap_err();
    assert_eq!(error.parent(), std::any::type_name::<Window>());
    // The innermost constructor's error is still found by its type.
    assert!(error.downcast_ref::<Offline>().is_some());
    show("Display of a nested di::Error", &error);
}

#[test]
fn async_create_runs_sync_fallible_and_async_mods_in_order() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| 1u8);
    builder.try_attach(|_, _: &mut Window| Ok::<u16, Offline>(2));
    let name = String::from("three");
    builder.attach_async(async move |_, _: &mut Window| {
        support::yield_now().await;
        name.clone()
    });
    let registry = builder.build();
    let window = support::block_on(registry.cx().create_async(Window)).unwrap();
    assert_eq!(Scope::child::<u8>(&window), Some(&1));
    assert_eq!(Scope::child::<u16>(&window), Some(&2));
    assert_eq!(Scope::child::<String>(&window).map(String::as_str), Some("three"));
}

#[test]
fn dropping_an_async_create_mid_way_rolls_back() {
    let dropped = Arc::new(Mutex::new(Vec::new()));
    let mut builder = Builder::new();
    let list = dropped.clone();
    builder.attach(move |_, _: &mut Window| First(Noted("first", list.clone())));
    builder.attach_async(async |_, _: &mut Window| {
        support::yield_now().await;
        Conn
    });
    let registry = builder.build();
    {
        let mut future = std::pin::pin!(registry.cx().create_async(Window));
        let waker = std::task::Waker::noop();
        let mut context = std::task::Context::from_waker(waker);
        assert!(future.as_mut().poll(&mut context).is_pending());
        assert!(dropped.lock().unwrap().is_empty());
    }
    assert_eq!(*dropped.lock().unwrap(), ["first"]);
}

/// An async constructor written as an impl: its configuration is a field.
struct Fetch {
    fail: bool,
}

impl AsyncMod<Window> for Fetch {
    type Child = Conn;
    type Error = Offline;

    async fn construct(&self, _: Cx<'_>, _: &mut Window) -> Result<Conn, Offline> {
        support::yield_now().await;
        if self.fail { Err(Offline) } else { Ok(Conn) }
    }
}

struct Plain;

impl AsyncMod<Bar> for Plain {
    type Child = u8;
    type Error = Infallible;

    async fn construct(&self, _: Cx<'_>, _: &mut Bar) -> Result<u8, Infallible> {
        Ok(7)
    }
}

#[test]
fn async_mod_written_as_an_impl() {
    let mut builder = Builder::new();
    builder.attach_async_mod(Fetch { fail: true });
    builder.attach_async_mod(Plain);
    let registry = builder.build();
    let error = support::block_on(registry.cx().create_async(Window)).map(|_| ()).unwrap_err();
    assert!(error.is::<Offline>());
    assert!(error.site().file().replace('\\', "/").ends_with("tests/h1.rs"));
    let bar = support::block_on(registry.cx().create_async(Bar)).unwrap();
    assert_eq!(Scope::child::<u8>(&bar), Some(&7));
}

#[test]
fn a_future_returned_by_a_sync_constructor_is_attached_unrun() {
    // A mistake that compiles: `attach` with a closure that returns an async block attaches the
    // future as the child. Nothing awaits it; nothing warns.
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| async { Conn });
    let registry = builder.build();
    let window = registry.cx().create(Window);
    assert_eq!(Scope::child_count(&window), 1);
}

#[test]
fn types_without_mods_and_infallible_types_keep_create() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| 1u8);
    let registry = builder.build();
    let cx = registry.cx();
    let window = cx.create(Window);
    assert_eq!(Scope::child::<u8>(&window), Some(&1));
    let _bar = cx.create(Bar);
    // `try_create` and `create_async` serve infallible types too.
    assert!(cx.try_create(Window).is_ok());
    assert!(support::block_on(cx.create_async(Window)).is_ok());
}
