//! What hooks add to fallible and async constructors, on `di-fallible`.
//!
//! H1: a hook in an app with errors. H2 to H4: an async hook, which needs a new event kind, a new
//! erased form and a new emit in di (the block marked EVO-ASYNC-HOOKS in the copy).

use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

use di::{Builder, Event, EventAsync, EventMut, Scope};

struct Document {
    path: String,
    text: String,
}

fn document(path: &str) -> Document {
    Document { path: path.to_string(), text: String::new() }
}

#[derive(Debug, PartialEq)]
struct Refused(&'static str);

/// H1. With an error type in the registry, the `Cx` a hook receives creates with `try_create`.
/// A hook returns nothing, and an emit returns nothing: the error of a create inside a hook has
/// nowhere to go in di. It leaves through the event's arguments, as the event's own failure.
#[test]
fn h1_a_hook_cannot_pass_on_the_error_of_a_create() {
    struct Preview;

    /// The event carries its own way to fail.
    enum Opened {}
    impl EventMut for Opened {
        type Parent = Document;
        type Args<'a> = Result<Option<Scope<Preview>>, String>;
    }

    let mut builder = Builder::<Refused>::fallible();
    builder.try_attach(|_, _: &mut Preview| -> Result<(), Refused> { Err(Refused("no display")) });
    builder.on_mut::<Opened>(|cx, _, outcome| {
        // `cx.create` does not exist here: the registry's constructors may fail.
        *outcome = cx.try_create(Preview).map(Some).map_err(|refused| format!("preview failed: {refused:?}"));
    });
    let registry = builder.build();
    let cx = registry.cx();
    let mut scope = cx.try_create(document("a.txt")).unwrap();
    let mut outcome = Ok(None);
    scope.emit_mut::<Opened>(cx, &mut outcome);
    assert_eq!(outcome.map(|_| ()), Err("preview failed: Refused(\"no display\")".to_string()));
}

/// Pending `self.0` times, then ready.
struct Yield(u32);
impl Future for Yield {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if self.0 == 0 {
            return Poll::Ready(());
        }
        self.0 -= 1;
        Poll::Pending
    }
}

fn poll_to_end<T>(future: impl Future<Output = T>) -> (T, u32) {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    let mut polls = 1;
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return (value, polls),
            Poll::Pending => polls += 1,
        }
    }
}

/// An event with async hooks: loading a document.
enum Load {}
impl EventAsync for Load {
    type Parent = Document;
    type Args<'a> = LoadArgs<'a>;
}
struct LoadArgs<'a> {
    log: &'a mut Vec<String>,
}

/// The same marker as a sync event, to see the two kinds side by side.
impl Event for Load {
    type Parent = Document;
    type Args<'a> = LoadArgs<'a>;
}

struct Cache {
    hits: u32,
}
struct Index {
    words: usize,
}

/// H2. Async hooks: written as async closures without annotations, lent the parent, their own
/// child and the arguments across awaits, run in registration order.
#[test]
fn h2_async_hooks_keep_what_they_are_lent_across_awaits() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Document| Cache { hits: 7 }).on_async::<Load>(async |_, document, cache, load| {
        Yield(2).await;
        load.log.push(format!("cache of {} has {} hits", document.path, cache.hits));
    });
    builder
        .attach(|_, document: &mut Document| Index { words: document.text.len() })
        .on_async::<Load>(async |_, _, index, load| {
            load.log.push(format!("index starts at {} words", index.words));
            Yield(1).await;
            load.log.push("index done".to_string());
        })
        .on::<Load>(|_, _, _, load| load.log.push("sync hook of the same marker".to_string()));
    let registry = builder.build();
    let cx = registry.cx();
    let scope = cx.create(document("a.txt"));

    let mut log = Vec::new();
    let ((), polls) = poll_to_end(scope.emit_async::<Load>(cx, &mut LoadArgs { log: &mut log }));
    println!("H2 fallible: {polls} polls, {log:?}");
    assert_eq!(log, ["cache of a.txt has 7 hits", "index starts at 0 words", "index done"]);
    assert_eq!(polls, 4);

    // The sync emit of the same marker runs the sync hooks only: two kinds, two tables.
    log.clear();
    scope.emit::<Load>(cx, &mut LoadArgs { log: &mut log });
    assert_eq!(log, ["sync hook of the same marker"]);
}

/// H3. An async emit borrows the scope until its future is done. While it is suspended nothing
/// else can use the scope mutably: the compiler says so (fixture `fallible_emit_async_holds_scope`).
/// Dropping the future in the middle leaves the hooks after it unrun, like a panic in a hook.
#[test]
fn h3_cancelling_an_async_emit_stops_between_hooks() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Document| Cache { hits: 0 }).on_async::<Load>(async |_, _, _, load| {
        load.log.push("first before".to_string());
        Yield(1).await;
        load.log.push("first after".to_string());
    });
    builder.attach(|_, _: &mut Document| Index { words: 0 }).on_async::<Load>(async |_, _, _, load| {
        load.log.push("second".to_string());
    });
    let registry = builder.build();
    let cx = registry.cx();
    let scope = cx.create(document("a.txt"));
    let mut log = Vec::new();
    {
        let mut args = LoadArgs { log: &mut log };
        let mut emit = pin!(scope.emit_async::<Load>(cx, &mut args));
        assert!(emit.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    }
    assert_eq!(log, ["first before"]);
}

/// H4. An async create borrows the registry through its `Cx`. A task that an executor keeps
/// (`'static`, also on a single-threaded executor) therefore owns its way to the registry: an
/// `Rc` moved into the task, borrowed inside it. Nothing of di is needed for that.
#[test]
fn h4_an_async_create_in_a_task_that_owns_the_registry() {
    use std::rc::Rc;

    fn spawn_local<T: 'static>(task: impl Future<Output = T> + 'static) -> T {
        poll_to_end(task).0
    }

    let mut builder = Builder::new();
    builder.attach_async(async |_, document: &mut Document| {
        Yield(1).await;
        document.text.push_str("loaded");
    });
    let registry = Rc::new(builder.build());
    let for_task = Rc::clone(&registry);
    let text = spawn_local(async move {
        let cx = for_task.cx();
        let Ok(scope) = cx.create_async(document("a.txt")).await;
        scope.text.clone()
    });
    assert_eq!(text, "loaded");
}
