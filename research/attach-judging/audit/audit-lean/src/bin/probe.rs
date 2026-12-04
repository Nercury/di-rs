//! Break-it probes for attach-lean-erased.

#[path = "../../../common/probe_common.rs"]
mod pc;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use di::{Builder, Cx, Scope};
use pc::*;

const C: &str = "lean-erased";

struct P(#[allow(dead_code)] Noisy);

// ------------------------------------------------------------------ p1: panic in a constructor
fn p1() {
    let log = new_log();
    let fail = Rc::new(Cell::new(true));
    let mut b = Builder::new();
    b.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("first", &log)
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("second", &log)
    });
    b.attach({
        let (log, fail) = (log.clone(), fail.clone());
        move |_, _: &mut P| {
            if fail.get() {
                panic!("bomb");
            }
            Noisy::new("third", &log)
        }
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("never", &log)
    });
    let r = b.build();
    let before = live();
    let result = caught(|| r.create(P(Noisy::new("parent", &log))));
    let order = take(&log);
    let ok = result.is_err() && order == ["second", "first", "parent"] && live() == before;
    report(C, "p1a panic-in-constructor", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live after {}", live() - before));

    // 1000 more failing creates, then a good one.
    for _ in 0..1000 {
        let _ = caught(|| r.create(P(Noisy::new("parent", &log))));
    }
    take(&log);
    fail.set(false);
    let scope = r.create(P(Noisy::new("parent", &log)));
    let children = scope.child_count();
    drop(scope);
    let order = take(&log);
    let ok = children == 4 && order == ["never", "third", "second", "first", "parent"] && live() == before;
    report(C, "p1b registry-usable-after-1001-panics", if ok { "OK" } else { "DEFECT" }, format!("children {children}, drops {order:?}, live {}", live() - before));
}

// nested: a mod of the inner parent panics while the outer parent is being built
struct Outer(#[allow(dead_code)] Noisy);
struct Inner(#[allow(dead_code)] Noisy);

fn p1c() {
    let log = new_log();
    let mut b = Builder::new();
    b.attach({
        let log = log.clone();
        move |_, _: &mut Outer| Noisy::new("outer-child-1", &log)
    });
    b.attach({
        let log = log.clone();
        move |cx, _: &mut Outer| cx.create(Inner(Noisy::new("inner", &log)))
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut Inner| Noisy::new("inner-child-1", &log)
    });
    b.attach(|_, _: &mut Inner| -> u64 { panic!("inner bomb") });
    let r = b.build();
    let before = live();
    let result = caught(|| r.create(Outer(Noisy::new("outer", &log))));
    let order = take(&log);
    let ok = result.is_err() && order == ["inner-child-1", "inner", "outer-child-1", "outer"] && live() == before;
    report(C, "p1c nested-panic", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));
}

// ------------------------------------------------------------------ p2: a child's drop panics
fn p2() {
    let log = new_log();
    let mut b = Builder::new();
    b.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("first", &log)
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("second", &log)
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::bomb("third-bomb", &log)
    });
    b.attach({
        let log = log.clone();
        move |_, _: &mut P| Noisy::new("fourth", &log)
    });
    let r = b.build();
    let before = live();
    let scope = r.create(P(Noisy::new("parent", &log)));
    let result = caught(|| drop(scope));
    let order = take(&log);
    let ok = result.is_err() && order == ["fourth", "third-bomb", "second", "first", "parent"] && live() == before;
    report(C, "p2 child-drop-panics", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));

    // the same through into_parent
    let scope = r.create(P(Noisy::new("parent", &log)));
    let result = caught(|| scope.into_parent());
    let order = take(&log);
    let ok = result.is_err() && order == ["fourth", "third-bomb", "second", "first", "parent"] && live() == before;
    report(C, "p2b child-drop-panics-in-into_parent", if ok { "OK" } else { "NOTE" }, format!("drops {order:?}, live {}", live() - before));
}

// ------------------------------------------------------------------ p4: parent swapped under its children
struct Named {
    name: &'static str,
}
struct Tag(&'static str);

fn p4() {
    let mut b = Builder::new();
    b.attach(|_, parent: &mut Named| Tag(parent.name));
    let r = b.build();
    let mut a = r.create(Named { name: "a" });
    let unrelated = Named { name: "never-went-through-the-registry" };
    let old = std::mem::replace(&mut *a, unrelated);
    report(
        C,
        "p4 mem::replace-through-DerefMut",
        "HOLE",
        format!(
            "compiles and runs: scope now holds parent `{}` with the child built for `{}`; the old parent `{}` left without its children",
            a.name,
            a.child::<Tag>().map(|tag| tag.0).unwrap_or("?"),
            old.name
        ),
    );
}

// ------------------------------------------------------------------ p5: duplicates
fn same_sig_a(_: Cx<'_>, _: &mut Named) -> u32 {
    1
}
fn same_sig_b(_: Cx<'_>, _: &mut Named) -> u32 {
    2
}

fn p5() {
    // one closure expression, different captures
    let result = caught(|| {
        let mut b = Builder::new();
        for name in ["a", "b", "c"] {
            b.attach(move |_, _: &mut Named| Tag(name));
        }
        b.build().create(Named { name: "x" }).child_count()
    });
    report(
        C,
        "p5a one-closure-expression-three-captures",
        if result.is_err() { "REJECTED" } else { "ACCEPTED" },
        format!("{result:?}"),
    );
    // two functions coerced to one fn pointer type
    let result = caught(|| {
        let mut b = Builder::new();
        b.attach(same_sig_a as fn(Cx<'_>, &mut Named) -> u32);
        b.attach(same_sig_b as fn(Cx<'_>, &mut Named) -> u32);
        b.build().create(Named { name: "x" }).child_count()
    });
    report(
        C,
        "p5b two-functions-as-fn-pointers",
        if result.is_err() { "REJECTED" } else { "ACCEPTED" },
        format!("{result:?}"),
    );
    // the same function items directly
    let result = caught(|| {
        let mut b = Builder::new();
        b.attach(same_sig_a);
        b.attach(same_sig_b);
        b.build().create(Named { name: "x" }).child_count()
    });
    report(C, "p5c two-function-items", if result.is_err() { "REJECTED" } else { "ACCEPTED" }, format!("{result:?}"));
    // the same registration function twice
    let result = caught(|| {
        let mut b = Builder::new();
        mod_theme::register(&mut b);
        mod_theme::register(&mut b);
    });
    report(C, "p5d same-registration-twice", if result.is_err() { "REJECTED" } else { "ACCEPTED" }, format!("{result:?}"));
}

// ------------------------------------------------------------------ p11: a strong Rc in a hook
struct Hooked {
    hooks: Vec<Box<dyn Fn() -> usize>>,
    log: Log,
}
impl Drop for Hooked {
    fn drop(&mut self) {
        self.log.borrow_mut().push("parent (its Drop impl)".to_string());
    }
}

fn p11() {
    let log = new_log();
    let mut b = Builder::new();
    b.attach({
        let log = log.clone();
        move |_, parent: &mut Hooked| {
            let state = Rc::new(Noisy::new("child-state", &log));
            let seen = state.clone(); // the mistake: a strong Rc where the design needs a Weak
            parent.hooks.push(Box::new(move || seen.name.len()));
            state
        }
    });
    let r = b.build();
    let scope = r.create(Hooked { hooks: Vec::new(), log: log.clone() });
    let used = scope.hooks[0]();
    drop(scope);
    let order = take(&log);
    let ok = order == ["child-state", "parent (its Drop impl)"];
    report(
        C,
        "p11 strong-Rc-in-hook",
        if ok { "OK" } else { "HAZARD" },
        format!("drops {order:?} (hook returned {used}); the child outlives the parent's Drop and nothing reports it"),
    );
}

// ------------------------------------------------------------------ many children on one parent
thread_local! {
    static CHILD_DROPS: Cell<usize> = const { Cell::new(0) };
}
struct Big(#[allow(dead_code)] u8);
struct Child(#[allow(dead_code)] usize);
impl Drop for Child {
    fn drop(&mut self) {
        CHILD_DROPS.with(|drops| drops.set(drops.get() + 1));
    }
}
fn ctor<const K: usize>(_: Cx<'_>, _: &mut Big) -> Child {
    Child(K)
}
fn reg<const K: usize>(b: &mut Builder, n: usize) {
    if K < n {
        b.attach(ctor::<K>);
    }
}
fn register_many(b: &mut Builder, n: usize) {
    include!("../../../common/gen_many.rs");
}

fn many(n: usize) {
    let start = Instant::now();
    let mut b = Builder::new();
    register_many(&mut b, n);
    let r = b.build();
    let registered = start.elapsed();
    let start = Instant::now();
    let scope = r.create(Big(0));
    let created = start.elapsed();
    let children = scope.child_count();
    println!("PROBE {C} many n={n} registered in {registered:?}, created in {created:?}, children={children}; dropping...");
    let start = Instant::now();
    drop(scope);
    let dropped = start.elapsed();
    let drops = CHILD_DROPS.with(Cell::get);
    println!("PROBE {C} many n={n} OK: dropped {drops} children in {dropped:?}");
}

// ------------------------------------------------------------------ nesting
thread_local! {
    static DEEPEST: Cell<usize> = const { Cell::new(usize::MAX) };
}
struct Folder {
    depth: u32,
}
struct BigFolder {
    depth: u32,
    #[allow(dead_code)]
    pad: [u8; 8192],
}

fn nest(depth: u32, limit: u32) {
    let mut b = Builder::new();
    b.max_depth(limit);
    b.attach(|cx, folder: &mut Folder| {
        DEEPEST.with(|deepest| deepest.set(deepest.get().min(stack_mark())));
        (folder.depth > 0).then(|| cx.create(Folder { depth: folder.depth - 1 }))
    });
    let r = b.build();
    let top = stack_mark();
    println!("PROBE {C} nest depth={depth} limit={limit}: creating...");
    let result = caught(|| r.create(Folder { depth }));
    match result {
        Err(message) => println!("PROBE {C} nest depth={depth} limit={limit} PANIC: {message}"),
        Ok(root) => {
            let used = top - DEEPEST.with(Cell::get);
            let mut levels = 1;
            let mut folder = &root;
            while let Some(Some(child)) = folder.child::<Option<Scope<Folder>>>() {
                levels += 1;
                folder = child;
            }
            println!(
                "PROBE {C} nest depth={depth} created {levels} levels, stack used {used} bytes ({} per level); dropping...",
                used / levels
            );
            drop(root);
            println!("PROBE {C} nest depth={depth} limit={limit} OK: created and dropped");
        }
    }
}

fn bignest(depth: u32, limit: u32) {
    let mut b = Builder::new();
    b.max_depth(limit);
    b.attach(|cx, folder: &mut BigFolder| {
        DEEPEST.with(|deepest| deepest.set(deepest.get().min(stack_mark())));
        (folder.depth > 0).then(|| Box::new(cx.create(BigFolder { depth: folder.depth - 1, pad: [0; 8192] })))
    });
    let r = b.build();
    let top = stack_mark();
    println!("PROBE {C} bignest depth={depth} limit={limit}: creating 8 KB parents...");
    let result = caught(|| r.create(BigFolder { depth, pad: [0; 8192] }));
    match result {
        Err(message) => println!("PROBE {C} bignest depth={depth} PANIC: {message}"),
        Ok(root) => {
            let used = top - DEEPEST.with(Cell::get);
            println!("PROBE {C} bignest depth={depth} OK: stack used {used} bytes ({} per level)", used / (depth as usize + 1));
            drop(root);
        }
    }
}

// ------------------------------------------------------------------ the depth guard and Registry::create
struct Loop;

fn bypass() {
    use std::cell::OnceCell;
    use std::rc::Weak;

    use di::Registry;

    let handle: Rc<OnceCell<Weak<Registry>>> = Rc::new(OnceCell::new());
    let mut b = Builder::new();
    b.attach({
        let handle = handle.clone();
        move |_cx, _: &mut Loop| {
            // A constructor that reaches the registry by another way than its Cx: the nesting
            // depth starts again at zero.
            let registry = handle.get().and_then(Weak::upgrade).expect("the registry");
            Box::new(registry.create(Loop))
        }
    });
    let registry = Rc::new(b.build());
    let _ = handle.set(Rc::downgrade(&registry));
    println!("PROBE {C} bypass: a constructor cycle through Registry::create instead of Cx::create...");
    let result = caught(|| registry.create(Loop));
    println!("PROBE {C} bypass PANIC (guard held): {:?}", result.err());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize| args.get(index).and_then(|arg| arg.parse::<usize>().ok()).expect("a number");
    match args.first().map(String::as_str) {
        None => {
            p1();
            p1c();
            p2();
            p4();
            p5();
            p11();
        }
        Some("bypass") => bypass(),
        Some("many") => many(number(1)),
        Some("nest") => nest(number(1) as u32, number(2) as u32),
        Some("bignest") => bignest(number(1) as u32, number(2) as u32),
        Some(other) => panic!("unknown probe {other}"),
    }
}
