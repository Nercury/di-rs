//! The design choices behind `di`, measured side by side on a synthetic parent with 8-byte
//! children. Run: `cargo +stable run --release -p measure --bin variants`, or, for timings that
//! can be trusted on the machine this was written on, the built `target\release\variants.exe`
//! itself (`measure::launch` says why).
//!
//! - `LOOKUP` lines: finding the table of a parent type among 2, 16 and 128 registered types, with
//!   SipHash, with an identity hasher, and by bisection of a sorted `Vec`.
//! - `DESIGN` lines: allocations, bytes and time of one create plus drop, for the 2015 proof of
//!   concept (`research/poc-2015`, `revised.rs`, compiled from that directory), for registries
//!   that differ from it in one part at a time (`lab.rs`), for `di` itself, and for a registry
//!   that recycles child nodes (`pool.rs`).
//! - `REGISTER` and `SIZE` lines: what registering a mod allocates, and the sizes involved.
//!
//! Timing follows `measure::timing`: 1,048,576 iterations per run, best of 7 runs, taken again
//! while the runs spread more than 10%. The parent is built outside the timed region. On Windows
//! the measurements run in a second process, pinned to the fast cores; see `measure::launch`.

#![forbid(unsafe_code)]

mod lab;
// Compiled from the proof of concept's own directory. `rustfmt::skip` keeps `cargo fmt` in this
// workspace from rewriting that file.
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../../../../poc-2015/poc/src/revised.rs"]
mod poc;
mod pool;

use std::any::TypeId;
use std::rc::Rc;

use lab::{Attach, Boxes, Chain, FnLab, Identity, Lab, Lookup, Sip, Sorted};
use measure::alloc::{Counting, Counts, count};
use measure::timing::{Bench, Timing};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

struct Parent(u64);
struct Mid(u64);
#[allow(dead_code)]
struct Kid(u64);
/// Parent types that only fill the registry.
struct Other<const N: usize>;

const SCENARIOS: [&str; 5] = ["no mods", "1 patch", "1 child", "3 children", "2 levels"];

/// One create plus drop of a `Parent` scope: allocator calls of the first one, of the second one,
/// and the time once warm.
struct Cell {
    first: Counts,
    second: Counts,
    timing: Timing,
}

fn cell<S>(bench: &Bench, create: impl Fn(Parent) -> S) -> Cell {
    let parent = Parent(1);
    let ((), first) = count(|| drop(create(parent)));
    let parent = Parent(1);
    let ((), second) = count(|| drop(create(parent)));
    let timing = bench.time(|| Parent(1), &create);
    Cell { first, second, timing }
}

/// Gives sixteen other parent types one mod each.
macro_rules! others {
    ($registry:ident, $attach:ident: $($n:literal)*) => {
        $( $registry.$attach(|_, _: &mut Other<$n>| Kid($n)); )*
    };
}

/// Builds the five scenarios with a registry whose mods are closures `(handle, &mut P) -> C`, and
/// measures each.
macro_rules! closure_row {
    ($bench:expr, $new:expr, $attach:ident, $create:ident, |$registry:ident| $freeze:expr) => {{
        let mut cells = Vec::new();
        {
            let mut $registry = $new;
            others!($registry, $attach: 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
            let frozen = $freeze;
            cells.push(cell($bench, |parent| frozen.$create(parent)));
        }
        {
            let mut $registry = $new;
            $registry.$attach(|_, parent: &mut Parent| parent.0 += 1);
            let frozen = $freeze;
            cells.push(cell($bench, |parent| frozen.$create(parent)));
        }
        {
            let mut $registry = $new;
            $registry.$attach(|_, parent: &mut Parent| Kid(parent.0));
            let frozen = $freeze;
            cells.push(cell($bench, |parent| frozen.$create(parent)));
        }
        {
            let mut $registry = $new;
            $registry.$attach(|_, parent: &mut Parent| Kid(parent.0));
            $registry.$attach(|_, parent: &mut Parent| Kid(parent.0 + 1));
            $registry.$attach(|_, parent: &mut Parent| Kid(parent.0 + 2));
            let frozen = $freeze;
            cells.push(cell($bench, |parent| frozen.$create(parent)));
        }
        {
            let mut $registry = $new;
            $registry.$attach(|handle, parent: &mut Parent| handle.$create(Mid(parent.0)));
            $registry.$attach(|_, mid: &mut Mid| Kid(mid.0));
            let frozen = $freeze;
            cells.push(cell($bench, |parent| frozen.$create(parent)));
        }
        cells
    }};
}

/// The mods of the function-pointer registry: trait impls on the child types.
struct Touched;

impl Attach<Parent> for Touched {
    fn attach(_: &FnLab, parent: &mut Parent) -> Touched {
        parent.0 += 1;
        Touched
    }
}

impl Attach<Parent> for Kid {
    fn attach(_: &FnLab, parent: &mut Parent) -> Kid {
        Kid(parent.0)
    }
}

impl Attach<Parent> for lab::Scope<Mid, Chain> {
    fn attach(lab: &FnLab, parent: &mut Parent) -> Self {
        lab.create(Mid(parent.0))
    }
}

impl Attach<Mid> for Kid {
    fn attach(_: &FnLab, mid: &mut Mid) -> Kid {
        Kid(mid.0)
    }
}

impl<const N: usize> Attach<Other<N>> for Kid {
    fn attach(_: &FnLab, _: &mut Other<N>) -> Kid {
        Kid(N as u64)
    }
}

fn fn_pointer_row(bench: &Bench) -> Vec<Cell> {
    let mut cells = Vec::new();
    let mut lab = FnLab::default();
    macro_rules! others {
        ($($n:literal)*) => { $( lab.add::<Other<$n>, Kid>(); )* };
    }
    others!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
    cells.push(cell(bench, |parent| lab.create(parent)));
    let mut lab = FnLab::default();
    lab.add::<Parent, Touched>();
    cells.push(cell(bench, |parent| lab.create(parent)));
    let mut lab = FnLab::default();
    lab.add::<Parent, Kid>();
    cells.push(cell(bench, |parent| lab.create(parent)));
    let mut lab = FnLab::default();
    for _ in 0..3 {
        lab.add::<Parent, Kid>();
    }
    cells.push(cell(bench, |parent| lab.create(parent)));
    let mut lab = FnLab::default();
    lab.add::<Parent, lab::Scope<Mid, Chain>>();
    lab.add::<Mid, Kid>();
    cells.push(cell(bench, |parent| lab.create(parent)));
    cells
}

fn print_design(label: &str, cells: &[Cell]) {
    let mut line = format!("DESIGN {label:<44}");
    for cell in cells {
        let allocs = if cell.first.allocs == cell.second.allocs {
            format!("{}a {}B", cell.second.allocs + cell.second.reallocs, cell.second.bytes)
        } else {
            format!(
                "{}>{}a {}>{}B",
                cell.first.allocs + cell.first.reallocs,
                cell.second.allocs + cell.second.reallocs,
                cell.first.bytes,
                cell.second.bytes
            )
        };
        line.push_str(&format!(" | {allocs:>12} {:>6.1}ns", cell.timing.best));
    }
    println!("{line}");
    let spreads: Vec<String> = cells
        .iter()
        .map(|cell| {
            let unreliable = if cell.timing.doubt().is_some() { " UNRELIABLE" } else { "" };
            format!("{:.0}% in {} attempt(s){unreliable}", cell.timing.spread() * 100.0, cell.timing.attempts)
        })
        .collect();
    println!("SPREAD {label:<44} | {}", spreads.join(" | "));
}

fn id_of<const N: usize>() -> TypeId {
    TypeId::of::<Other<N>>()
}

/// 256 distinct type ids.
fn ids() -> Vec<TypeId> {
    macro_rules! row {
        ($($hi:literal)*) => {
            [$([
                id_of::<{ $hi * 16 }>(), id_of::<{ $hi * 16 + 1 }>(), id_of::<{ $hi * 16 + 2 }>(), id_of::<{ $hi * 16 + 3 }>(),
                id_of::<{ $hi * 16 + 4 }>(), id_of::<{ $hi * 16 + 5 }>(), id_of::<{ $hi * 16 + 6 }>(), id_of::<{ $hi * 16 + 7 }>(),
                id_of::<{ $hi * 16 + 8 }>(), id_of::<{ $hi * 16 + 9 }>(), id_of::<{ $hi * 16 + 10 }>(), id_of::<{ $hi * 16 + 11 }>(),
                id_of::<{ $hi * 16 + 12 }>(), id_of::<{ $hi * 16 + 13 }>(), id_of::<{ $hi * 16 + 14 }>(), id_of::<{ $hi * 16 + 15 }>(),
            ],)*]
        };
    }
    row!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15).concat()
}

/// Feeds the keys of `keys` round robin.
fn cycle(keys: &[TypeId]) -> impl FnMut() -> TypeId + '_ {
    let mut next = 0;
    move || {
        next = (next + 1) % keys.len();
        keys[next]
    }
}

const SIZES: [usize; 3] = [2, 16, 128];

/// Time of one lookup that hits and one that misses, per registry size.
fn lookup_row<L: Lookup>(bench: &Bench, label: &str, ids: &[TypeId]) {
    let mut line = format!("LOOKUP {label:<44}");
    for size in SIZES {
        let (present, absent) = (&ids[..size], &ids[128..128 + size]);
        let mut lookup = L::default();
        for &id in present {
            lookup.table_mut(id, || Box::new(()));
        }
        let hit = bench.time(cycle(present), |id| lookup.get(id).is_some());
        let miss = bench.time(cycle(absent), |id| lookup.get(id).is_some());
        line.push_str(&format!(" | {:>5.1} {:>5.1}", hit.best, miss.best));
    }
    println!("{line}");
}

fn main() {
    measure::launch::settle();
    let bench = Bench::new();
    let ids = ids();
    println!("LOOKUP ns per lookup, hit then miss, keys taken round robin   |  2 types    | 16 types    | 128 types");
    {
        let mut line = format!("LOOKUP {:<44}", "(the timing loop alone)");
        for size in SIZES {
            let none = bench.time(cycle(&ids[..size]), |id| id == ids[0]);
            line.push_str(&format!(" | {:>5.1} {:>5}", none.best, ""));
        }
        println!("{line}");
    }
    lookup_row::<Sip>(&bench, "HashMap, SipHash 1-3 (std default)", &ids);
    lookup_row::<Identity>(&bench, "HashMap, identity hasher", &ids);
    lookup_row::<Sorted>(&bench, "sorted Vec, bisection", &ids);

    println!();
    println!(
        "DESIGN allocations (a) and bytes (B) of one create+drop, and its time; `x>y` is first create > later creates"
    );
    println!("DESIGN {:<44} | {}", "", SCENARIOS.map(|name| format!("{name:>21}")).join(" | "));
    print_design(
        "poc-2015 revised: SipHash, untyped, Vec<Box>",
        &closure_row!(&bench, poc::Dependencies::new(), on_one, create_dependencies, |registry| registry),
    );
    print_design(
        "typed table, SipHash, Vec<Box>, skip ()",
        &closure_row!(&bench, Lab::<Sip, Boxes>::new(), attach, create, |registry| registry),
    );
    print_design(
        "typed table, identity hash, Vec<Box>",
        &closure_row!(&bench, Lab::<Identity, Boxes>::new(), attach, create, |registry| registry),
    );
    print_design(
        "typed table, sorted Vec, Vec<Box>",
        &closure_row!(&bench, Lab::<Sorted, Boxes>::new(), attach, create, |registry| registry),
    );
    print_design(
        "typed table, identity hash, chain",
        &closure_row!(&bench, Lab::<Identity, Chain>::new(), attach, create, |registry| registry),
    );
    print_design("same, mods as fn pointers from trait impls", &fn_pointer_row(&bench));
    print_design(
        "di (identity hash, chain, depth limit)",
        &closure_row!(&bench, di::Builder::new(), attach, create, |registry| registry.build()),
    );
    print_design(
        "identity hash, recycled nodes (pool.rs)",
        &closure_row!(&bench, pool::Pooled::default(), attach, create, |registry| registry),
    );

    println!();
    let mut builder = di::Builder::new();
    let ((), first) = count(|| builder.attach(|_, parent: &mut Parent| parent.0 += 1));
    let ((), second) = count(|| builder.attach(|_, parent: &mut Parent| parent.0 += 2));
    let captured = Rc::new(7u64);
    let ((), capturing) = count(|| builder.attach(move |_, parent: &mut Parent| parent.0 += *captured));
    println!(
        "REGISTER di, boxed closures: first mod of a parent type {}; next mod of that type {}; a closure capturing 8 bytes {}",
        calls(first),
        calls(second),
        calls(capturing)
    );
    let mut lab = FnLab::default();
    let ((), first) = count(|| lab.add::<Parent, Touched>());
    let ((), second) = count(|| lab.add::<Parent, Kid>());
    println!(
        "REGISTER fn pointers: first mod of a parent type {}; next mod of that type {}; captures are not possible",
        calls(first),
        calls(second)
    );
    let mut deps = poc::Dependencies::new();
    let ((), first) = count(|| deps.on_one(|_, parent: &mut Parent| parent.0 += 1));
    let ((), second) = count(|| deps.on_one(|_, parent: &mut Parent| parent.0 += 2));
    println!(
        "REGISTER poc-2015 revised: first mod of a parent type {}; next mod of that type {}",
        calls(first),
        calls(second)
    );

    println!(
        "SIZE scope header beyond the parent: poc-2015 {} B, chain {} B, di {} B, recycled nodes {} B",
        size_of::<poc::Scope<u64>>() - 8,
        size_of::<lab::Scope<u64, Chain>>() - 8,
        size_of::<di::Scope<u64>>() - 8,
        size_of::<pool::Scope<u64>>() - 8,
    );
    println!(
        "SIZE one stored mod: boxed closure {} B (plus its captures on the heap), fn pointer {} B",
        size_of::<Box<dyn Fn(di::Cx<'_>, &mut Parent)>>(),
        size_of::<fn(&FnLab, &mut Parent, &mut Chain)>(),
    );
    println!("INFO {}", bench.summary());
}

fn calls(counts: Counts) -> String {
    format!("{} alloc + {} realloc, {} B", counts.allocs, counts.reallocs, counts.bytes)
}
