//! Check 6: design limitations of the PoC, each shown briefly.
//! - Drop order: the parent drops before its children, and siblings first-to-last; `revised` shows
//!   reverse construction order is a field-order change plus a small `Drop`.
//! - Parent access: constructors get `&P` (compile check); `revised` gets `&mut P` in safe Rust; the
//!   PoC needs interior mutability in the parent instead.
//! - Other dependencies: only by capture at registration (`&Dependencies` holds no instances); the
//!   capture must be owned (compile check), so shared ones become `Arc`.
//! - A child cannot borrow from its parent; a parent cannot borrow anything (compile checks).
//! - Cycles between registrations are not detected: the first create recurses until the stack
//!   overflows (run in a child process).

use std::cell::RefCell;
use std::process::Command;
use std::sync::{Arc, Mutex};

use poc2015::harness::{CompileCheck, Report};
use poc2015::{original, revised, send};

static EVENTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn event(text: String) {
    EVENTS.lock().unwrap().push(text);
}

fn take_events() -> Vec<String> {
    std::mem::take(&mut *EVENTS.lock().unwrap())
}

/// Logs its construction and its drop.
struct Noisy(&'static str);

impl Noisy {
    fn new(name: &'static str) -> Noisy {
        event(format!("new {name}"));
        Noisy(name)
    }
}

impl Drop for Noisy {
    fn drop(&mut self) {
        event(format!("drop {}", self.0));
    }
}

struct Parent(#[allow(dead_code)] Noisy);
struct Mid(#[allow(dead_code)] Noisy);

/// `Parent -> [Scope<Mid> -> [leaf], sibling]`; returns (construction events, drop events).
fn drop_order_original() -> (Vec<String>, Vec<String>) {
    use original::WithAll;
    let mut deps = original::Dependencies::new();
    deps.on_one(|deps, _: &Parent| Mid(Noisy::new("mid")).with_all(deps));
    deps.on_one(|_, _: &Mid| Noisy::new("leaf"));
    deps.on_one(|_, _: &Parent| Noisy::new("sibling"));
    let scope = Parent(Noisy::new("parent")).with_all(&deps);
    let constructed = take_events();
    drop(scope);
    (constructed, take_events())
}

fn drop_order_revised() -> (Vec<String>, Vec<String>) {
    use revised::WithAll;
    let mut deps = revised::Dependencies::new();
    deps.on_one(|deps, _: &mut Parent| Mid(Noisy::new("mid")).with_all(deps));
    deps.on_one(|_, _: &mut Mid| Noisy::new("leaf"));
    deps.on_one(|_, _: &mut Parent| Noisy::new("sibling"));
    let scope = Parent(Noisy::new("parent")).with_all(&deps);
    let constructed = take_events();
    drop(scope);
    (constructed, take_events())
}

fn names(events: &[String]) -> Vec<&str> {
    events.iter().map(|e| e.split(' ').nth(1).unwrap_or("")).collect()
}

struct Router {
    routes: Vec<&'static str>,
}

struct RefCellRouter {
    routes: RefCell<Vec<&'static str>>,
}

struct Feature;

struct Db {
    #[allow(dead_code)]
    name: &'static str,
}

struct Request;

struct Handler {
    #[allow(dead_code)]
    db: Arc<Db>,
}

/// Two registrations that create each other: A -> B -> A -> ...
fn cycle() {
    use original::WithAll;
    struct A;
    struct B;
    let mut deps = original::Dependencies::new();
    deps.on_one(|deps, _: &A| B.with_all(deps));
    deps.on_one(|deps, _: &B| A.with_all(deps));
    A.with_all(&deps);
}

fn main() {
    if std::env::args().any(|arg| arg == "--cycle") {
        cycle();
        return;
    }
    let mut report = Report::default();

    let (constructed, dropped) = drop_order_original();
    report.result("check6/drop-order/original", format!("construction {:?} -> drop {:?}", names(&constructed), names(&dropped)));
    report.check(
        "check6/drop-order/original-is-parent-first",
        names(&dropped) == names(&constructed),
        "the PoC drops in construction order: parent before its children, siblings first-to-last",
    );
    let (constructed, dropped) = drop_order_revised();
    report.result("check6/drop-order/revised", format!("construction {:?} -> drop {:?}", names(&constructed), names(&dropped)));
    let mut reversed = names(&constructed);
    reversed.reverse();
    report.check(
        "check6/drop-order/revised-is-reverse",
        names(&dropped) == reversed,
        "with `childs` declared before `obj` and children popped from the back, drop order is the reverse of construction",
    );

    // A feature registering itself into its parent: works with `&mut P` ...
    let mut deps = revised::Dependencies::new();
    deps.on_one(|_, router: &mut Router| {
        router.routes.push("/blog");
        Feature
    });
    deps.on_one(|_, router: &mut Router| {
        router.routes.push("/shop");
        Feature
    });
    let scope = deps.create_dependencies(Router { routes: vec![] });
    report.check("check6/mut-parent/revised", scope.obj.routes == ["/blog", "/shop"], format!("&mut P constructors registered routes {:?}", scope.obj.routes));
    // ... and with the PoC's `&P` only through interior mutability in the parent type.
    let mut deps = original::Dependencies::new();
    deps.on_one(|_, router: &RefCellRouter| router.routes.borrow_mut().push("/blog"));
    deps.on_one(|_, router: &RefCellRouter| router.routes.borrow_mut().push("/shop"));
    let scope = deps.create_dependencies(RefCellRouter { routes: RefCell::new(vec![]) });
    let routes = scope.obj.routes.borrow().clone();
    report.check("check6/mut-parent/original-needs-refcell", routes == ["/blog", "/shop"], format!("&P constructors registered routes {routes:?} through RefCell"));

    // A dependency other than the parent: captured when the constructor is registered.
    let db = Arc::new(Db { name: "main" });
    let mut deps = send::Dependencies::new();
    let db_for_constructor = Arc::clone(&db);
    deps.on_one(move |_, _: &Request| Handler { db: Arc::clone(&db_for_constructor) });
    let first = deps.create_dependencies(Request);
    let second = deps.create_dependencies(Request);
    report.check(
        "check6/other-dependency-by-capture",
        Arc::strong_count(&db) == 4 && first.child_count() == 1 && second.child_count() == 1,
        format!(
            "Arc<Db> strong count {} = caller + constructor closure + one per handler; the registry cannot look Db up",
            Arc::strong_count(&db)
        ),
    );
    drop((first, second));

    let exe = std::env::current_exe().expect("current_exe");
    let output = Command::new(exe).arg("--cycle").output().expect("run child process");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let code = output.status.code().map(|c| format!("{:#X}", c as u32)).unwrap_or_else(|| "none".to_string());
    report.check(
        "check6/cycle-overflows-stack",
        !output.status.success() && stderr.contains("overflowed its stack"),
        format!("A -> B -> A registrations, first create: exit code {code}, stderr {:?}", stderr.trim()),
    );

    report.compile(&CompileCheck::new(
        "check6/parent-is-shared-ref",
        "check6_parent_is_shared_ref.rs",
        &["error[E0596]: cannot borrow `router.routes` as mutable, as it is behind a `&` reference"],
    ));
    report.compile(&CompileCheck::new("check6/child-borrows-parent", "check6_child_borrows_parent.rs", &["error: lifetime may not live long enough"]));
    report.compile(&CompileCheck::new(
        "check6/borrowed-dependency",
        "check6_borrowed_dependency.rs",
        &["error[E0373]: closure may outlive the current function, but it borrows `db.name`"],
    ));
    report.compile(&CompileCheck::new("check6/parent-with-lifetime", "check6_parent_with_lifetime.rs", &["error[E0597]: `raw` does not live long enough"]));
    report.finish();
}
