//! The main crate of the editor scenario for the `attach` research build (see the `di` crate
//! docs for the design).
//!
//! It is the only crate that names every mod: it runs each mod crate's `register` function in
//! the order theme, logger, statusbar, clock, locks the registry, opens the window `main` at
//! 800x600, renders, resizes to 1024x768 and to 640x480, renders again and drops the window.
//! Then it prints one line per check, `PASS <id> <name>` or `FAIL <id> <name>: <why>`, each
//! followed by indented evidence, and exits with status 1 if any check failed.
//!
//! - c1 to c11 are the checks every candidate design of step 1 had to pass (`checks`).
//! - r1 to r7 are what the judges broke in the candidates or asked of this build: a destructor
//!   that panics, 10,000 children, the lock, a hook for the wrong parent, inference, shared and
//!   exclusive events, large parents (`robust`). x1 holds further uses the compiler rejects.
//!
//! Several checks also hold the edge of what they guarantee: where a plain struct stops
//! being enough for a mod's state (c3), a depth limit of zero (c8), a registration that ran twice
//! against two registrations (c11), what a lookup and a hook of every child cost at 10,000
//! children (r2), a mod of the scope instead of the parent (r4), a hook kept in a variable (r5),
//! the method of the wrong kind of event (r6), scopes that own each other to a depth no limit
//! counts (r7), and what arguments that only core can construct do not prevent (x1).
//!
//! Commands, from the workspace root:
//!
//! - `cargo +stable run -p app`: the scenario and all checks, in the debug profile.
//! - `cargo +stable run --release -p app`: the same in the release profile. r2 and r7 measure
//!   the profile they run in.
//!
//! The checks start other processes: `cargo tree` for c1; `cargo run -p app --bin scale
//! --features scale` for r2, a probe with 10,000 child types and as many hooks whose first build
//! takes about a minute in the debug profile and four to five in the release profile; `cargo
//! check -p fixtures` with one feature at a time for the uses that must not compile (c3, r3 to
//! r6, x1), whose compiler output they print; and this program itself as `app --probe ..` for
//! what may end in a stack overflow (c8, r7; see `probes`). Under `cargo run` they use the cargo
//! that built the program; started directly, `cargo +stable`.
//!
//! The checks count allocations with the counting allocator in the library of the `measure`
//! crate. That library is what holds the build's `unsafe` code; this crate takes it without the
//! feature that gives the measurement binaries their dependencies on the scenario crates.

#![forbid(unsafe_code)]

mod checks;
mod probes;
mod robust;
mod support;

use std::process::ExitCode;

use measure::alloc::Counting;

use support::{Outcome, caught};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|first| first == "--probe") {
        return probes::run(&args[1..]);
    }

    let scenario = checks::run_scenario();
    println!("{}", scenario.first_render);
    println!("{}", scenario.second_render);
    for line in &scenario.log {
        println!("{line}");
    }
    println!();

    type Check<'a> = (&'a str, &'a str, Box<dyn Fn() -> Outcome + 'a>);
    let checks: Vec<Check<'_>> = vec![
        ("c1", "decoupling", Box::new(checks::c1_decoupling)),
        ("c2", "patch", Box::new(checks::c2_patch)),
        ("c3", "live state", Box::new(|| checks::c3_live_state(&scenario))),
        ("c4", "nested", Box::new(|| checks::c4_nested(&scenario))),
        ("c5", "dying", Box::new(|| checks::c5_dying(&scenario))),
        ("c6", "unused costs nothing", Box::new(checks::c6_unused_costs_nothing)),
        ("c7", "constructor panic", Box::new(checks::c7_constructor_panic)),
        ("c8", "re-entrancy", Box::new(checks::c8_reentrancy)),
        ("c9", "access", Box::new(checks::c9_access)),
        ("c10", concat!("no un", "safe"), Box::new(checks::c10_forbidden)),
        ("c11", "order", Box::new(checks::c11_order)),
        ("r1", "destructor panic", Box::new(robust::r1_destructor_panic)),
        ("r2", "scale", Box::new(robust::r2_scale)),
        ("r3", "lock", Box::new(robust::r3_lock)),
        ("r4", "wrong parent", Box::new(robust::r4_wrong_parent)),
        ("r5", "inference", Box::new(robust::r5_inference)),
        ("r6", "shared and exclusive", Box::new(robust::r6_shared_and_exclusive)),
        ("r7", "large parents", Box::new(robust::r7_large_parents)),
        ("x1", "further rejections", Box::new(robust::x1_further_rejections)),
    ];
    let mut failures = 0;
    for (id, name, check) in checks {
        // A check that panics is a failed check, not the end of the run.
        let outcome =
            caught(check).unwrap_or_else(|caught| Err(format!("panicked at {}: {}", caught.raised_at, caught.message)));
        match outcome {
            Ok(evidence) => {
                println!("PASS {id} {name}");
                for line in evidence {
                    println!("    {line}");
                }
            }
            Err(why) => {
                failures += 1;
                println!("FAIL {id} {name}: {why}");
            }
        }
    }
    if failures == 0 {
        ExitCode::SUCCESS
    } else {
        println!("{failures} check(s) failed");
        ExitCode::FAILURE
    }
}
