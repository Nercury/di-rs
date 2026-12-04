//! The stack that `di` takes where its docs put a number on it.
//!
//! Two statements give what one level of nesting takes: the docs of `Builder::max_depth` for
//! creates that run inside each other, and the crate docs, under "How deep a scope owns", for
//! dropping scopes that own each other. Numbers like these belong to one compiler, one target
//! and one set of profile settings. The scopes are nested and dropped on every target. What a
//! level took is compared with the docs on x86-64 Windows, where the numbers of the docs were
//! taken. The docs give a number for each kind of build; a test cannot tell which kind built
//! it, since any profile setting can be overridden, so a measurement has to lie between the
//! smallest and the largest number the docs state for any build.

use std::cell::RefCell;
use std::thread;

use di::{Builder, Scope};

/// Whether the numbers of the docs apply to this build: they were taken on this target.
const AS_DOCUMENTED: bool = cfg!(all(target_os = "windows", target_arch = "x86_64"));

thread_local! {
    /// Where the stack stood at every `mark` of this thread.
    static MARKS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Records where the stack stands: the address of a local of this function.
#[inline(never)]
fn mark() {
    let local = 0u8;
    let address = std::ptr::from_ref(std::hint::black_box(&local)).addr();
    MARKS.with(|marks| marks.borrow_mut().push(address));
}

/// Marks where the stack stands when it is dropped.
struct Marker;

impl Drop for Marker {
    fn drop(&mut self) {
        mark();
    }
}

/// Runs `nest`, which marks the stack once per level, on a thread of its own. Returns what a
/// level took, which is the distance between one mark and the next, and the number of marks.
fn stack_per_level(nest: impl FnOnce() + Send + 'static) -> (usize, usize) {
    let measure = move || {
        nest();
        let marks = MARKS.take();
        let mut steps: Vec<usize> = marks
            .windows(2)
            .map(|pair| pair[0].abs_diff(pair[1]))
            .collect();
        // The median: the outermost level is entered from other code than the levels inside
        // it, and may take another amount than they all do.
        steps.sort_unstable();
        (steps[steps.len() / 2], marks.len())
    };
    // Room for every level, whatever a level takes.
    thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(measure)
        .expect("the thread starts")
        .join()
        .expect("the scopes were nested and dropped")
}

/// A parent of a little more than `N` bytes whose mod creates the next one, `left` times.
struct Nested<const N: usize> {
    left: u32,
    #[allow(dead_code)]
    bytes: [u8; N],
}

/// What one of twelve creates of a `Nested<N>` that run inside each other takes.
fn a_nested_create<const N: usize>() -> usize {
    const LEVELS: u32 = 12;
    let (level, marks) = stack_per_level(|| {
        let mut builder = Builder::new();
        // The child is the next scope by value: the constructor returns it up the stack.
        builder.attach(|cx, nested: &mut Nested<N>| {
            mark();
            let left = nested.left.checked_sub(1)?;
            Some(cx.create(Nested::<N> {
                left,
                bytes: [0; N],
            }))
        });
        let registry = builder.build();
        drop(registry.cx().create(Nested::<N> {
            left: LEVELS - 1,
            bytes: [0; N],
        }));
    });
    assert_eq!(marks, LEVELS as usize, "every level ran its constructor");
    level
}

#[test]
fn a_level_of_nested_creates_takes_what_the_docs_of_max_depth_state() {
    let levels = [
        (size_of::<Nested<64>>(), a_nested_create::<64>()),
        (size_of::<Nested<1024>>(), a_nested_create::<1024>()),
        (size_of::<Nested<8192>>(), a_nested_create::<8192>()),
    ];
    if !AS_DOCUMENTED {
        return;
    }
    for (parent, level) in levels {
        // From "about 2 times the size of the parent" for cargo's default release profile to
        // "up to 6 times the size of the parent plus 1.5 KiB" for an unoptimized build. A level
        // holds the parent at least twice: as the argument of `create` and as its result.
        let stated = 2 * parent..=6 * parent + 1536;
        assert!(
            stated.contains(&level),
            "a nested create of a parent of {parent} bytes takes {level} bytes of stack, and \
             the docs of Builder::max_depth say {stated:?}"
        );
    }
}

/// How many scopes own each other in the two tests of that.
const OWNED: usize = 200;

/// A parent that keeps the scope that was created before it.
struct Keeper {
    #[allow(dead_code)]
    earlier: Option<Box<Scope<Keeper>>>,
    #[allow(dead_code)]
    marker: Marker,
}

/// A parent that carries the scope that was created before it until its mod moves that scope
/// into the child, a [`Kept`].
struct Carrier {
    earlier: Option<Box<Scope<Carrier>>>,
    #[allow(dead_code)]
    marker: Marker,
}

/// The child of a [`Carrier`]: the scope that was created before its parent.
struct Kept(#[allow(dead_code)] Option<Box<Scope<Carrier>>>);

/// What a level takes when `OWNED` scopes are dropped of which each parent keeps the scope
/// created before it.
fn a_drop_where_the_parent_keeps_the_earlier_scope() -> usize {
    let (level, marks) = stack_per_level(|| {
        let registry = Builder::new().build();
        let cx = registry.cx();
        let mut top = cx.create(Keeper {
            earlier: None,
            marker: Marker,
        });
        for _ in 1..OWNED {
            top = cx.create(Keeper {
                earlier: Some(Box::new(top)),
                marker: Marker,
            });
        }
        drop(top);
    });
    assert_eq!(marks, OWNED, "every parent was dropped");
    level
}

/// What a level takes when `OWNED` scopes are dropped of which each has a child that keeps
/// the scope created before it.
fn a_drop_where_a_child_keeps_the_earlier_scope() -> usize {
    let (level, marks) = stack_per_level(|| {
        let mut builder = Builder::new();
        // No create runs inside another, so one level of nesting is all the creates need.
        builder.max_depth(1);
        builder.attach(|_, carrier: &mut Carrier| Kept(carrier.earlier.take()));
        let registry = builder.build();
        let cx = registry.cx();
        let mut top = cx.create(Carrier {
            earlier: None,
            marker: Marker,
        });
        for _ in 1..OWNED {
            top = cx.create(Carrier {
                earlier: Some(Box::new(top)),
                marker: Marker,
            });
        }
        drop(top);
    });
    assert_eq!(marks, OWNED, "every parent was dropped");
    level
}

#[test]
fn dropping_scopes_that_own_each_other_takes_what_the_docs_state_per_level() {
    let in_the_parent = a_drop_where_the_parent_keeps_the_earlier_scope();
    let in_a_child = a_drop_where_a_child_keeps_the_earlier_scope();
    if !AS_DOCUMENTED {
        return;
    }
    // "a level takes about 60 bytes of stack in a release build and 300 in an unoptimized one
    // where the parent keeps the earlier scope, and about 200 to 260 bytes and 1 KiB where a
    // mod moves it into its child". Each range runs from below the release number to above the
    // unoptimized one, with room for other versions of the compiler.
    let (parent_keeps, child_keeps) = (32..=450, 128..=1500);
    assert!(
        in_a_child > in_the_parent,
        "a child that keeps the earlier scope takes more stack per level than a parent that \
         keeps it, in every build the docs describe: {in_a_child} against {in_the_parent} bytes"
    );
    assert!(
        parent_keeps.contains(&in_the_parent),
        "dropping a scope whose parent keeps the earlier scope takes {in_the_parent} bytes of \
         stack per level, and the crate docs say {parent_keeps:?}"
    );
    assert!(
        child_keeps.contains(&in_a_child),
        "dropping a scope whose child keeps the earlier scope takes {in_a_child} bytes of \
         stack per level, and the crate docs say {child_keeps:?}"
    );
}
