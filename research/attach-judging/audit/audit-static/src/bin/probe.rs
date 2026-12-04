//! Break-it probes for attach-static.

#[path = "../../../common/probe_common.rs"]
mod pc;

use std::cell::Cell;
use std::rc::Rc;

use di::{Create, Mod, Registry, Scope, attach, mod_fn, parent};
use pc::*;

const C: &str = "static";

struct P(#[allow(dead_code)] Noisy);

// ------------------------------------------------------------------ p1: panic in a mod
fn p1() {
    let log = new_log();
    let fail = Rc::new(Cell::new(true));
    let r = Registry::new()
        .with(parent::<P>())
        .with(attach::<P, _>(mod_fn({
            let log = log.clone();
            move |_: &mut P| Noisy::new("first", &log)
        })))
        .with(attach::<P, _>(mod_fn({
            let log = log.clone();
            move |_: &mut P| Noisy::new("second", &log)
        })))
        .with(attach::<P, _>(mod_fn({
            let (log, fail) = (log.clone(), fail.clone());
            move |_: &mut P| {
                if fail.get() {
                    panic!("bomb");
                }
                Noisy::new("third", &log)
            }
        })))
        .with(attach::<P, _>(mod_fn({
            let log = log.clone();
            move |_: &mut P| Noisy::new("never", &log)
        })));
    let before = live();
    let result = caught(|| r.create(P(Noisy::new("parent", &log))));
    let order = take(&log);
    let ok = result.is_err() && order == ["second", "first", "parent"] && live() == before;
    report(C, "p1a panic-in-constructor", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live after {}", live() - before));

    for _ in 0..1000 {
        let _ = caught(|| r.create(P(Noisy::new("parent", &log))));
    }
    take(&log);
    fail.set(false);
    let scope = r.create(P(Noisy::new("parent", &log)));
    drop(scope);
    let order = take(&log);
    let ok = order == ["never", "third", "second", "first", "parent"] && live() == before;
    report(C, "p1b registry-usable-after-1001-panics", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));
}

struct Outer(#[allow(dead_code)] Noisy);
struct Inner(#[allow(dead_code)] Noisy);
struct MakeInner(Log);

impl<C, I> Mod<Outer, C, I> for MakeInner
where
    C: Create<Inner, I>,
{
    type Child = Scope<Inner, C::Children>;

    fn attach(&self, _outer: &mut Outer, cx: &C) -> Self::Child {
        cx.create(Inner(Noisy::new("inner", &self.0)))
    }
}

fn p1c() {
    let log = new_log();
    let r = Registry::new()
        .with(parent::<Outer>())
        .with(parent::<Inner>())
        .with(attach::<Outer, _>(mod_fn({
            let log = log.clone();
            move |_: &mut Outer| Noisy::new("outer-child-1", &log)
        })))
        .with(attach::<Outer, _>(MakeInner(log.clone())))
        .with(attach::<Inner, _>(mod_fn({
            let log = log.clone();
            move |_: &mut Inner| Noisy::new("inner-child-1", &log)
        })))
        .with(attach::<Inner, _>(mod_fn(|_: &mut Inner| -> u64 { panic!("inner bomb") })));
    let before = live();
    let result = caught(|| r.create(Outer(Noisy::new("outer", &log))));
    let order = take(&log);
    let ok = result.is_err() && order == ["inner-child-1", "inner", "outer-child-1", "outer"] && live() == before;
    report(C, "p1c nested-panic", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));
}

// ------------------------------------------------------------------ p2: a child's drop panics
fn p2() {
    let log = new_log();
    let r = Registry::new()
        .with(parent::<P>())
        .with(attach::<P, _>(mod_fn({
            let log = log.clone();
            move |_: &mut P| Noisy::new("first", &log)
        })))
        .with(attach::<P, _>(mod_fn({
            let log = log.clone();
            move |_: &mut P| Noisy::new("second", &log)
        })))
        .with(attach::<P, _>(mod_fn({
            let log = log.clone();
            move |_: &mut P| Noisy::bomb("third-bomb", &log)
        })))
        .with(attach::<P, _>(mod_fn({
            let log = log.clone();
            move |_: &mut P| Noisy::new("fourth", &log)
        })));
    let before = live();
    let scope = r.create(P(Noisy::new("parent", &log)));
    let result = caught(|| drop(scope));
    let order = take(&log);
    let ok = result.is_err() && order == ["fourth", "third-bomb", "second", "first", "parent"] && live() == before;
    report(C, "p2 child-drop-panics", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));

    let scope = r.create(P(Noisy::new("parent", &log)));
    let result = caught(|| scope.into_parent());
    let order = take(&log);
    let ok = result.is_err() && order == ["fourth", "third-bomb", "second", "first", "parent"] && live() == before;
    report(C, "p2b child-drop-panics-in-into_parent", if ok { "OK" } else { "DEFECT" }, format!("drops {order:?}, live {}", live() - before));
}

// ------------------------------------------------------------------ p4: parent swapped under its children
struct Named {
    name: &'static str,
}
struct Tag(&'static str);

fn p4() {
    let r = Registry::new().with(parent::<Named>()).with(attach::<Named, _>(mod_fn(|named: &mut Named| Tag(named.name))));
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
            a.child::<Tag, _>().0,
            old.name
        ),
    );
}

// ------------------------------------------------------------------ p5: duplicates
fn p5() {
    let r = Registry::new()
        .with(parent::<Named>())
        .with(attach::<Named, _>(mod_fn(|named: &mut Named| Tag(named.name))))
        .with(attach::<Named, _>(mod_fn(|named: &mut Named| Tag(named.name))));
    let scope = r.create(Named { name: "x" });
    report(
        C,
        "p5 same-mod-twice",
        "ACCEPTED",
        format!("two registrations of one mod type give {} bytes of children (two Tags); by-type lookup of Tag is then a compile error (E0283)", size_of_val(scope.parts().1)),
    );
}

fn main() {
    p1();
    p1c();
    p2();
    p4();
    p5();
}
