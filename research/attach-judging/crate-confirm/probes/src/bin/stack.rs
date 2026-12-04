//! What a level takes when scopes that own each other are dropped.
//!
//! The crate docs, "How deep a scope owns": "Measured with Rust 1.100 on x86-64 Windows, a level
//! takes about 60 bytes of stack in a release build and 300 in an unoptimized one where the
//! parent keeps the earlier scope, and about 200 to 260 bytes and 1 KiB where a mod moves it
//! into its child." `tests/stack.rs` of the crate holds the two shapes to ranges: 32..=96 and
//! 128..=384 optimized, 150..=450 and 600..=1500 unoptimized.
//!
//! This measures the two shapes as that test builds them, and other ways to write each of the
//! two, to see how far "the parent keeps it" and "a mod moves it into its child" carry. Every
//! parent has a `Marker` whose drop records the stack address; a level is the distance between
//! two marks (the median over all levels).
//!
//!   cargo +stable run -q --release -p confirm-probes --bin stack
//!   cargo +stable run -q -p confirm-probes --bin stack

use std::any::Any;
use std::cell::RefCell;
use std::hint::black_box;
use std::rc::Rc;
use std::thread;

use di::{Builder, Scope};

const LEVELS: usize = 200;

thread_local! {
    static MARKS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

#[inline(never)]
fn mark() {
    let local = 0u8;
    let address = std::ptr::from_ref(black_box(&local)).addr();
    MARKS.with(|marks| marks.borrow_mut().push(address));
}

struct Marker;

impl Drop for Marker {
    fn drop(&mut self) {
        mark();
    }
}

/// Runs `nest` on a thread of its own and returns (median, smallest, largest) step between two
/// marks, and the number of marks.
fn per_level(nest: impl FnOnce() + Send + 'static) -> (usize, usize, usize, usize) {
    let measure = move || {
        nest();
        let marks = MARKS.take();
        let mut steps: Vec<usize> = marks.windows(2).map(|pair| pair[0].abs_diff(pair[1])).collect();
        steps.sort_unstable();
        (steps[steps.len() / 2], steps[0], steps[steps.len() - 1], marks.len())
    };
    thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(measure).expect("a thread").join().expect("dropped")
}

fn report(group: &str, shape: &str, (median, least, most, marks): (usize, usize, usize, usize)) {
    let profile = if cfg!(debug_assertions) { "unoptimized" } else { "optimized" };
    assert_eq!(marks, LEVELS, "{shape}: every parent was dropped");
    println!("STACK {profile} {group} | {shape} | {median} B per level (least {least}, most {most})");
}

// ------------------------------------------------------------ the parent keeps the earlier scope

/// As `tests/stack.rs` of the crate has it.
struct KeepBox {
    #[allow(dead_code)]
    earlier: Option<Box<Scope<KeepBox>>>,
    #[allow(dead_code)]
    marker: Marker,
}

fn keep_box(children: bool) -> (usize, usize, usize, usize) {
    per_level(move || {
        let mut builder = Builder::new();
        if children {
            // Children that have nothing to do with the nesting.
            builder.attach(|_, _: &mut KeepBox| 1u64);
            builder.attach(|_, _: &mut KeepBox| String::from("child"));
        }
        let registry = builder.build();
        let cx = registry.cx();
        let mut top = cx.create(KeepBox { earlier: None, marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(KeepBox { earlier: Some(Box::new(top)), marker: Marker });
        }
        drop(top);
    })
}

struct KeepVec {
    #[allow(dead_code)]
    earlier: Vec<Scope<KeepVec>>,
    #[allow(dead_code)]
    marker: Marker,
}

fn keep_vec() -> (usize, usize, usize, usize) {
    per_level(|| {
        let registry = Builder::new().build();
        let cx = registry.cx();
        let mut top = cx.create(KeepVec { earlier: Vec::new(), marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(KeepVec { earlier: vec![top], marker: Marker });
        }
        drop(top);
    })
}

struct KeepRc {
    #[allow(dead_code)]
    earlier: Option<Rc<Scope<KeepRc>>>,
    #[allow(dead_code)]
    marker: Marker,
}

fn keep_rc() -> (usize, usize, usize, usize) {
    per_level(|| {
        let registry = Builder::new().build();
        let cx = registry.cx();
        let mut top = cx.create(KeepRc { earlier: None, marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(KeepRc { earlier: Some(Rc::new(top)), marker: Marker });
        }
        drop(top);
    })
}

struct KeepAny {
    #[allow(dead_code)]
    earlier: Option<Box<dyn Any>>,
    #[allow(dead_code)]
    marker: Marker,
}

fn keep_any() -> (usize, usize, usize, usize) {
    per_level(|| {
        let registry = Builder::new().build();
        let cx = registry.cx();
        let mut top = cx.create(KeepAny { earlier: None, marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(KeepAny { earlier: Some(Box::new(top)), marker: Marker });
        }
        drop(top);
    })
}

// ------------------------------------------------------------ a mod moves it into its child

/// As `tests/stack.rs` of the crate has it: a child that is a struct around the earlier scope.
struct Carry {
    earlier: Option<Box<Scope<Carry>>>,
    #[allow(dead_code)]
    marker: Marker,
}
struct Kept(#[allow(dead_code)] Option<Box<Scope<Carry>>>);

fn child_struct() -> (usize, usize, usize, usize) {
    per_level(|| {
        let mut builder = Builder::new();
        builder.max_depth(1);
        builder.attach(|_, carry: &mut Carry| Kept(carry.earlier.take()));
        let registry = builder.build();
        let cx = registry.cx();
        let mut top = cx.create(Carry { earlier: None, marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(Carry { earlier: Some(Box::new(top)), marker: Marker });
        }
        drop(top);
    })
}

/// The child is the `Option<Box<Scope>>` itself, as the audit's `stack iterative` has it.
struct CarryBare {
    earlier: Option<Box<Scope<CarryBare>>>,
    #[allow(dead_code)]
    marker: Marker,
}

fn child_bare() -> (usize, usize, usize, usize) {
    per_level(|| {
        let mut builder = Builder::new();
        builder.attach(|_, carry: &mut CarryBare| carry.earlier.take());
        let registry = builder.build();
        let cx = registry.cx();
        let mut top = cx.create(CarryBare { earlier: None, marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(CarryBare { earlier: Some(Box::new(top)), marker: Marker });
        }
        drop(top);
    })
}

/// A child with a destructor of its own.
struct CarryLoud {
    earlier: Option<Box<Scope<CarryLoud>>>,
    #[allow(dead_code)]
    marker: Marker,
}
struct KeptLoud(#[allow(dead_code)] Option<Box<Scope<CarryLoud>>>);
impl Drop for KeptLoud {
    fn drop(&mut self) {
        black_box(&self.0);
    }
}

fn child_with_drop() -> (usize, usize, usize, usize) {
    per_level(|| {
        let mut builder = Builder::new();
        builder.attach(|_, carry: &mut CarryLoud| KeptLoud(carry.earlier.take()));
        let registry = builder.build();
        let cx = registry.cx();
        let mut top = cx.create(CarryLoud { earlier: None, marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(CarryLoud { earlier: Some(Box::new(top)), marker: Marker });
        }
        drop(top);
    })
}

/// The child holds the earlier scope by value, without a box of its own.
struct CarryValue {
    earlier: Option<Box<Scope<CarryValue>>>,
    #[allow(dead_code)]
    marker: Marker,
}

fn child_by_value() -> (usize, usize, usize, usize) {
    per_level(|| {
        let mut builder = Builder::new();
        builder.attach(|_, carry: &mut CarryValue| carry.earlier.take().map(|earlier| *earlier));
        let registry = builder.build();
        let cx = registry.cx();
        let mut top = cx.create(CarryValue { earlier: None, marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(CarryValue { earlier: Some(Box::new(top)), marker: Marker });
        }
        drop(top);
    })
}

/// The child keeps the earlier scopes in a `Vec`, as a list of panes would.
struct CarryVec {
    earlier: Vec<Scope<CarryVec>>,
    #[allow(dead_code)]
    marker: Marker,
}
struct KeptVec(#[allow(dead_code)] Vec<Scope<CarryVec>>);

fn child_vec() -> (usize, usize, usize, usize) {
    per_level(|| {
        let mut builder = Builder::new();
        builder.attach(|_, carry: &mut CarryVec| KeptVec(std::mem::take(&mut carry.earlier)));
        let registry = builder.build();
        let cx = registry.cx();
        let mut top = cx.create(CarryVec { earlier: Vec::new(), marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(CarryVec { earlier: vec![top], marker: Marker });
        }
        drop(top);
    })
}

/// The child is a parent itself: the mod creates a `Shelf` through the registry and the shelf
/// keeps the earlier scope. One level of owning then passes through two scopes.
struct CarryNested {
    earlier: Option<Box<Scope<CarryNested>>>,
    #[allow(dead_code)]
    marker: Marker,
}
struct Shelf(#[allow(dead_code)] Option<Box<Scope<CarryNested>>>);

fn child_is_a_scope() -> (usize, usize, usize, usize) {
    per_level(|| {
        let mut builder = Builder::new();
        builder.attach(|cx, carry: &mut CarryNested| cx.create(Shelf(carry.earlier.take())));
        let registry = builder.build();
        let cx = registry.cx();
        let mut top = cx.create(CarryNested { earlier: None, marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(CarryNested { earlier: Some(Box::new(top)), marker: Marker });
        }
        drop(top);
    })
}

/// As `child_is_a_scope`, and the shelf's own mod moves the earlier scope on into its child:
/// the scope is kept by a child of a child.
struct CarryTwice {
    earlier: Option<Box<Scope<CarryTwice>>>,
    #[allow(dead_code)]
    marker: Marker,
}
struct Passing(Option<Box<Scope<CarryTwice>>>);
struct Holding(#[allow(dead_code)] Option<Box<Scope<CarryTwice>>>);

fn child_of_a_child() -> (usize, usize, usize, usize) {
    per_level(|| {
        let mut builder = Builder::new();
        builder.attach(|cx, carry: &mut CarryTwice| cx.create(Passing(carry.earlier.take())));
        builder.attach(|_, passing: &mut Passing| Holding(passing.0.take()));
        let registry = builder.build();
        let cx = registry.cx();
        let mut top = cx.create(CarryTwice { earlier: None, marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(CarryTwice { earlier: Some(Box::new(top)), marker: Marker });
        }
        drop(top);
    })
}

/// Taking the parent out instead of dropping the scope: `Scope::into_parent` at every level
/// would be a loop, but a holder that calls it once at the top still drops the rest by glue.
fn child_struct_into_parent() -> (usize, usize, usize, usize) {
    per_level(|| {
        let mut builder = Builder::new();
        builder.attach(|_, carry: &mut Carry| Kept(carry.earlier.take()));
        let registry = builder.build();
        let cx = registry.cx();
        let mut top = cx.create(Carry { earlier: None, marker: Marker });
        for _ in 1..LEVELS {
            top = cx.create(Carry { earlier: Some(Box::new(top)), marker: Marker });
        }
        drop(Scope::into_parent(top));
    })
}

// ------------------------------------------------------------ creates inside each other

/// A parent of a little more than `N` bytes whose mod creates the next one, as `tests/stack.rs`
/// of the crate has it: the child is the next scope by value.
struct Nested<const N: usize> {
    left: u32,
    #[allow(dead_code)]
    bytes: [u8; N],
}

/// A parent whose mod creates the next one and keeps it in a box.
struct NestedBoxed<const N: usize> {
    left: u32,
    #[allow(dead_code)]
    bytes: [u8; N],
}

const NESTED: u32 = 12;

fn nested_step(nest: impl FnOnce() + Send + 'static) -> usize {
    let measure = move || {
        nest();
        let marks = MARKS.take();
        assert_eq!(marks.len(), NESTED as usize, "every level ran its constructor");
        let mut steps: Vec<usize> = marks.windows(2).map(|pair| pair[0].abs_diff(pair[1])).collect();
        steps.sort_unstable();
        steps[steps.len() / 2]
    };
    thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(measure).expect("a thread").join().expect("nested")
}

fn nested<const N: usize>() -> usize {
    nested_step(|| {
        let mut builder = Builder::new();
        builder.attach(|cx, nested: &mut Nested<N>| {
            mark();
            let left = nested.left.checked_sub(1)?;
            Some(cx.create(Nested::<N> { left, bytes: [0; N] }))
        });
        let registry = builder.build();
        drop(registry.cx().create(Nested::<N> { left: NESTED - 1, bytes: [0; N] }));
    })
}

fn nested_boxed<const N: usize>() -> usize {
    nested_step(|| {
        let mut builder = Builder::new();
        builder.attach(|cx, nested: &mut NestedBoxed<N>| {
            mark();
            let left = nested.left.checked_sub(1)?;
            Some(Box::new(cx.create(NestedBoxed::<N> { left, bytes: [0; N] })))
        });
        let registry = builder.build();
        drop(registry.cx().create(NestedBoxed::<N> { left: NESTED - 1, bytes: [0; N] }));
    })
}

/// `Builder::max_depth`: "one level takes in a release build about 2 times the size of the
/// parent plus 0.5 KiB, in an unoptimized build up to 6 times the size of the parent plus
/// 1.5 KiB."
fn nested_rows() {
    let profile = if cfg!(debug_assertions) { "unoptimized" } else { "optimized" };
    let rows = [
        ("by value", size_of::<Nested<64>>(), nested::<64>()),
        ("by value", size_of::<Nested<1024>>(), nested::<1024>()),
        ("by value", size_of::<Nested<8192>>(), nested::<8192>()),
        ("boxed", size_of::<NestedBoxed<64>>(), nested_boxed::<64>()),
        ("boxed", size_of::<NestedBoxed<1024>>(), nested_boxed::<1024>()),
        ("boxed", size_of::<NestedBoxed<8192>>(), nested_boxed::<8192>()),
    ];
    for (kept, parent, level) in rows {
        // The whole multiples of the parent that fit, and what is left.
        let times = level / parent;
        println!(
            "NESTED {profile} | the child is the next scope {kept} | parent {parent} B | {level} B per level = {times} x parent + {} B",
            level - times * parent
        );
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("nested") {
        nested_rows();
        return;
    }
    println!(
        "== {} on {}-{}, {LEVELS} scopes that own each other, dropped from the outermost",
        if cfg!(debug_assertions) { "unoptimized" } else { "optimized" },
        std::env::consts::ARCH,
        std::env::consts::OS
    );
    let parent = "the parent keeps the earlier scope";
    report(parent, "Option<Box<Scope>> (tests/stack.rs)", keep_box(false));
    report(parent, "Option<Box<Scope>>, the scopes have two children", keep_box(true));
    report(parent, "Vec<Scope>", keep_vec());
    report(parent, "Option<Rc<Scope>>", keep_rc());
    report(parent, "Option<Box<dyn Any>>", keep_any());
    let child = "a mod moves it into its child";
    report(child, "struct around Option<Box<Scope>> (tests/stack.rs)", child_struct());
    report(child, "Option<Box<Scope>> itself (the audit's shape)", child_bare());
    report(child, "struct with a destructor of its own", child_with_drop());
    report(child, "Option<Scope> by value", child_by_value());
    report(child, "struct around Vec<Scope>", child_vec());
    report(child, "the child is a scope whose parent keeps it", child_is_a_scope());
    report(child, "the child is a scope whose child keeps it", child_of_a_child());
    report(child, "struct around Option<Box<Scope>>, into_parent at the top", child_struct_into_parent());
}
