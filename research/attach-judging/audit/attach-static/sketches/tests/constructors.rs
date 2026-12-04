//! Fallible and async constructors, sketched as traits next to `di::Mod` on bare mod lists
//! (`(newest, (.., ()))`, as inside a registry slot). Nothing here touches the sync, infallible
//! path, which is the point: a list is walked by one trait, so each kind of constructor gets its
//! own trait and its own list impl, and a registry would offer `try_create` or an async `create`
//! only when asked for.
//!
//! Shown: the error of a list is a sum type built from the mods' own error types, with no
//! allocation and no conversion bound, and says which mod failed; a failed create rolls back in
//! reverse order through ordinary drops; a list without fallible mods has an uninhabited error,
//! so its `Result` is the size of the children and `let Ok(..) =` is irrefutable; an async list is
//! one unboxed future, and dropping it midway drops the children built so far.
//!
//! Left open: how sync, fallible and async mods mix in one slot (each registration would have to
//! be wrapped into the widest kind in use, as `Sure` does here), concurrent async constructors
//! (they share `&mut parent`, so this sketch awaits them in order), and `Send` bounds on the
//! futures of generic code.

use std::cell::RefCell;
use std::num::ParseIntError;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

type Log = Rc<RefCell<Vec<String>>>;

/// Writes "drop <label>" into the log when dropped.
struct Note(Log, &'static str);

impl Drop for Note {
    fn drop(&mut self) {
        self.0.borrow_mut().push(format!("drop {}", self.1));
    }
}

// Fallible constructors.

/// The error of a list in which nothing can fail.
#[derive(Debug, PartialEq)]
enum Never {}

/// Which mod of a list failed: the one registered last, or an earlier one.
#[derive(Debug, PartialEq)]
enum Failed<Last, Earlier> {
    Last(Last),
    Earlier(Earlier),
}

trait TryMod<P> {
    type Child;
    type Error;
    fn try_attach(&self, parent: &mut P) -> Result<Self::Child, Self::Error>;
}

trait TryMods<P> {
    type Children;
    type Error;
    fn try_attach(&self, parent: &mut P) -> Result<Self::Children, Self::Error>;
}

impl<P> TryMods<P> for () {
    type Children = ();
    type Error = Never;

    fn try_attach(&self, _parent: &mut P) -> Result<(), Never> {
        Ok(())
    }
}

impl<P, M: TryMod<P>, Earlier: TryMods<P>> TryMods<P> for (M, Earlier) {
    type Children = (M::Child, Earlier::Children);
    type Error = Failed<M::Error, Earlier::Error>;

    fn try_attach(&self, parent: &mut P) -> Result<Self::Children, Self::Error> {
        let earlier = self.1.try_attach(parent).map_err(Failed::Earlier)?;
        // If this mod fails, `?` returns and drops `earlier`, its newest child first.
        let child = self.0.try_attach(parent).map_err(Failed::Last)?;
        Ok((child, earlier))
    }
}

/// An infallible `di::Mod` as a member of a fallible list.
struct Sure<M>(M);

impl<P, M: di::Mod<P, ()>> TryMod<P> for Sure<M> {
    type Child = M::Child;
    type Error = Never;

    fn try_attach(&self, parent: &mut P) -> Result<M::Child, Never> {
        Ok(self.0.attach(parent, &()))
    }
}

struct Form {
    input: &'static str,
}

/// Fallible mod: attaches the parsed input, or fails with the parser's own error type.
struct Parse;

impl TryMod<Form> for Parse {
    type Child = u32;
    type Error = ParseIntError;

    fn try_attach(&self, form: &mut Form) -> Result<u32, ParseIntError> {
        form.input.parse()
    }
}

fn note(log: &Log, label: &'static str) -> Sure<di::ModFn<impl Fn(&mut Form) -> Note>> {
    let log = log.clone();
    Sure(di::mod_fn(move |_: &mut Form| Note(log.clone(), label)))
}

#[test]
fn a_failed_create_rolls_back_and_names_the_mod() {
    let log = Log::default();
    // Registration order: a, b, parse, c.
    let mods = (note(&log, "c"), (Parse, (note(&log, "b"), (note(&log, "a"), ()))));

    let failed = mods.try_attach(&mut Form { input: "forty-two" });
    let Err(Failed::Earlier(Failed::Last(error))) = failed else { panic!("expected the third mod to fail") };
    assert_eq!(error.to_string(), "invalid digit found in string");
    assert_eq!(*log.borrow(), ["drop b", "drop a"]);

    log.borrow_mut().clear();
    let Ok(children) = mods.try_attach(&mut Form { input: "42" }) else { panic!("expected success") };
    assert_eq!(children.1.0, 42);
    drop(children);
    assert_eq!(*log.borrow(), ["drop c", "drop b", "drop a"]);
}

#[test]
fn a_list_that_cannot_fail_pays_nothing_for_the_result() {
    let log = Log::default();
    let mods = (note(&log, "b"), (note(&log, "a"), ()));

    // Irrefutable: the error type `Failed<Never, Failed<Never, Never>>` has no value.
    let Ok(children) = mods.try_attach(&mut Form { input: "" });

    fn result_size<P, L: TryMods<P>>(_: &L) -> (usize, usize) {
        (size_of::<Result<L::Children, L::Error>>(), size_of::<L::Children>())
    }
    let (result, plain) = result_size::<Form, _>(&mods);
    assert_eq!(result, plain);
    assert_eq!(size_of_val(&children), plain);
}

// Async constructors.

trait AsyncMod<P> {
    type Child;
    fn attach(&self, parent: &mut P) -> impl Future<Output = Self::Child>;
}

trait AsyncMods<P> {
    type Children;
    fn attach(&self, parent: &mut P) -> impl Future<Output = Self::Children>;
}

impl<P> AsyncMods<P> for () {
    type Children = ();

    async fn attach(&self, _parent: &mut P) {}
}

impl<P, M: AsyncMod<P>, Earlier: AsyncMods<P>> AsyncMods<P> for (M, Earlier) {
    type Children = (M::Child, Earlier::Children);

    async fn attach(&self, parent: &mut P) -> Self::Children {
        let earlier = self.1.attach(parent).await;
        let child = self.0.attach(parent).await;
        (child, earlier)
    }
}

/// Pending once, then ready.
struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            Poll::Pending
        }
    }
}

/// Async mod of a `Vec` of labels: suspends once, then patches the parent and attaches a note.
struct Slow(Log, &'static str);

impl AsyncMod<Vec<&'static str>> for Slow {
    type Child = Note;

    async fn attach(&self, parent: &mut Vec<&'static str>) -> Note {
        YieldOnce(false).await;
        parent.push(self.1);
        Note(self.0.clone(), self.1)
    }
}

#[test]
fn an_async_list_is_one_unboxed_future() {
    let log = Log::default();
    let mods = (Slow(log.clone(), "b"), (Slow(log.clone(), "a"), ()));
    let mut parent = Vec::new();

    let mut polls = 1;
    let children = {
        // The whole create is one state machine on the stack; nothing is boxed.
        let future = mods.attach(&mut parent);
        assert!(size_of_val(&future) > 0);
        let mut future = pin!(future);
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            match future.as_mut().poll(&mut cx) {
                Poll::Ready(children) => break children,
                Poll::Pending => polls += 1,
            }
        }
    };

    assert_eq!(polls, 3);
    assert_eq!(parent, ["a", "b"]);
    drop(children);
    assert_eq!(*log.borrow(), ["drop b", "drop a"]);
}

#[test]
fn dropping_the_future_midway_drops_the_children_built_so_far() {
    let log = Log::default();
    let mods = (Slow(log.clone(), "b"), (Slow(log.clone(), "a"), ()));
    let mut parent = Vec::new();
    {
        let mut future = pin!(mods.attach(&mut parent));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(future.as_mut().poll(&mut cx).is_pending()); // a is suspended
        assert!(future.as_mut().poll(&mut cx).is_pending()); // a is built, b is suspended
        assert!(log.borrow().is_empty());
    }
    assert_eq!(*log.borrow(), ["drop a"]);
    assert_eq!(parent, ["a"]);
}
