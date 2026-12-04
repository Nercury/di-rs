//! Checks of what is particular to the embedded-slot direction: parents that were not designed
//! for mods, parents with their own `Drop`, what a constructor sees while its parent is being
//! built, lending the whole parent to a mod, and behaviour hooks on a parent without a contract.

use std::any::Any;

use di::{Host, Hosted, Registry, Slot};
use editor_core::probe::{DropNote, Sink};
use editor_core::{Window, open_window};

use crate::support::{Outcome, ensure, lines, panic_message};

/// A value that rides along with a `String`.
struct WordCount {
    words: usize,
    #[allow(dead_code)] // held only to be dropped
    dropped: DropNote,
}

/// `String` has no slot and cannot be given one. `Hosted<String>` is the fallback: a wrapper,
/// which is nothing more than a host around the value. Mods patch the value and ride along, and
/// the value comes back out after they are dropped. Nothing calls into them, though: a type that
/// was not designed for mods has no contract and no hooks.
pub fn x1_foreign_parent() -> Outcome {
    let sink = Sink::default();
    let mut registry = Registry::new();
    registry.patch(|_, text: &mut Hosted<String>| text.push_str(" (patched)"));
    // A constructor that returns `()` is a patch too: nothing is seated for it.
    registry.attach(|_, text: &mut Hosted<String>| text.make_ascii_lowercase());
    let note = sink.clone();
    registry.attach(move |_, text: &mut Hosted<String>| WordCount {
        words: text.split_whitespace().count(),
        dropped: DropNote::new("word count", Some(&note)),
    });

    let mut text = registry.host(String::from("Two Words"));
    ensure!(*text == "two words (patched)", "the hosted string is {:?}", *text);
    ensure!(text.mods().get::<WordCount>().map(|count| count.words) == Some(3), "no WordCount rides along");
    ensure!(text.mods().len() == 1, "{} values ride along, expected the word count alone", text.mods().len());
    text.push('!');
    ensure!(lines(&sink).is_empty(), "something was dropped while the host is alive");
    let text: String = text.into_inner();
    ensure!(text == "two words (patched)!", "the string came back as {text:?}");
    ensure!(lines(&sink) == ["word count dropped"], "taking the string out left {:?}", lines(&sink));
    Ok(())
}

/// A parent with its own `Drop` impl and a slot.
struct Session {
    mods: Slot,
    log: Sink,
    clear_first: bool,
}

impl Host for Session {
    type Mod = dyn Any;

    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.clear_first {
            self.mods.clear();
        }
        self.log.borrow_mut().push("session closing".to_owned());
    }
}

/// Field order puts the mods before the parent's other fields, but not before the parent's own
/// `Drop::drop`, which runs first and sees the mods alive. A parent that needs its mods gone by
/// then clears the slot at the top of `drop`.
pub fn x2_parent_with_drop() -> Outcome {
    let order = |clear_first: bool| {
        let sink = Sink::default();
        let mut registry = Registry::new();
        let note = sink.clone();
        registry.attach(move |_, _: &mut Session| DropNote::new("mod", Some(&note)));
        drop(registry.build(|mods| Session { mods, log: sink.clone(), clear_first }));
        lines(&sink)
    };
    let (plain, cleared) = (order(false), order(true));
    ensure!(plain == ["session closing", "mod dropped"], "without clearing, the order is {plain:?}");
    ensure!(cleared == ["mod dropped", "session closing"], "with clearing, the order is {cleared:?}");
    Ok(())
}

struct First;

struct Second {
    saw_first: bool,
}

/// Between "parent built" and "slot filled" the parent is a complete value that already carries
/// the mods registered earlier and none of the later ones. Only constructors see it like that.
pub fn x3_during_build() -> Outcome {
    let mut registry = Registry::new();
    registry.attach(|_, seen: &mut Hosted<Vec<usize>>| {
        let before = seen.mods().len();
        seen.push(before);
        First
    });
    registry.attach(|_, seen: &mut Hosted<Vec<usize>>| {
        let before = seen.mods().len();
        seen.push(before);
        Second { saw_first: seen.mods().get::<First>().is_some() }
    });
    let seen = registry.host(Vec::<usize>::new());
    ensure!(*seen == [0, 1], "the constructors saw {:?} mods before them", *seen);
    ensure!(
        seen.mods().get::<Second>().is_some_and(|second| second.saw_first),
        "the second mod did not find the first"
    );

    // The parent's behaviour works during the build, with the mods seated so far: a resize from a
    // constructor is counted by a logger registered before it and not by one registered after it.
    let resizes_seen = |logger_first: bool| {
        let mut registry = Registry::new();
        if logger_first {
            mod_logger::register(&mut registry, None);
        }
        registry.patch(|_, window: &mut Window| window.resize(1, 1));
        if !logger_first {
            mod_logger::register(&mut registry, None);
        }
        open_window(&registry, "w").render()
    };
    let (before, after) = (resizes_seen(true), resizes_seen(false));
    ensure!(before == "[w] 1x1 light resizes=1" && after == "[w] 1x1 light resizes=0", "{before:?} and {after:?}");
    Ok(())
}

/// A contract whose method takes the whole parent.
trait CounterMod: Any {
    fn on_bump(&mut self, counter: &mut Counter);
}

di::contract!(CounterMod);

struct Counter {
    mods: Slot<dyn CounterMod>,
    value: u32,
}

impl Host for Counter {
    type Mod = dyn CounterMod;

    fn slot(&mut self) -> &mut Slot<dyn CounterMod> {
        &mut self.mods
    }
}

impl Counter {
    fn bump(&mut self) {
        self.value += 1;
        Slot::lend(self, |m, counter| m.on_bump(counter));
    }
}

/// Doubles the counter, and bumps it again from inside its own hook while the value is small.
struct Doubler {
    calls: u32,
}

impl CounterMod for Doubler {
    fn on_bump(&mut self, counter: &mut Counter) {
        self.calls += 1;
        counter.value *= 2;
        if counter.value < 4 {
            counter.bump();
        }
    }
}

/// Panics in its hook once the counter is large.
struct Fuse;

impl CounterMod for Fuse {
    fn on_bump(&mut self, counter: &mut Counter) {
        if counter.value > 100 {
            panic!("the fuse blew");
        }
    }
}

/// `Slot::lend` hands a mod the whole parent instead of the fields beside the slot. The slot is
/// empty meanwhile, so a mod that calls back into the parent reaches no mods, and the mods are
/// back in place afterwards, also after a panic.
pub fn x4_lend() -> Outcome {
    let mut registry = Registry::new();
    registry.attach(|_, _: &mut Counter| Doubler { calls: 0 });
    registry.attach(|_, _: &mut Counter| Fuse);
    let mut counter = registry.build(|mods| Counter { mods, value: 0 });

    // 0 + 1, doubled to 2, then the nested bump adds 1 and reaches no mod.
    counter.bump();
    let calls = counter.mods.get::<Doubler>().map(|doubler| doubler.calls);
    ensure!(
        counter.value == 3 && calls == Some(1),
        "after one bump the value is {} and the calls {calls:?}",
        counter.value
    );
    ensure!(counter.mods.len() == 2, "{} mods are back in the slot", counter.mods.len());

    counter.value = 200;
    let message = panic_message(|| counter.bump());
    ensure!(message.as_deref() == Some("the fuse blew"), "the bump ended with {message:?}");
    let calls = counter.mods.get::<Doubler>().map(|doubler| doubler.calls);
    ensure!(counter.mods.len() == 2 && calls == Some(2), "after the panic {} mods are in the slot", counter.mods.len());
    Ok(())
}

/// A parent that declares no contract but has a hook list. A hook gets the slot and the other
/// fields, and finds its mod's state in the slot by type.
struct Canvas {
    mods: Slot,
    on_key: Vec<fn(&mut Slot, &mut String, char)>,
    text: String,
}

impl Host for Canvas {
    type Mod = dyn Any;

    fn slot(&mut self) -> &mut Slot {
        &mut self.mods
    }
}

impl Canvas {
    fn press(&mut self, key: char) {
        self.text.push(key);
        let Canvas { mods, on_key, text } = self;
        for hook in on_key.iter() {
            hook(mods, text, key);
        }
    }
}

/// Counts key presses and upper-cases every third character.
struct Recorder {
    keys: Vec<char>,
}

/// Without a contract trait a stateful mod still needs no `Rc`: its state rides in the erased
/// slot and its hook, a plain function the constructor pushed into the parent, looks the state
/// up by type on each call.
pub fn x5_hooks_without_contract() -> Outcome {
    let mut registry = Registry::new();
    registry.attach(|_, canvas: &mut Canvas| {
        canvas.on_key.push(|mods, text, key| {
            let Some(recorder) = mods.get_mut::<Recorder>() else { return };
            recorder.keys.push(key);
            if recorder.keys.len() % 3 == 0 {
                let last = text.pop().map(|last| last.to_ascii_uppercase());
                text.extend(last);
            }
        });
        Recorder { keys: Vec::new() }
    });
    let mut canvas = registry.build(|mods| Canvas { mods, on_key: Vec::new(), text: String::new() });
    for key in "abcdef".chars() {
        canvas.press(key);
    }
    let recorded = canvas.mods.get::<Recorder>().map(|recorder| recorder.keys.len());
    ensure!(
        canvas.text == "abCdeF" && recorded == Some(6),
        "the canvas holds {:?}, recorded {recorded:?}",
        canvas.text
    );
    Ok(())
}
