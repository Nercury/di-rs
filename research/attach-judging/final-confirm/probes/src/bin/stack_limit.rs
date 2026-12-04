//! The `limit` part of ../final-audit/probes/src/bin/stack.rs, adapted to the fixed build.
//!
//! The original calls `Builder::max_depth(0)` to show that every create of a modded type then
//! panics. The fixed build refuses that call where it is made, so the original stops there and
//! its lines `limit-c`, `limit-d` and `limit-e` never print. This copy catches the refusal,
//! reports it as `limit-c`, and goes on with the two lines that follow unchanged.
//!
//! `cargo +stable run -p confirm-probes --bin stack_limit` (and with `--release`)

#[path = "../../../../audit/common/probe_common.rs"]
mod pc;

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;

use di::{Builder, Event, Registry};
use pc::*;

const C: &str = "attach";
const STACK: usize = 1024 * 1024;

struct Folder {
    depth: u32,
    #[allow(dead_code)]
    note: Noisy,
}

/// As in the original, except that the limit is set inside `caught`: a refused limit is
/// returned as the panic message.
fn folders(limit: Option<u32>, log: &Log) -> Result<Registry, String> {
    let mut b = Builder::new();
    if let Some(limit) = limit {
        caught(|| b.max_depth(limit))?;
    }
    b.attach({
        let log = log.clone();
        move |cx, folder: &mut Folder| {
            (folder.depth > 0).then(|| cx.create(Folder { depth: folder.depth - 1, note: Noisy::new("folder", &log) }))
        }
    });
    Ok(b.build())
}

/// A chain in which creates and emits alternate: a hook creates a scope whose constructor emits.
struct Ring {
    left: u32,
}
struct Bell;
enum Chime {}
impl Event for Chime {
    type Parent = Ring;
    type Args<'a> = u32;
}

struct Tower {
    left: u32,
}
enum Climb {}
impl Event for Climb {
    type Parent = Tower;
    type Args<'a> = u32;
}

fn limit() {
    let log = new_log();
    let before = live();
    // default limit 64: 64 creates inside each other work, the 65th panics
    let r = folders(None, &log).expect("no limit is set");
    let fits = caught(|| r.cx().create(Folder { depth: 63, note: Noisy::new("folder", &log) }).child_count());
    let made_fit = take(&log).len();
    let too_deep = caught(|| r.cx().create(Folder { depth: 64, note: Noisy::new("folder", &log) }).child_count());
    let made_deep = take(&log).len();
    let message = too_deep.clone().err().unwrap_or_default();
    let ok = fits == Ok(1)
        && made_fit == 64
        && made_deep == 65
        && live() == before
        && message.starts_with("di: creating `stack_limit::Folder` inside 64 nested creates");
    report(
        C,
        "limit-a default-64",
        if ok { "OK" } else { "DEFECT" },
        format!(
            "a nest of 64 folders: {fits:?} ({made_fit} made and dropped); of 65: {made_deep} made and dropped, live {}, panic {message:?}",
            live() - before
        ),
    );

    // the registry after the panic
    let again = caught(|| r.cx().create(Folder { depth: 10, note: Noisy::new("folder", &log) }).child_count());
    take(&log);
    report(
        C,
        "limit-b registry-usable-after-the-depth-panic",
        if again == Ok(1) { "OK" } else { "DEFECT" },
        format!("{again:?}"),
    );

    // max_depth(0): was accepted and made every create of a type with mods panic; now refused
    let zero = folders(Some(0), &log);
    let refused = zero
        .as_ref()
        .err()
        .is_some_and(|message| message.starts_with("di: Builder::max_depth(0) would make every create"));
    report(
        C,
        "limit-c max_depth(0)",
        if refused { "FIXED" } else { "DEFECT" },
        format!("refused where it is set: {:?}", zero.err().unwrap_or_default()),
    );
    let one = folders(Some(1), &log).expect("a limit of one level is accepted");
    let flat = caught(|| one.cx().create(Folder { depth: 0, note: Noisy::new("folder", &log) }).child_count());
    let two = caught(|| one.cx().create(Folder { depth: 1, note: Noisy::new("folder", &log) }).child_count());
    take(&log);
    report(
        C,
        "limit-d max_depth(1)",
        "NOTE",
        format!(
            "one create: {flat:?}; a create inside a create: {:?}",
            two.map_err(|m| m.chars().take(60).collect::<String>())
        ),
    );

    // creates and emits both count: how many scopes exist when the default limit is reached
    let rings = Rc::new(Cell::new(0u32));
    let mut b = Builder::new();
    b.attach({
        let rings = rings.clone();
        move |cx, ring: &mut Ring| {
            rings.set(rings.get() + 1);
            if ring.left > 0 {
                // a constructor that emits on a scope it creates: the hook creates the next ring
                let inner = cx.create(Tower { left: ring.left });
                let mut heard = 0;
                inner.emit::<Climb>(cx, &mut heard);
            }
            Bell
        }
    })
    .on::<Chime>(|_, _, _, heard| *heard += 1);
    b.attach(|_, _: &mut Tower| Bell).on::<Climb>(|cx, tower, _, heard| {
        *heard += 1;
        let ring = cx.create(Ring { left: tower.left - 1 });
        let mut chimes = 0;
        ring.emit::<Chime>(cx, &mut chimes);
    });
    let r = b.build();
    let deep_enough = caught(|| r.cx().create(Ring { left: 31 }).child_count());
    let made_31 = rings.replace(0);
    let too_much = caught(|| r.cx().create(Ring { left: 40 }).child_count());
    let made_40 = rings.replace(0);
    report(
        C,
        "limit-e emits-count-toward-max_depth",
        "NOTE",
        format!(
            "rings nested through a constructor that emits and a hook that creates: 32 rings {deep_enough:?} ({made_31} made); 41 rings: {made_40} made, then {:?}",
            too_much.err().unwrap_or_default().chars().take(110).collect::<String>()
        ),
    );
}

fn main() -> ExitCode {
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(limit).expect("the probe thread starts");
    if thread.join().is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
