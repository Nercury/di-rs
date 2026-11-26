//! Check 1: the edition-2024 port of the 2015 PoC compiles on stable with zero `unsafe` (the package is
//! built with `unsafe_code = "forbid"`), and prints what the verbatim 2015 code prints. The verbatim
//! code is also compiled in edition 2024 (rejected: bare trait objects) and edition 2015 (compiles,
//! runs), which shows that the `dyn` keywords are the only change needed.

use std::sync::Mutex;

use poc2015::harness::{Build, CompileCheck, Report};
use poc2015::original::{Dependencies, WithAll};

/// The `main` of the PoC from the issue, unchanged.
fn poc_main() {
    let mut deps = Dependencies::new();

    deps.on_one(|_, parent: &i32| println!("hello {:?}", parent));
    deps.on_one(|deps, _: &i32| true.with_all(deps));
    deps.on_one(|deps, _: &i32| false.with_all(deps));
    deps.on_one(|_, parent: &bool| println!("bool {:?}!", parent));

    5.with_all(&deps);
}

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The same registrations, writing to `LOG` instead of stdout so the output can be compared.
fn poc_main_logged() -> Vec<String> {
    let mut deps = Dependencies::new();

    deps.on_one(|_, parent: &i32| LOG.lock().unwrap().push(format!("hello {:?}", parent)));
    deps.on_one(|deps, _: &i32| true.with_all(deps));
    deps.on_one(|deps, _: &i32| false.with_all(deps));
    deps.on_one(|_, parent: &bool| LOG.lock().unwrap().push(format!("bool {:?}!", parent)));

    5.with_all(&deps);
    std::mem::take(&mut *LOG.lock().unwrap())
}

const EXPECTED: [&str; 3] = ["hello 5", "bool true!", "bool false!"];

fn main() {
    let mut report = Report::default();

    println!("--- stdout of the ported PoC main:");
    poc_main();
    println!("---");
    let log = poc_main_logged();
    report.check("check1/port-output", log == EXPECTED, format!("constructors ran in registration order, recursing into bool scopes: {log:?}"));

    let verbatim_stdout = report.compile(&CompileCheck {
        id: "check1/verbatim-2015-code",
        fixture: "check1_verbatim_2015.rs",
        crate_type: "bin",
        rejected: Build { toolchain: None, args: &["--edition", "2024"] },
        control: Build { toolchain: None, args: &["--edition", "2015"] },
        expect: &["error[E0782]: expected a type, found a trait"],
        run_control: true,
    });
    let verbatim: Vec<&str> = verbatim_stdout.lines().collect();
    report.check("check1/same-output-as-verbatim-2015", verbatim == EXPECTED, format!("verbatim edition-2015 binary printed {verbatim:?}"));

    report.finish();
}
