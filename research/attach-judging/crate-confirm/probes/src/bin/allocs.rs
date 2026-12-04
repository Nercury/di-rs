//! The allocations of the scenario rows, counted again after the fix round.
//!
//! Three groups, each row with the number it is compared with:
//!
//! - the editor scenario of the earlier audits (the crates of ../../crate-audit/scenario), rows
//!   m0 to m4, the same written by hand, and the registration: the numbers of the audit's table;
//! - `examples/editor.rs` of the crate, compiled into this probe as a module: the numbers the
//!   crate docs state under "Costs";
//! - the other sentences of "Costs" that are counts: what a child allocates, what an emit and a
//!   lookup allocate, what a scope weighs.
//!
//! Counts are exact, so every row prints `SAME` or `DIFFERS`, and the process exits with 1 if a
//! row differs. The title of a window is allocated before the count starts, as the audits and
//! the docs count it; the drop frees it, so a create plus its drop frees one block more than it
//! allocated.

// The example's `main` and what only it uses are not called from here. `rustfmt::skip`: the
// file belongs to the crate under test and must not be rewritten in the style of this workspace.
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../../../../../examples/editor.rs"]
mod editor;

use std::fmt::Write as _;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use confirm_probes::{Counting, Counts, counted};
use di::{Builder, Cx, Event, EventMut, Registry, Scope};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

static DIFFERING: AtomicU32 = AtomicU32::new(0);

fn row(name: &str, same: bool, detail: std::fmt::Arguments<'_>) {
    if !same {
        DIFFERING.fetch_add(1, Relaxed);
    }
    println!("ROW {name} {}: {detail}", if same { "SAME" } else { "DIFFERS" });
}

/// One create and one drop of `open(title)`, the title built before.
fn create_and_drop<S>(open: impl FnOnce(String) -> S) -> (Counts, Counts) {
    let title = String::from("main");
    let (scope, created) = counted(|| open(title));
    let ((), dropped) = counted(|| drop(scope));
    (created, dropped)
}

/// Compares one create+drop with the stated allocations and bytes.
fn create_row<S>(name: &str, allocations: usize, bytes: usize, open: impl FnOnce(String) -> S) {
    let (created, dropped) = create_and_drop(open);
    let events = created.events() + dropped.events();
    let asked = created.bytes + dropped.bytes;
    let frees = created.frees + dropped.frees;
    // Everything the create allocated is freed by the drop, and the title with it.
    let balanced = frees == events + 1 && dropped.events() == 0 && created.reallocs == 0;
    row(
        name,
        (events, asked) == (allocations, bytes) && balanced,
        format_args!(
            "stated {allocations} allocations and {bytes} B; counted {events} allocations of {:?} = {asked} B, \
             {frees} frees (one is the title), {} reallocs",
            created.sizes, created.reallocs
        ),
    );
}

mod audit_scenario {
    //! The scenario of the audit's rows: its crates, and the same by hand as its harness has it.

    use super::*;
    use editor_core::{Theme, Window};
    use mod_clock::Clock;
    use mod_logger::Logger;
    use mod_statusbar::StatusBar;

    fn registry(theme: bool, logger: bool, statusbar: bool, clock: bool) -> Registry {
        let mut builder = Builder::new();
        if theme {
            mod_theme::register(&mut builder);
        }
        if logger {
            mod_logger::register(&mut builder, None);
        }
        if statusbar {
            mod_statusbar::register(&mut builder, None);
        }
        if clock {
            mod_clock::register(&mut builder, None);
        }
        builder.build()
    }

    /// The scenario without `di`: `Plain` of the audit's harness.
    #[allow(dead_code)]
    struct Plain {
        clock: Clock,
        bar: StatusBar,
        logger: Logger,
        window: Window,
    }

    impl Plain {
        fn new(mut window: Window) -> Plain {
            window.theme = Theme::Dark;
            let logger = Logger::new(None);
            let mut bar = StatusBar::new(None);
            bar.segments.push("clock".to_string());
            Plain { clock: Clock::new(None), bar, logger, window }
        }
    }

    pub fn rows() {
        println!("== the scenario of the audit's table (../crate-audit/scenario)");
        let m0 = registry(false, false, false, true);
        let m1 = registry(true, false, false, false);
        let m2 = registry(false, true, false, false);
        let m3 = registry(false, false, true, true);
        let (m4, registering) = counted(|| registry(true, true, true, true));
        fn open(cx: Cx<'_>) -> impl FnOnce(String) -> Scope<Window> {
            move |title| cx.create(Window::new(title))
        }

        create_row("m0 no mod of a window", 0, 0, open(m0.cx()));
        create_row("m1 patch", 0, 0, open(m1.cx()));
        create_row("m2 logger", 1, 32, open(m2.cx()));
        create_row("m3 status bar + clock", 4, 197, open(m3.cx()));
        create_row("m4 all four mods", 5, 229, open(m4.cx()));
        create_row("by hand", 2, 101, |title| Plain::new(Window::new(title)));
        row(
            "registering the four mods",
            (registering.events(), registering.bytes) == (14, 1128),
            format_args!(
                "stated 14 allocations and 1128 B; counted {} ({} alloc, {} realloc), {} B, {} frees",
                registering.events(),
                registering.allocs,
                registering.reallocs,
                registering.bytes,
                registering.frees
            ),
        );
        let sizes = (size_of::<Scope<Window>>(), size_of::<Registry>(), size_of::<Cx<'_>>());
        row(
            "Scope<Window> / Registry / Cx bytes",
            sizes == (64, 40, 16),
            format_args!("stated 64 / 40 / 16; measured {} / {} / {}", sizes.0, sizes.1, sizes.2),
        );

        // What the mods built is in the scopes that were counted.
        let window = m4.cx().create(Window::new("main"));
        let children = Scope::child_count(&window);
        let bar = mod_statusbar::of(&window).map(Scope::child_count);
        row(
            "m4 holds what was counted",
            (children, bar) == (2, Some(1)),
            format_args!("a window of m4 has {children} children, its status bar {bar:?}"),
        );
    }
}

mod example {
    //! `examples/editor.rs` itself.

    use super::editor::editor_core::{Window, WindowOps};
    use super::editor::{mod_clock, mod_logger, mod_statusbar, mod_theme};
    use super::*;

    pub fn rows() {
        println!("== examples/editor.rs of the crate, its log switched off (crate docs, Costs)");
        let (registry, registering) = counted(|| {
            let mut builder = Builder::new();
            mod_theme::register(&mut builder);
            mod_logger::register(&mut builder, None);
            mod_statusbar::register(&mut builder, None);
            mod_clock::register(&mut builder, None);
            builder.build()
        });
        row(
            "example: registering and locking",
            (registering.events(), registering.bytes) == (14, 1128),
            format_args!(
                "the docs state 14 allocations and 1128 B; counted {} ({} alloc, {} realloc), {} B",
                registering.events(),
                registering.allocs,
                registering.reallocs,
                registering.bytes
            ),
        );
        let cx = registry.cx();
        create_row("example: create and drop", 5, 221, |title| cx.create(Window::new(title)));
        // "of which 2 and 101 are what the mods would allocate without `di`". Written the way
        // the two mods do it: an empty list, then the clock's segment.
        #[allow(clippy::vec_init_then_push)]
        let (segments, by_hand) = counted(|| {
            let mut segments: Vec<String> = Vec::new();
            segments.push("clock".to_string());
            segments
        });
        drop(segments);
        row(
            "example: the mods' own allocations",
            (by_hand.events(), by_hand.bytes) == (2, 101),
            format_args!(
                "the docs state 2 allocations and 101 B; counted {} of {:?} = {} B",
                by_hand.events(),
                by_hand.sizes,
                by_hand.bytes
            ),
        );
        // Using the window allocates only the rendering.
        let mut window = cx.create(Window::new("main"));
        let ((), resizing) = counted(|| window.resize(cx, 640, 480));
        row(
            "example: a resize",
            resizing.events() == 0,
            format_args!("an emit allocates nothing; counted {} allocations", resizing.events()),
        );
        let (rendered, _) = counted(|| window.render(cx));
        row(
            "example: what it renders",
            rendered == "main 640x480 dark resizes=1 status[clock]",
            format_args!("`{rendered}`"),
        );
    }
}

mod sentences {
    //! The counts of "Costs" that are not about the example.

    use super::*;

    struct Parent(#[allow(dead_code)] u64);
    struct Sixteen(#[allow(dead_code)] [u64; 2]);
    struct Nothing;
    struct Tick;
    impl Event for Tick {
        type Parent = Parent;
        type Args<'a> = u64;
    }
    struct Tock;
    impl EventMut for Tock {
        type Parent = Parent;
        type Args<'a> = u64;
    }

    fn one<C: 'static>(make: fn() -> C) -> Counts {
        let mut builder = Builder::new();
        builder.attach(move |_, _: &mut Parent| make());
        let registry = builder.build();
        let (scope, created) = counted(|| registry.cx().create(Parent(1)));
        let ((), dropped) = counted(|| drop(scope));
        assert_eq!(dropped.frees, created.events(), "what a create allocates, the drop frees");
        created
    }

    pub fn rows() {
        println!("== the other counts of the crate docs (Costs)");
        let sixteen = one(|| Sixteen([1, 2]));
        row(
            "a child of 16 bytes",
            (sixteen.events(), sixteen.bytes) == (1, 32),
            format_args!("one allocation of the child plus 16; counted {:?}", sixteen.sizes),
        );
        let zero = one(|| Nothing);
        row(
            "a zero-sized child",
            (zero.events(), zero.bytes) == (1, 16),
            format_args!("takes that allocation too; counted {:?}", zero.sizes),
        );
        let none = one(|| None::<u64>);
        row(
            "a child that is None",
            (none.events(), none.bytes) == (1, size_of::<Option<u64>>() + 16),
            format_args!("takes that allocation too; counted {:?}", none.sizes),
        );
        let unit = one(|| ());
        row("a patch", unit.events() == 0, format_args!("allocates nothing; counted {:?}", unit.sizes));

        let mut builder = Builder::new();
        builder
            .attach(|_, _: &mut Parent| Sixteen([1, 2]))
            .on::<Tick>(|_, _, _, sum| *sum += 1)
            .on_mut::<Tock>(|_, _, _, sum| *sum += 1);
        builder.attach(|_, _: &mut Parent| Nothing).on::<Tick>(|_, _, _, sum| *sum += 1);
        let registry = builder.build();
        let cx = registry.cx();
        let mut scope = cx.create(Parent(1));
        let mut sum = 0;
        let ((), used) = counted(|| {
            cx.emit::<Tick>(&scope, &mut sum);
            cx.emit_mut::<Tock>(&mut scope, &mut sum);
            assert!(Scope::child::<Nothing>(&scope).is_some());
            assert!(Scope::child_mut::<Sixteen>(&mut scope).is_some());
            assert_eq!(Scope::child_count(&scope), 2);
            let (_, children) = Scope::parts(&mut scope);
            assert_eq!(children.len(), 2);
        });
        row(
            "emits and lookups",
            used.events() == 0 && sum == 3,
            format_args!("allocate nothing; counted {} allocations, {sum} hooks ran", used.events()),
        );
        let (_parent, taken) = counted(|| Scope::into_parent(scope));
        row(
            "into_parent",
            (taken.events(), taken.frees) == (0, 2),
            format_args!("frees the children and allocates nothing; counted {} frees", taken.frees),
        );

        // "A scope is the parent plus 16 bytes, the link to its first child, rounded up to the
        // alignment of the two, which is 8 bytes unless the parent asks for more: a scope of a
        // `u8` takes 24 bytes."
        #[repr(align(32))]
        struct Wide(#[allow(dead_code)] u8);
        #[repr(align(16))]
        struct Sixteenth(#[allow(dead_code)] [u8; 17]);
        let mut sizes = String::new();
        let mut as_stated = true;
        let mut check = |name: &str, parent: usize, align: usize, scope: usize| {
            let stated = (parent + 16).next_multiple_of(align.max(8));
            as_stated &= scope == stated;
            let _ = write!(sizes, " {name} {parent}->{scope}");
        };
        check("()", size_of::<()>(), align_of::<()>(), size_of::<Scope<()>>());
        check("u8", size_of::<u8>(), align_of::<u8>(), size_of::<Scope<u8>>());
        check("u32", size_of::<u32>(), align_of::<u32>(), size_of::<Scope<u32>>());
        check("u64", size_of::<u64>(), align_of::<u64>(), size_of::<Scope<u64>>());
        check("u128", size_of::<u128>(), align_of::<u128>(), size_of::<Scope<u128>>());
        check("[u8;9]", size_of::<[u8; 9]>(), align_of::<[u8; 9]>(), size_of::<Scope<[u8; 9]>>());
        check("[u8;48]", size_of::<[u8; 48]>(), align_of::<[u8; 48]>(), size_of::<Scope<[u8; 48]>>());
        check("align16", size_of::<Sixteenth>(), align_of::<Sixteenth>(), size_of::<Scope<Sixteenth>>());
        check("align32", size_of::<Wide>(), align_of::<Wide>(), size_of::<Scope<Wide>>());
        check("Scope<u8>", size_of::<Scope<u8>>(), align_of::<Scope<u8>>(), size_of::<Scope<Scope<u8>>>());
        row(
            "a scope is the parent plus 16 bytes, rounded up",
            as_stated && size_of::<Scope<u8>>() == 24,
            format_args!("parent bytes -> scope bytes:{sizes}"),
        );
    }
}

fn main() -> ExitCode {
    audit_scenario::rows();
    example::rows();
    sentences::rows();
    let differing = DIFFERING.load(Relaxed);
    println!("== {differing} rows differ from what is stated");
    if differing == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
