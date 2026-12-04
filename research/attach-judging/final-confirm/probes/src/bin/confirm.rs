//! Attacks on the registration checks that the fixes added to or changed in research/attach/di:
//! a depth limit of zero, the two forms of the duplicate message, the rejection of a mod of a
//! scope. One `PROBE confirm <id> <verdict>: <detail>` line each.
//!
//! Verdicts: FIXED (the defect that was reported is gone), OK (a property that had to survive
//! the fix), TRAP (compiles, runs and misleads), NOTE (by design or inherent), DEFECT (a check
//! of this file failed).
//!
//! `cargo +stable run -p confirm-probes --bin confirm`

use std::any::type_name;
use std::fmt::Display;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Mutex;

use di::{Builder, Scope};
use editor_core::{Render, Window, WindowOps, open_window};

/// Where the panic that is being caught was raised.
static RAISED_AT: Mutex<String> = Mutex::new(String::new());

struct Caught {
    message: String,
    /// `file:line:column`.
    at: String,
}

/// Runs `f` with the panic output silenced; returns the message and the place of its panic.
fn caught<R>(f: impl FnOnce() -> R) -> Result<R, Caught> {
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|info| {
        let at = info.location().map(|location| location.to_string()).unwrap_or_default();
        *RAISED_AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = at;
    }));
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    panic::set_hook(hook);
    result.map_err(|payload| {
        let message = match payload.downcast::<String>() {
            Ok(message) => *message,
            Err(payload) => payload.downcast::<&str>().map(|message| message.to_string()).unwrap_or_default(),
        };
        let at = RAISED_AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        Caught { message, at }
    })
}

/// `text` with every source path cut down to its file name, so that the lines read the same on
/// every machine.
fn short(text: &str) -> String {
    let cut = |word: &str| match word.find(".rs:") {
        Some(_) => word.rsplit(['\\', '/']).next().unwrap_or(word).to_string(),
        None => word.to_string(),
    };
    text.split(' ').map(cut).collect::<Vec<_>>().join(" ")
}

/// The lines of this file that `text` names, in order.
fn lines_here(text: &str) -> Vec<u32> {
    let line = |rest: &str| rest.strip_prefix(':')?.split(':').next()?.parse().ok();
    text.split(file!()).skip(1).filter_map(line).collect()
}

fn report(id: &str, verdict: &str, detail: impl Display) {
    println!("PROBE confirm {id} {verdict}: {detail}");
}

fn verdict(holds: bool, good: &'static str) -> &'static str {
    if holds { good } else { "DEFECT" }
}

// ------------------------------------------------------------------ a depth limit of zero
struct Countdown(u32);

/// A registration function as the crate docs recommend it.
#[track_caller]
fn configure(builder: &mut Builder, levels: u32) {
    builder.max_depth(levels);
}

fn k1_depth_limit() {
    // a. refused where it is set, with its own message
    let line = line!() + 1;
    let zero = caught(|| Builder::new().max_depth(0));
    let (message, at) = zero.map(|()| (String::new(), String::new())).unwrap_or_else(|c| (c.message, c.at));
    let holds = message.starts_with("di: Builder::max_depth(0) would make every create")
        && message.contains("1 allows them")
        && message.contains("u32::MAX sets no limit")
        && lines_here(&at) == [line];
    report("k1a max_depth(0)", verdict(holds, "FIXED"), format!("panics at {}: `{message}`", short(&at)));

    // b. through a registration function that is `track_caller`: the caller of that function
    let line = line!() + 1;
    let tracked = caught(|| configure(&mut Builder::new(), 0));
    let at = tracked.err().map(|c| c.at).unwrap_or_default();
    report(
        "k1b max_depth(0)-through-a-tracked-function",
        verdict(lines_here(&at) == [line], "OK"),
        format!("reported at {}, the call of the function (line {line})", short(&at)),
    );

    // c. the builder keeps the limit it had, and stays usable
    let mut builder = Builder::new();
    builder.max_depth(3);
    let refused = caught(|| builder.max_depth(0)).is_err();
    builder.attach(|cx, countdown: &mut Countdown| (countdown.0 > 0).then(|| cx.create(Countdown(countdown.0 - 1))));
    let registry = builder.build();
    let three = caught(|| registry.cx().create(Countdown(2)).child_count()).ok();
    let four = caught(|| registry.cx().create(Countdown(3)).child_count()).err().map(|c| c.message).unwrap_or_default();
    let holds =
        refused && three == Some(1) && four.starts_with("di: creating `confirm::Countdown` inside 3 nested creates");
    report(
        "k1c the-limit-set-before-survives-a-refused-zero",
        verdict(holds, "OK"),
        format!(
            "after max_depth(3) and a refused max_depth(0): 3 nested creates {three:?}, the 4th: `{}`",
            cut(&four, 70)
        ),
    );

    // d. one level: what the smallest limit forbids. The editor scenario itself nests a create
    // (mod-statusbar creates a status bar inside the create of a window, and mod-clock is a mod of it).
    let mut builder = Builder::new();
    builder.max_depth(1);
    mod_logger::register(&mut builder, None);
    let flat = builder.build();
    let mut window = open_window(flat.cx(), "w");
    window.resize(flat.cx(), 1, 1);
    let flat_render = window.render(flat.cx());
    let mut builder = Builder::new();
    builder.max_depth(1);
    mod_statusbar::register(&mut builder, None);
    mod_clock::register(&mut builder, None);
    let nested = builder.build();
    let scenario = caught(|| open_window(nested.cx(), "w").child_count()).err().map(|c| c.message).unwrap_or_default();
    let holds = flat_render == "w 1x1 light resizes=1"
        && scenario.starts_with("di: creating `mod_statusbar::StatusBar` inside 1 nested creates and emits");
    report(
        "k1d max_depth(1)",
        verdict(holds, "NOTE"),
        format!(
            "a window with the logger alone is created, resized and rendered (`{flat_render}`); the scenario's status bar \
             with its clock is a create inside a create and panics: `{}`",
            cut(&scenario, 78)
        ),
    );
}

fn cut(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

// ------------------------------------------------------------------ the same child twice
struct Tag(#[allow(dead_code)] u32);
struct Other;

/// Two mod crates that both attach a common type to windows.
mod crate_a {
    use di::Builder;
    use editor_core::Window;

    #[track_caller]
    pub fn register(builder: &mut Builder) {
        builder.attach(|_, _: &mut Window| String::from("a"));
    }
}

mod crate_b {
    use di::Builder;
    use editor_core::Window;

    #[track_caller]
    pub fn register(builder: &mut Builder) {
        builder.attach(|_, window: &mut Window| window.title.clone());
    }
}

/// One registration function, `track_caller` as recommended, that attaches the same child type
/// to the same parent type in two places: a slip inside the mod crate, not in the main crate.
#[track_caller]
fn register_with_a_slip(builder: &mut Builder) {
    builder.attach(|_, _: &mut Window| Tag(1));
    builder.attach(|_, _: &mut Window| Tag(2));
}

/// The same slip in a function that is not `track_caller`.
fn register_with_a_slip_untracked(builder: &mut Builder) {
    builder.attach(|_, _: &mut Window| Tag(1));
    builder.attach(|_, _: &mut Window| Tag(2));
}

fn k2_duplicates() {
    // a. two crates attach `String`: the main crate's two calls are named, and what to do
    let mut builder = Builder::new();
    let first = line!() + 1;
    crate_a::register(&mut builder);
    let two = caught(|| crate_b::register(&mut builder)); // first + 1
    let two = two.err().map(|c| (c.message, c.at)).unwrap_or_default();
    let holds =
        two.0.starts_with("di: `alloc::string::String` is already attached to `editor_core::Window`: first at ")
            && lines_here(&two.0) == [first, first + 1]
            && lines_here(&two.1) == [first + 1]
            && two.0.ends_with("so every mod attaches a type of its own");
    report(
        "k2a two-crates-same-common-type",
        verdict(holds, "FIXED"),
        format!("lines {first} and {} are the main crate's two calls: `{}`", first + 1, short(&two.0)),
    );

    // b. one registration function run twice from one line (a loop in the main crate)
    let mut builder = Builder::new();
    let looped = caught(|| {
        for _ in 0..2 {
            crate_a::register(&mut builder);
        }
    });
    let looped = looped.err().map(|c| c.message).unwrap_or_default();
    let holds =
        looped.contains("by this same call, at ") && looped.contains("in a loop") && lines_here(&looped).len() == 1;
    report("k2b tracked-registration-in-a-loop", verdict(holds, "FIXED"), format!("`{}`", short(&looped)));

    // c. two different `attach` calls inside one `track_caller` registration function: both
    // have the caller's place, so the message says that one call ran twice
    let mut builder = Builder::new();
    let line = line!() + 1;
    let slip = caught(|| register_with_a_slip(&mut builder));
    let slip = slip.err().map(|c| c.message).unwrap_or_default();
    let misleads = slip.contains("by this same call, at ") && lines_here(&slip) == [line];
    report(
        "k2c two-attach-calls-in-one-tracked-function",
        if misleads { "TRAP" } else { "OK" },
        format!(
            "the function attaches `Tag` in two places and was called once (line {line}); the message says that one \
             call ran twice and advises `#[track_caller]`, which the function has: `{}`",
            short(&slip)
        ),
    );
    let mut builder = Builder::new();
    let untracked =
        caught(|| register_with_a_slip_untracked(&mut builder)).err().map(|c| c.message).unwrap_or_default();
    let places = lines_here(&untracked);
    report(
        "k2d the-same-slip-in-an-untracked-function",
        verdict(places.len() == 2 && places[0] + 1 == places[1], "OK"),
        format!("names the two `attach` lines: `{}`", short(&untracked)),
    );

    // e. registration functions kept as function pointers, a table in the main crate: the
    // place a `track_caller` function reports is then its own definition
    let table: [fn(&mut Builder); 2] = [crate_a::register, crate_b::register];
    let mut builder = Builder::new();
    let through_table = caught(|| {
        for register in table {
            register(&mut builder);
        }
    });
    let through_table = through_table.err().map(|c| c.message).unwrap_or_default();
    let twice: [fn(&mut Builder); 2] = [crate_a::register, crate_a::register];
    let mut builder = Builder::new();
    let same_twice = caught(|| {
        for register in twice {
            register(&mut builder);
        }
    });
    let same_twice = same_twice.err().map(|c| c.message).unwrap_or_default();
    report(
        "k2e tracked-registrations-in-a-table-of-fn-pointers",
        "NOTE",
        format!(
            "two crates: `{}`; one crate listed twice: `{}`",
            short(&cut(&through_table, 150)),
            short(&cut(&same_twice, 150))
        ),
    );

    // f. after a rejected registration the builder is consistent: the rejected mod and its hook
    // are not registered, the first stays, later mods get the right child
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| Tag(1)).on::<Render>(|_, _, tag, render| {
        render.out.push_str(&format!(" tag{}", tag.0));
    });
    let rejected = caught(|| {
        builder.attach(|_, _: &mut Window| Tag(2)).on::<Render>(|_, _, tag, render| {
            render.out.push_str(&format!(" second-tag{}", tag.0));
        });
    })
    .is_err();
    builder.attach(|_, _: &mut Window| Other).on::<Render>(|_, _, _: &Other, render| render.out.push_str(" other"));
    let registry = builder.build();
    let cx = registry.cx();
    let window = open_window(cx, "w");
    let render = window.render(cx);
    let holds = rejected
        && render == "w 800x600 light tag1 other"
        && window.child_count() == 2
        && window.child::<Tag>().map(|tag| tag.0) == Some(1)
        && window.child::<Other>().is_some();
    report(
        "k2f builder-after-a-rejected-duplicate",
        verdict(holds, "OK"),
        format!("`{render}`, {} children, the first Tag stays", window.child_count()),
    );
}

// ------------------------------------------------------------------ a mod of a scope
struct Mid(u32);
/// A scope kept in a type of its own.
struct Layer(Scope<Mid>);
type Alias = Scope<Mid>;

#[track_caller]
fn register_for_the_scope(builder: &mut Builder) {
    builder.attach(|_, mid: &mut Scope<Mid>| mid.0 + 1);
}

/// A registration that is generic over the parent type.
fn tag_every<P: 'static>(builder: &mut Builder) {
    builder.attach(|_, _: &mut P| Tag(0));
}

fn k3_mod_of_a_scope() {
    let expected = "di: a mod of `di::Scope<confirm::Mid>` would never run";
    // a. written directly
    let line = line!() + 2;
    let direct = caught(|| {
        Builder::new().attach(|_, mid: &mut Scope<Mid>| mid.0 + 1);
    });
    let direct = direct.err().map(|c| (c.message, c.at)).unwrap_or_default();
    let holds = direct.0.starts_with(expected) && lines_here(&direct.1) == [line];
    report("k3a mod-of-Scope<X>", verdict(holds, "FIXED"), format!("panics at {}: `{}`", short(&direct.1), direct.0));

    // b. through a tracked registration function, a type alias, and a generic registration
    let line = line!() + 1;
    let tracked = caught(|| register_for_the_scope(&mut Builder::new())).err().map(|c| c.at).unwrap_or_default();
    let alias = caught(|| {
        Builder::new().attach(|_, mid: &mut Alias| mid.0 + 1);
    })
    .err()
    .map(|c| c.message)
    .unwrap_or_default();
    let generic = caught(|| tag_every::<Scope<Mid>>(&mut Builder::new())).err().map(|c| c.message).unwrap_or_default();
    let holds = lines_here(&tracked) == [line] && alias.starts_with(expected) && generic.starts_with(expected);
    report(
        "k3b tracked-alias-generic",
        verdict(holds, "OK"),
        format!(
            "a tracked registration reports the main crate's call ({}); an alias of the scope and a registration \
             generic over the parent are caught too",
            short(&tracked)
        ),
    );

    // c. what stays legal: a scope inside a type of one's own, an Option, a Box
    let mut builder = Builder::new();
    builder.attach(|_, mid: &mut Mid| mid.0 * 2);
    builder.attach(|_, layer: &mut Layer| layer.0.child_count() as u64);
    builder.attach(|_, maybe: &mut Option<Scope<Mid>>| maybe.is_some());
    builder.attach(|_, boxed: &mut Box<Scope<Mid>>| boxed.child_count() as u8);
    let registry = builder.build();
    let cx = registry.cx();
    let layer = cx.create(Layer(cx.create(Mid(21))));
    let holds = layer.child::<u64>() == Some(&1)
        && layer.0.child::<u32>() == Some(&42)
        && cx.create(Some(cx.create(Mid(1)))).child::<bool>() == Some(&true)
        && cx.create(Box::new(cx.create(Mid(1)))).child::<u8>() == Some(&1)
        && cx.create(cx.create(Mid(1))).child_count() == 0;
    report(
        "k3c wrappers-stay-legal",
        verdict(holds, "OK"),
        "mods of a newtype around a scope, of Option<Scope<X>> and of Box<Scope<X>> are accepted and run; a scope of a \
         scope can be created and has no mods",
    );

    // d. the check reads the type name, and a second crate named `di` has a `Scope` too: the
    // candidate next door here, an older or newer version of di in a real dependency graph
    let ours = type_name::<Scope<u8>>();
    let theirs = type_name::<components_di::Scope<u8>>();
    let foreign = caught(|| {
        Builder::new().attach(|_, scope: &mut components_di::Scope<u8>| u32::from(**scope));
    });
    let foreign = foreign.err().map(|c| c.message).unwrap_or_default();
    // It is an ordinary `'static` value for this di: it can be created, and a mod of it would run.
    let registry = Builder::new().build();
    let created = registry.cx().create(components_di::Registry::new().create(7u8));
    let rejected = foreign.starts_with("di: a mod of `di::Scope<u8>` would never run");
    report(
        "k3d a-Scope-of-another-crate-named-di",
        if rejected { "NOTE" } else { "OK" },
        format!(
            "type names `{ours}` (this di) and `{theirs}` (the other crate): a mod of the other crate's scope is \
             refused with `{}`, although `cx.create` takes that value ({} as its parent) and would run the mod",
            cut(&foreign, 48),
            **created
        ),
    );
}

/// A type that the app only ever builds by hand.
struct Document {
    title: String,
}

/// The second half of the author's probe `mod_of_nothing` (../final-author/misuse), whose first
/// half now ends the program at registration: a mod of a type that nothing creates through the
/// registry.
fn k3e_mod_of_a_type_built_by_hand() {
    let mut builder = Builder::new();
    builder.attach(|_, document: &mut Document| document.title.push('*'));
    let _registry = builder.build();
    let document = Document { title: "notes".to_string() };
    report(
        "k3e mod-of-a-type-built-by-hand",
        "NOTE",
        format!(
            "accepted and never runs: the title of a document built by hand stays `{}` (wanted `notes*`)",
            document.title
        ),
    );
}

fn main() {
    k1_depth_limit();
    k2_duplicates();
    k3_mod_of_a_scope();
    k3e_mod_of_a_type_built_by_hand();
}
