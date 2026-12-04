//! Constructors that fail and constructors that are async: the creates that run them, the error
//! a failed create returns, and the checks that keep a create from meeting a mod it cannot run.

mod common;

use std::any::type_name;
use std::convert::Infallible;
use std::fmt;
use std::task::{Context, Waker};

use common::{Noisy, Trace, block_on, panic_of, yield_now};
use di::{AsyncMod, Builder, Cx, Plugin, Scope};

struct Window;
struct Bar;
struct Conn;

#[derive(Debug)]
struct Offline;

impl fmt::Display for Offline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("offline")
    }
}

impl std::error::Error for Offline {}

struct First(#[allow(dead_code)] Noisy);
struct Second(#[allow(dead_code)] Noisy);

#[test]
fn create_meets_a_fallible_mod_and_panics_before_any_mod_runs() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    let seen = trace.clone();
    builder.attach(move |_, _: &mut Window| First(Noisy("first", seen.clone())));
    builder.try_attach(|_, _: &mut Window| Ok::<Conn, Offline>(Conn));
    let registry = builder.build();
    let (message, raised_at) = panic_of(|| registry.cx().create(Window)).expect("a panic");
    assert!(
        message.starts_with(&format!(
            "di: `Cx::create` cannot create `{}`: the mod that attaches `{}` registered at {}",
            type_name::<Window>(),
            type_name::<Conn>(),
            file!()
        )),
        "{message}"
    );
    assert!(
        message.ends_with(&format!(
            "may fail or is async; create `{}` with `Cx::try_create`, or `Cx::create_async` if \
             one of them is async",
            type_name::<Window>()
        )),
        "{message}"
    );
    // Reported where `create` was called, and before the first mod ran: the mistake shows at the
    // first create, not at the first failure.
    assert!(raised_at.starts_with(file!()), "{raised_at}");
    assert!(trace.take().is_empty());
}

#[test]
fn create_and_try_create_meet_an_async_mod() {
    let mut builder = Builder::new();
    builder.attach_async(async |_, _: &mut Window| Conn);
    let registry = builder.build();
    let (message, _) = panic_of(|| registry.cx().create(Window)).expect("a panic");
    assert!(message.contains("`Cx::create` cannot create"), "{message}");
    let (message, raised_at) = panic_of(|| registry.cx().try_create(Window)).expect("a panic");
    assert!(
        message.contains("`Cx::try_create` cannot create"),
        "{message}"
    );
    assert!(message.contains("is async; create"), "{message}");
    assert!(message.ends_with("with `Cx::create_async`"), "{message}");
    assert!(raised_at.starts_with(file!()), "{raised_at}");
}

#[test]
fn a_type_declared_infallible_is_rejected_at_build_with_every_problem() {
    let mut builder = Builder::new();
    builder.infallible::<Window>();
    builder.try_attach(|_, _: &mut Window| Ok::<Conn, Offline>(Conn));
    builder.attach_async(async |_, _: &mut Bar| ());
    builder.infallible::<Bar>();
    let (message, raised_at) = panic_of(|| builder.build()).expect("a panic");
    assert!(
        message.starts_with("di: the registry cannot be built:\n- "),
        "{message}"
    );
    let lines: Vec<&str> = message.lines().skip(1).collect();
    assert_eq!(lines.len(), 2, "{message}");
    // Sorted: the problem of `Bar` before the one of `Window`.
    assert!(
        lines[0].starts_with(&format!(
            "- `{}` is declared at {}",
            type_name::<Bar>(),
            file!()
        )),
        "{message}"
    );
    assert!(lines[0].contains("the patch registered at"), "{message}");
    assert!(
        lines[1].contains(&format!(
            "but the mod that attaches `{}` registered at",
            type_name::<Conn>()
        )),
        "{message}"
    );
    assert!(
        lines[1].ends_with("needs `Cx::try_create` or `Cx::create_async`"),
        "{message}"
    );
    assert!(raised_at.starts_with(file!()), "{raised_at}");
}

#[test]
fn a_type_that_is_not_declared_is_not_checked_at_build() {
    // Without the declaration, `build` does not know how the type will be created.
    let mut builder = Builder::new();
    builder.try_attach(|_, _: &mut Window| Ok::<Conn, Offline>(Conn));
    let _registry = builder.build();
}

#[test]
fn a_failure_rolls_back_and_keeps_the_typed_error() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    let seen = trace.clone();
    builder.attach(move |_, _: &mut Window| First(Noisy("first", seen.clone())));
    let seen = trace.clone();
    builder.attach(move |_, _: &mut Window| Second(Noisy("second", seen.clone())));
    let line = line!() + 1;
    builder.try_attach(|_, _: &mut Window| Err::<Conn, Offline>(Offline));
    let seen = trace.clone();
    builder.attach(move |_, _: &mut Window| -> u8 {
        seen.push("after the failure");
        3
    });
    let registry = builder.build();
    let Err(error) = registry.cx().try_create(Window) else {
        panic!("the third mod fails")
    };
    assert_eq!(trace.take(), ["drop second", "drop first"]);
    assert_eq!(error.parent(), type_name::<Window>());
    assert_eq!(error.child(), type_name::<Conn>());
    assert_eq!(error.site().file(), file!());
    assert_eq!(error.site().line(), line);
    // Registered outside of any plugin.
    assert_eq!(error.registered_by(), None);
    assert!(error.downcast_ref::<Offline>().is_some());
    assert!(error.is::<Offline>());
    assert!(!error.is::<std::io::Error>());
    let source = std::error::Error::source(&error).expect("the constructor's error");
    assert!(source.downcast_ref::<Offline>().is_some());
    assert_eq!(
        error.to_string(),
        format!(
            "creating `{}`: the mod that attaches `{}` registered at {} failed: offline",
            type_name::<Window>(),
            type_name::<Conn>(),
            error.site()
        )
    );
    assert!(format!("{error:?}").starts_with("Error { parent: "));
}

#[test]
fn a_failing_patch_is_named_as_a_patch() {
    let mut builder = Builder::new();
    builder.try_attach(|_, _: &mut Window| Err::<(), Offline>(Offline));
    let registry = builder.build();
    let Err(error) = registry.cx().try_create(Window) else {
        panic!("the patch fails")
    };
    assert_eq!(error.child(), "()");
    assert!(error.to_string().contains(": the patch registered at "));
}

#[test]
fn a_fallible_mod_of_a_nested_parent_reaches_the_mod_that_creates_it() {
    // The bar's mod may fail. A mod of `Window` that creates the bar with `cx.create` panics:
    // it has to be registered with `try_attach` and create the bar with `try_create`.
    let mut builder = Builder::new();
    builder.attach(|cx, _: &mut Window| cx.create(Bar));
    builder.try_attach(|_, _: &mut Bar| Err::<Conn, Offline>(Offline));
    let registry = builder.build();
    let (message, _) = panic_of(|| registry.cx().try_create(Window)).expect("a panic");
    assert!(
        message.contains(&format!("cannot create `{}`", type_name::<Bar>())),
        "{message}"
    );

    let mut builder = Builder::new();
    builder.try_attach(|cx, _: &mut Window| cx.try_create(Bar));
    builder.try_attach(|_, _: &mut Bar| Err::<Conn, Offline>(Offline));
    let registry = builder.build();
    let Err(error) = registry.cx().try_create(Window) else {
        panic!("the bar's mod fails")
    };
    assert_eq!(error.parent(), type_name::<Window>());
    assert_eq!(error.child(), type_name::<Scope<Bar>>());
    // The innermost constructor's error is still found by its type, and the display chains.
    assert!(error.is::<Offline>());
    let text = error.to_string();
    assert!(
        text.contains(&format!("failed: creating `{}`: ", type_name::<Bar>())),
        "{text}"
    );
    assert!(text.ends_with("failed: offline"), "{text}");
}

#[test]
fn question_mark_passes_on_the_error_of_a_nested_create() {
    let mut builder = Builder::new();
    builder.try_attach(|cx, _: &mut Window| {
        let bar = cx.try_create(Bar)?;
        Ok::<_, di::Error>(Scope::child_count(&bar))
    });
    builder.try_attach(|_, _: &mut Bar| Ok::<_, Offline>(Conn));
    let registry = builder.build();
    let window = registry.cx().try_create(Window).expect("nothing fails");
    assert_eq!(Scope::child::<usize>(&window), Some(&1));
}

#[test]
fn a_create_that_succeeds_keeps_every_child() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| 1u8);
    builder.try_attach(|_, _: &mut Window| Ok::<u16, Offline>(2));
    let registry = builder.build();
    let window = registry.cx().try_create(Window).expect("nothing fails");
    assert_eq!(Scope::child::<u8>(&window), Some(&1));
    assert_eq!(Scope::child::<u16>(&window), Some(&2));
}

#[test]
fn an_async_create_runs_sync_fallible_and_async_mods_in_order() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    let seen = trace.clone();
    builder.attach(move |_, _: &mut Window| {
        seen.push("sync");
        1u8
    });
    let seen = trace.clone();
    builder.try_attach(move |_, _: &mut Window| {
        seen.push("fallible");
        Ok::<u16, Offline>(2)
    });
    let name = String::from("three");
    let seen = trace.clone();
    builder.attach_async(async move |_, _: &mut Window| {
        yield_now().await;
        seen.push("async");
        name.clone()
    });
    let seen = trace.clone();
    builder.try_attach_async(async move |_, _: &mut Window| {
        yield_now().await;
        seen.push("fallible async");
        Ok::<u32, Offline>(4)
    });
    let registry = builder.build();
    let window = block_on(registry.cx().create_async(Window)).expect("nothing fails");
    assert_eq!(
        trace.take(),
        ["sync", "fallible", "async", "fallible async"]
    );
    assert_eq!(Scope::child::<u8>(&window), Some(&1));
    assert_eq!(Scope::child::<u16>(&window), Some(&2));
    assert_eq!(
        Scope::child::<String>(&window).map(String::as_str),
        Some("three")
    );
    assert_eq!(Scope::child::<u32>(&window), Some(&4));
}

#[test]
fn an_async_constructor_that_fails_rolls_back() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    let seen = trace.clone();
    builder.attach(move |_, _: &mut Window| First(Noisy("first", seen.clone())));
    builder.try_attach_async(async |_, _: &mut Window| {
        yield_now().await;
        Err::<Conn, Offline>(Offline)
    });
    let registry = builder.build();
    let Err(error) = block_on(registry.cx().create_async(Window)) else {
        panic!("the async mod fails")
    };
    assert_eq!(trace.take(), ["drop first"]);
    assert!(error.is::<Offline>());
    assert_eq!(error.site().file(), file!());
}

#[test]
fn dropping_an_async_create_mid_way_rolls_back() {
    let trace = Trace::default();
    let mut builder = Builder::new();
    let seen = trace.clone();
    builder.attach(move |_, _: &mut Window| First(Noisy("first", seen.clone())));
    builder.attach_async(async |_, _: &mut Window| {
        yield_now().await;
        Conn
    });
    let registry = builder.build();
    {
        let mut future = std::pin::pin!(registry.cx().create_async(Window));
        let mut context = Context::from_waker(Waker::noop());
        assert!(future.as_mut().poll(&mut context).is_pending());
        assert!(trace.take().is_empty());
    }
    assert_eq!(trace.take(), ["drop first"]);
}

/// An async constructor written as an impl: its configuration is a field.
struct Fetch {
    fail: bool,
}

impl AsyncMod<Window> for Fetch {
    type Child = Conn;
    type Error = Offline;

    async fn construct(&self, _: Cx<'_>, _: &mut Window) -> Result<Conn, Offline> {
        yield_now().await;
        if self.fail { Err(Offline) } else { Ok(Conn) }
    }
}

/// A plugin that is its own async mod.
struct Seven;

impl AsyncMod<Bar> for Seven {
    type Child = u8;
    type Error = Infallible;

    async fn construct(&self, cx: Cx<'_>, _: &mut Bar) -> Result<u8, Infallible> {
        Ok(7 + u8::try_from(cx.depth()).unwrap_or(0))
    }
}

impl Plugin for Seven {
    fn register(self, builder: &mut Builder) {
        builder.attach_async_mod(self);
    }
}

#[test]
fn an_async_mod_written_as_an_impl() {
    let mut builder = Builder::new();
    builder.attach_async_mod(Fetch { fail: true });
    builder.add(Seven);
    let registry = builder.build();
    let Err(error) = block_on(registry.cx().create_async(Window)) else {
        panic!("the fetch fails")
    };
    assert!(error.is::<Offline>());
    assert_eq!(error.site().file(), file!());
    // Nested one level, like every constructor.
    let bar = block_on(registry.cx().create_async(Bar)).expect("nothing fails");
    assert_eq!(Scope::child::<u8>(&bar), Some(&8));
    let (message, _) = panic_of(|| registry.cx().create(Bar)).expect("a panic");
    assert!(
        message.contains(&format!("registered at {}", file!())) && message.contains("by `"),
        "{message}"
    );

    let mut builder = Builder::new();
    builder.attach_async_mod(Fetch { fail: false });
    let registry = builder.build();
    let window = block_on(registry.cx().create_async(Window)).expect("nothing fails");
    assert_eq!(Scope::child_count(&window), 1);
}

#[test]
fn try_create_and_create_async_serve_types_that_cannot_fail() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| 1u8);
    let registry = builder.build();
    let cx = registry.cx();
    let window = cx.create(Window);
    assert_eq!(Scope::child::<u8>(&window), Some(&1));
    // A type without mods, through every create.
    let _bar = cx.create(Bar);
    assert!(cx.try_create(Bar).is_ok());
    assert!(block_on(cx.create_async(Bar)).is_ok());
    // A type whose mods cannot fail, through the stronger creates.
    let window = cx.try_create(Window).expect("nothing fails");
    assert_eq!(Scope::child::<u8>(&window), Some(&1));
    let window = block_on(cx.create_async(Window)).expect("nothing fails");
    assert_eq!(Scope::child::<u8>(&window), Some(&1));
}

#[test]
fn an_async_create_counts_toward_the_depth_limit() {
    struct Countdown(u32);
    let mut builder = Builder::new();
    builder.max_depth(2);
    builder.attach_async(async |cx, countdown: &mut Countdown| {
        if countdown.0 > 0 {
            Box::pin(cx.create_async(Countdown(countdown.0 - 1)))
                .await
                .map(|scope| Scope::child_count(&scope))
                .unwrap_or(0)
        } else {
            0
        }
    });
    let registry = builder.build();
    assert!(block_on(registry.cx().create_async(Countdown(1))).is_ok());
    let (message, _) =
        panic_of(|| block_on(registry.cx().create_async(Countdown(2)))).expect("a panic");
    assert!(
        message.contains("inside 2 nested creates and emits"),
        "{message}"
    );
}

#[test]
fn the_sizes_the_docs_state() {
    assert_eq!(size_of::<di::Error>(), 2 * size_of::<usize>());
    // The result needs a bit pattern that neither a scope nor an error uses. A scope has one of
    // its own only where its parent has one, as a `bool` or a `String` has.
    assert_eq!(
        size_of::<Result<Scope<String>, di::Error>>(),
        size_of::<Scope<String>>()
    );
    assert_eq!(
        size_of::<Result<Scope<bool>, di::Error>>(),
        size_of::<Scope<bool>>()
    );
    assert_eq!(
        size_of::<Result<Scope<u64>, di::Error>>(),
        size_of::<Scope<u64>>() + size_of::<usize>()
    );
}

#[test]
fn what_the_check_of_the_child_type_does_not_see() {
    // A future or a `Result` that `attach` is not shown as one is kept as a child, as any other
    // value: inside another type, and where the child type is a type parameter.
    fn forward<C: 'static>(
        builder: &mut Builder,
        constructor: impl Fn(Cx<'_>, &mut Window) -> C + Send + Sync + 'static,
    ) {
        builder.attach(constructor);
    }

    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| Some(Err::<u8, Offline>(Offline)));
    forward(&mut builder, |_, _| async { 1u8 });
    let registry = builder.build();
    let window = registry.cx().create(Window);
    assert_eq!(Scope::child_count(&window), 2);
    assert!(Scope::child::<Option<Result<u8, Offline>>>(&window).is_some());
}
