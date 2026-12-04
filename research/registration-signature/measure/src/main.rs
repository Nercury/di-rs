//! Sizes, allocations and timings of creates in A (the crate as it is) and H1 (fallible and async
//! constructors as additive methods, one erased error type).

use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt;
use std::future::Future;
use std::hint::black_box;
use std::mem::size_of;
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::Instant;

struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards every call to the system allocator unchanged and only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        // SAFETY: the caller's contract is passed on.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract is passed on.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(new_size, Ordering::Relaxed);
        // SAFETY: the caller's contract is passed on.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Allocations and bytes that `f` takes.
fn count(f: impl FnOnce()) -> (usize, usize) {
    let (a, b) = (ALLOCATIONS.load(Ordering::Relaxed), BYTES.load(Ordering::Relaxed));
    f();
    (ALLOCATIONS.load(Ordering::Relaxed) - a, BYTES.load(Ordering::Relaxed) - b)
}

/// The fastest of 7 runs of a million iterations, in ns per iteration.
fn time(mut f: impl FnMut()) -> f64 {
    const N: u32 = 1_000_000;
    let mut best = f64::MAX;
    for _ in 0..7 {
        let start = Instant::now();
        for _ in 0..N {
            f();
        }
        best = best.min(start.elapsed().as_nanos() as f64 / f64::from(N));
    }
    best
}

/// Polls a future that is ready at once.
fn ready<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("the measured futures never suspend"),
    }
}

/// The editor's window: 48 bytes.
pub struct Window {
    title: String,
    size: (u32, u32),
    dark: bool,
    sink: Option<Arc<Mutex<Vec<String>>>>,
}

fn window() -> Window {
    Window {
        title: String::new(),
        size: (800, 600),
        dark: false,
        sink: None,
    }
}

pub struct Logger {
    resizes: u32,
}

pub struct StatusBar {
    segments: Vec<&'static str>,
}

pub struct Clock;

pub struct Conn(u32);

#[derive(Debug)]
pub struct Offline;

impl fmt::Display for Offline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("offline")
    }
}

impl std::error::Error for Offline {}

/// The editor's four mods: a patch, a child, a child that is a scope, a mod of that scope.
macro_rules! editor {
    ($di:ident, $builder:expr) => {{
        let builder: &mut $di::Builder = $builder;
        builder.attach(|_, window: &mut Window| window.dark = true);
        builder.attach(|_, _: &mut Window| Logger { resizes: 0 });
        builder.attach(|cx, _: &mut Window| cx.create(StatusBar { segments: Vec::new() }));
        builder.attach(|_, bar: &mut StatusBar| {
            bar.segments.push("clock");
            Clock
        });
    }};
}

fn row(name: &str, allocations: (usize, usize), ns: f64) {
    println!("| {name} | {} | {} | {ns:.1} |", allocations.0, allocations.1);
}

fn main() {
    println!("## Sizes (bytes)\n");
    println!("| type | size |");
    println!("|---|---|");
    let sizes: [(&str, usize); 10] = [
        ("Window", size_of::<Window>()),
        ("Scope<Window>", size_of::<di_h1::Scope<Window>>()),
        ("Result<Scope<Window>, di::Error>", size_of::<Result<di_h1::Scope<Window>, di_h1::Error>>()),
        ("di::Error", size_of::<di_h1::Error>()),
        ("Option<di::Error>", size_of::<Option<di_h1::Error>>()),
        ("Scope<u8>", size_of::<di_h1::Scope<u8>>()),
        ("Result<Scope<u8>, di::Error>", size_of::<Result<di_h1::Scope<u8>, di_h1::Error>>()),
        ("Scope<u64>", size_of::<di_h1::Scope<u64>>()),
        ("Result<Scope<u64>, di::Error>", size_of::<Result<di_h1::Scope<u64>, di_h1::Error>>()),
        ("Result<Scope<()>, di::Error>", size_of::<Result<di_h1::Scope<()>, di_h1::Error>>()),
    ];
    for (name, size) in sizes {
        println!("| `{name}` | {size} |");
    }

    println!("\n## Registering the editor's four mods and locking\n");
    println!("| build | allocations | bytes |");
    println!("|---|---|---|");
    let a = count(|| {
        let mut builder = di_a::Builder::new();
        editor!(di_a, &mut builder);
        black_box(builder.build());
    });
    println!("| A | {} | {} |", a.0, a.1);
    let h1 = count(|| {
        let mut builder = di_h1::Builder::new();
        editor!(di_h1, &mut builder);
        black_box(builder.build());
    });
    println!("| H1 | {} | {} |", h1.0, h1.1);

    println!("\n## Create and drop of one window\n");
    println!("| case | allocations | bytes | ns |");
    println!("|---|---|---|---|");

    let registry_a = {
        let mut builder = di_a::Builder::new();
        editor!(di_a, &mut builder);
        builder.build()
    };
    let cx = registry_a.cx();
    let once = || drop(black_box(cx.create(black_box(window()))));
    once();
    row("A: the editor, `create`", count(once), time(once));

    let registry = {
        let mut builder = di_h1::Builder::new();
        editor!(di_h1, &mut builder);
        builder.build()
    };
    let cx = registry.cx();
    let once = || drop(black_box(cx.create(black_box(window()))));
    once();
    row("H1: the editor, `create`", count(once), time(once));
    let once = || drop(black_box(cx.try_create(black_box(window()))));
    row("H1: the editor, `try_create`", count(once), time(once));
    let once = || drop(black_box(ready(cx.create_async(black_box(window())))));
    row("H1: the editor, `create_async` (no async mod)", count(once), time(once));

    let registry_a = {
        let mut builder = di_a::Builder::new();
        editor!(di_a, &mut builder);
        builder.attach(|_, _: &mut Window| Conn(1));
        builder.build()
    };
    let cx = registry_a.cx();
    let once = || drop(black_box(cx.create(black_box(window()))));
    row("A: + a connection that cannot fail, `create`", count(once), time(once));

    let registry = {
        let mut builder = di_h1::Builder::new();
        editor!(di_h1, &mut builder);
        builder.attach(|_, _: &mut Window| Conn(1));
        builder.build()
    };
    let cx = registry.cx();
    let once = || drop(black_box(cx.create(black_box(window()))));
    row("H1: + a connection that cannot fail, `create`", count(once), time(once));

    let registry = {
        let mut builder = di_h1::Builder::new();
        editor!(di_h1, &mut builder);
        builder.try_attach(|_, _: &mut Window| black_box(Ok::<Conn, Offline>(Conn(1))));
        builder.build()
    };
    let cx = registry.cx();
    let once = || drop(black_box(cx.try_create(black_box(window()))));
    row("H1: + a fallible connection that succeeds, `try_create`", count(once), time(once));

    let registry = {
        let mut builder = di_h1::Builder::new();
        editor!(di_h1, &mut builder);
        builder.try_attach(|_, _: &mut Window| black_box(Err::<Conn, Offline>(Offline)));
        builder.build()
    };
    let cx = registry.cx();
    let once = || drop(black_box(cx.try_create(black_box(window()))));
    row("H1: + a fallible connection that fails, `try_create`", count(once), time(once));
    // The failing mod runs last, so the failing create built every child of the editor first.
    let editor = {
        let mut builder = di_h1::Builder::new();
        editor!(di_h1, &mut builder);
        builder.build()
    };
    let built = count(|| drop(black_box(editor.cx().create(window()))));
    let failed = count(|| drop(black_box(cx.try_create(window()))));
    println!(
        "
The error of the failing create: {} allocation(s), {} bytes (the failing create minus          the editor's create).

| case | allocations | bytes | ns |
|---|---|---|---|",
        failed.0 - built.0,
        failed.1 - built.1
    );

    let registry = {
        let mut builder = di_h1::Builder::new();
        editor!(di_h1, &mut builder);
        builder.attach_async(async |_, _: &mut Window| Conn(black_box(1)));
        builder.build()
    };
    let cx = registry.cx();
    let once = || drop(black_box(ready(cx.create_async(black_box(window())))));
    row("H1: + an async connection (closure), `create_async`", count(once), time(once));

    struct Connect;
    impl di_h1::AsyncMod<Window> for Connect {
        type Child = Conn;
        type Error = std::convert::Infallible;
        async fn construct(
            &self,
            _: di_h1::Cx<'_>,
            _: &mut Window,
        ) -> Result<Conn, std::convert::Infallible> {
            Ok(Conn(black_box(1)))
        }
    }
    let registry = {
        let mut builder = di_h1::Builder::new();
        editor!(di_h1, &mut builder);
        builder.attach_async_mod(Connect);
        builder.build()
    };
    let cx = registry.cx();
    let once = || drop(black_box(ready(cx.create_async(black_box(window())))));
    row("H1: + an async connection (impl), `create_async`", count(once), time(once));

    let registry_a = di_a::Builder::new().build();
    let cx = registry_a.cx();
    let once = || drop(black_box(cx.create(black_box(window()))));
    row("A: a type without mods, `create`", count(once), time(once));
    let registry = di_h1::Builder::new().build();
    let cx = registry.cx();
    let once = || drop(black_box(cx.create(black_box(window()))));
    row("H1: a type without mods, `create`", count(once), time(once));
    let once = || drop(black_box(cx.try_create(black_box(window()))));
    row("H1: a type without mods, `try_create`", count(once), time(once));

    let _ = (Logger { resizes: 0 }.resizes, Conn(0).0, StatusBar { segments: vec![] }.segments);
    let w = window();
    let _ = (w.title, w.size, w.dark, w.sink);
}
