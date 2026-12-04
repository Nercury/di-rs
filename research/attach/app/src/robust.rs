//! The checks r1 to r7 and x1: what the judges broke in the four candidate designs, and what a
//! mod author can get wrong.

use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use di::{Builder, Cx, Scope};
use editor_core::{Log, Render, Window, WindowOps, open_window};
use mod_statusbar::StatusBar;

use crate::checks::{Kid, Noisy, full_registry};
use crate::probes::STACK;
use crate::support::{Outcome, cargo, caught, ensure, probe, profile, run, sources};

/// Reports its drop and then panics.
struct Bomb(#[allow(dead_code)] Noisy);

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("the third child panicked while it was dropped");
    }
}

struct Guarded(#[allow(dead_code)] Noisy);

pub fn r1_destructor_panic() -> Outcome {
    let log = Log::new();
    let made = Rc::new(Cell::new(0));
    let mut builder = Builder::new();
    let noisy = |name| {
        let (log, made) = (log.clone(), made.clone());
        move || Noisy::new(name, &log, &made)
    };
    let (first, second, third, fourth) = (noisy("first"), noisy("second"), noisy("third"), noisy("fourth"));
    builder.attach(move |_, _: &mut Guarded| Kid::<1>(first()));
    builder.attach(move |_, _: &mut Guarded| Kid::<2>(second()));
    builder.attach(move |_, _: &mut Guarded| Bomb(third()));
    builder.attach(move |_, _: &mut Guarded| Kid::<4>(fourth()));
    let registry = builder.build();
    let cx = registry.cx();
    let expected = ["fourth dropped", "third dropped", "second dropped", "first dropped", "parent dropped"];

    let scope = cx.create(Guarded(Noisy::new("parent", &log, &made)));
    let message = match caught(|| drop(scope)) {
        Ok(()) => return Err("the drop returned although a destructor panicked".to_string()),
        Err(caught) => caught.message,
    };
    let through_drop = log.take();
    ensure(through_drop == expected, format!("through drop the order is {through_drop:?}"))?;

    let scope = cx.create(Guarded(Noisy::new("parent", &log, &made)));
    ensure(caught(|| scope.into_parent()).is_err(), "into_parent returned although a destructor panicked")?;
    let through_into_parent = log.take();
    ensure(through_into_parent == expected, format!("through into_parent the order is {through_into_parent:?}"))?;
    ensure(made.get() == 10, format!("{} values were made, 10 dropped", made.get()))?;
    Ok(vec![
        format!("the third of four children panics in its Drop (`{message}`)"),
        format!("through `drop(scope)`: {through_drop:?}"),
        format!("through `scope.into_parent()`: {through_into_parent:?}; the parent is dropped by the unwind"),
        "10 values made, 10 dropped. A second destructor that panics during that unwind aborts the process, as it"
            .to_string(),
        "  does anywhere in Rust".to_string(),
    ])
}

/// One line of the scale probe.
struct Scale {
    count: usize,
    children: usize,
    stack: usize,
    registered: f64,
    created: f64,
    /// One emit of an event that only the last child hooks.
    emitted: f64,
    /// One emit of an event that every child hooks.
    census: f64,
    /// One `Scope::child` for the type of the last child.
    lookup: f64,
    dropped: f64,
}

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split_whitespace().find_map(|field| field.strip_prefix(name)?.strip_prefix('='))
}

fn number(line: &str, name: &str) -> Result<f64, String> {
    let text = field(line, name).ok_or_else(|| format!("`{line}` has no `{name}`"))?;
    text.parse().map_err(|_| format!("`{name}` in `{line}` is not a number"))
}

pub fn r2_scale() -> Outcome {
    // The probe is a binary of its own, built on demand: 10,000 child types take a while to
    // compile (see app/src/bin/scale.rs).
    eprintln!("r2: building and running the scale probe (10,000 child types) ...");
    let mut command = cargo();
    command.args(["run", "--offline", "--quiet", "-p", "app", "--bin", "scale", "--features", "scale"]);
    if profile() == "release" {
        command.arg("--release");
    }
    let scale = run(&mut command)?;
    ensure(
        scale.success,
        format!("the probe ended with {}: {}", scale.status, scale.stderr.lines().last().unwrap_or_default()),
    )?;
    let mut rows = Vec::new();
    for line in scale.stdout.lines().filter(|line| line.starts_with("SCALE ")) {
        rows.push(Scale {
            count: number(line, "count")? as usize,
            children: number(line, "children")? as usize,
            stack: number(line, "stack_bytes")? as usize,
            registered: number(line, "registered_ns")?,
            created: number(line, "created_ns")?,
            emitted: number(line, "emitted_ns")?,
            census: number(line, "census_ns")?,
            lookup: number(line, "lookup_ns")?,
            dropped: number(line, "dropped_ns")?,
        });
    }
    ensure(rows.len() == 4 && rows[3].count == 10_000, "the probe did not report four counts up to 10,000")?;
    let mut evidence = vec![format!(
        "{profile}, `cargo run -p app --bin scale --features scale`, on a thread with a {} KiB stack; the fastest of \
         five, in ns per child:",
        rows[0].stack / 1024,
        profile = profile()
    )];
    for row in &rows {
        ensure(row.children == row.count, format!("{} children for {} mods", row.children, row.count))?;
        let per = |total: f64| total / row.count as f64;
        evidence.push(format!(
            "  {:>5} children: register {:>6.1}, create {:>6.1}, drop {:>6.1}; an emit to the hook of the last child \
             {:>5.2}, to a hook of every child {:>5.1}; `child` for the last child {:>5.1}",
            row.count,
            per(row.registered),
            per(row.created),
            per(row.dropped),
            per(row.emitted),
            per(row.census),
            per(row.lookup)
        ));
    }
    // Linear: eight times the children may take at most three times as long per child. Code that
    // is quadratic takes eight times as long per child.
    let (small, large) = (&rows[0], &rows[rows.len() - 1]);
    for (what, small_total, large_total) in [
        ("registering", small.registered, large.registered),
        ("creating", small.created, large.created),
        ("dropping", small.dropped, large.dropped),
        ("emitting to the last child", small.emitted, large.emitted),
        ("emitting to every child", small.census, large.census),
        ("looking up the last child", small.lookup, large.lookup),
    ] {
        let growth = (large_total / large.count as f64) / (small_total / small.count as f64);
        ensure(
            growth < 3.0,
            format!(
                "{what} takes {growth:.1} times as long per child with {} children as with {}",
                large.count, small.count
            ),
        )?;
    }
    evidence.push(format!(
        "per child the times stay within a factor of three from {} to {} children: registering, creating, dropping, \
         emitting and looking up are linear",
        small.count, large.count
    ));
    let per_large = |total: f64| total / large.count as f64;
    evidence.push(format!(
        "what linear means at this size: the walk of an emit takes {:.1} ns per child it passes, but a hook of each of \
         {} different mods takes {:.0} ns, and `child` for the last child {:.0} ns per child it passes, {:.2} ms in all:",
        per_large(large.emitted),
        large.count,
        per_large(large.census),
        per_large(large.lookup),
        large.lookup / 1e6
    ));
    evidence.push(
        "  every hook and every type test is an indirect call to another target. Fine for tens of children, not for \
         thousands with frequent emits or lookups"
            .to_string(),
    );
    evidence.push("the drop ran in a loop: with one stack frame per child it would not fit this stack".to_string());
    Ok(evidence)
}

thread_local! {
    /// Whether the fixture crate compiles in its control forms; the reason if it does not.
    static CONTROL: OnceCell<Result<String, String>> = const { OnceCell::new() };
}

/// Type-checks the fixture crate with one feature, or with none for the control forms.
fn check_fixtures(feature: Option<&str>) -> Result<(bool, String), String> {
    let mut command = cargo();
    command.args(["check", "--offline", "--quiet", "--color", "never", "-p", "fixtures"]);
    if let Some(feature) = feature {
        command.args(["--features", feature]);
    }
    let checked = run(&mut command)?;
    Ok((checked.success, checked.stderr))
}

/// The line that names the toolchain the fixtures are compiled with.
pub fn control() -> Result<String, String> {
    CONTROL.with(|control| {
        control
            .get_or_init(|| {
                let (compiled, output) = check_fixtures(None)?;
                ensure(compiled, format!("the fixtures do not compile in their control forms:\n{output}"))?;
                let version = run(cargo().args(["--version"]))?;
                Ok(format!(
                    "the control forms of all fixtures compile (`cargo check -p fixtures`, {})",
                    version.stdout.trim()
                ))
            })
            .clone()
    })
}

/// Requires that the fixture `name` is rejected with every code in `codes`, and appends the
/// compiler output to `evidence`. At most `quote` lines of it are shown.
pub fn rejected(name: &str, codes: &[&str], quote: usize, evidence: &mut Vec<String>) -> Result<(), String> {
    let (compiled, output) = check_fixtures(Some(name))?;
    ensure(!compiled, format!("the rejected form of fixtures/src/{name}.rs compiled"))?;
    for code in codes {
        ensure(output.contains(code), format!("fixtures/src/{name}.rs was rejected, but without `{code}`:\n{output}"))?;
    }
    evidence.push(format!("fixtures/src/{name}.rs with `--features {name}` is rejected:"));
    // The output ends with a pointer to `rustc --explain` and cargo's own summary line.
    let lines: Vec<&str> = output
        .lines()
        .filter(|line| !line.starts_with("For more information") && !line.starts_with("error: could not compile"))
        .filter(|line| !line.starts_with("Some errors have detailed explanations"))
        .collect();
    let lines = &lines[..lines.iter().rposition(|line| !line.trim().is_empty()).map_or(0, |last| last + 1)];
    for line in lines.iter().take(quote) {
        evidence.push(format!("  | {line}"));
    }
    if lines.len() > quote {
        evidence.push(format!("  | ... ({} more lines)", lines.len() - quote));
    }
    Ok(())
}

pub fn r3_lock() -> Outcome {
    let mut evidence = vec![control()?];
    rejected(
        "register_after_lock",
        &["error[E0599]", "no method named `attach` found for struct `Registry`"],
        40,
        &mut evidence,
    )?;
    rejected("builder_after_lock", &["error[E0382]", "borrow of moved value: `builder`"], 40, &mut evidence)?;
    evidence.push("`Registry` has no method that registers, and `build` consumed the builder".to_string());
    Ok(evidence)
}

pub fn r4_wrong_parent() -> Outcome {
    let mut evidence = vec![control()?];
    rejected(
        "wrong_parent_hook",
        &[
            "error[E0271]",
            "type mismatch resolving `<Render as Event>::Parent == Panel`",
            "expected `Panel`, found `Window`",
        ],
        40,
        &mut evidence,
    )?;
    rejected(
        "wrong_parent_emit",
        &["error[E0271]", "type mismatch resolving `<Blink as Event>::Parent == Panel`"],
        40,
        &mut evidence,
    )?;
    evidence.push(
        "how it reads: the error points at the event in `.on::<Render>` and says `expected Panel, found Window`, and the"
            .to_string(),
    );
    evidence.push(
        "  note shows the bound `E: Event<Parent = P>`. The author has to connect `Parent` with the type the mod is attached"
            .to_string(),
    );
    evidence.push("  to: the message does not say `Render is an event of Window`. Exact, not friendly".to_string());

    // The other way to name the wrong parent: the scope instead of the type inside it. A scope
    // dereferences to its parent, so the constructor compiles unchanged, and the mistake is
    // caught where the mod is registered.
    let scope_mod = caught(|| {
        let mut builder = Builder::new();
        builder.attach(|_, window: &mut Scope<Window>| window.title.len());
    });
    let scope_mod = match scope_mod {
        Ok(()) => return Err("a mod of `Scope<Window>` was accepted".to_string()),
        Err(caught) => caught,
    };
    ensure(
        scope_mod.message
            == "di: a mod of `di::Scope<editor_core::Window>` would never run: mods are registered for the type that \
                is passed to `Cx::create`, which is the parent type and not its scope"
            && scope_mod.raised_at.starts_with(&["app", "src", "robust.rs"].join(std::path::MAIN_SEPARATOR_STR)),
        format!("a mod of `Scope<Window>` panicked with `{}` at {}", scope_mod.message, scope_mod.raised_at),
    )?;
    // The same two names on the lookup side: a parent that a mod creates rides as its scope.
    let registry = full_registry(&Log::new());
    let window = open_window(registry.cx(), "w");
    ensure(
        window.child::<StatusBar>().is_none()
            && window.child::<Scope<StatusBar>>().is_some()
            && mod_statusbar::of(&window).is_some(),
        "the status bar is not found as `Scope<StatusBar>` alone",
    )?;
    evidence.push(format!(
        "a mod registered for the scope instead of the parent, `builder.attach(|_, window: &mut Scope<Window>| ..)`, \
         compiles and is rejected at {}:",
        scope_mod.raised_at
    ));
    evidence.push(format!("  `{}`", scope_mod.message));
    evidence.push(
        "the same two names in a lookup: `window.child::<StatusBar>()` is None and `window.child::<Scope<StatusBar>>()` \
         is the status bar,"
            .to_string(),
    );
    evidence.push("  which is why mod-statusbar exports `of(&window)`; that mix-up is not reported".to_string());
    Ok(evidence)
}

/// The annotated closure parameters in the mod crates, with the call they belong to.
fn annotations() -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for package in ["mod-theme", "mod-logger", "mod-statusbar", "mod-clock"] {
        for (path, text) in sources(package)? {
            for line in text.lines().filter(|line| !line.trim_start().starts_with("//")) {
                // The text between the bars of a closure on this line.
                let mut bars = line.match_indices('|').map(|(at, _)| at);
                let (Some(open), Some(close)) = (bars.next(), bars.next()) else { continue };
                let call = line[..open].trim().trim_start_matches("builder").trim_start_matches('.');
                let call = call.split('(').next().unwrap_or_default();
                for parameter in line[open + 1..close].split(',').map(str::trim).filter(|p| p.contains(':')) {
                    found.push(format!("{path}: `{parameter}` in `{call}`"));
                }
            }
        }
    }
    Ok(found)
}

pub fn r5_inference() -> Outcome {
    let mut evidence = vec![control()?];
    let annotations = annotations()?;
    for annotation in &annotations {
        ensure(
            annotation.contains(": &mut ") && annotation.ends_with("in `attach`"),
            format!("an annotation that is not the parent of an `attach`: {annotation}"),
        )?;
    }
    ensure(annotations.len() == 4, format!("expected one annotation per mod crate, found {annotations:?}"))?;
    evidence.push("every annotation on a closure parameter in the four mod crates:".to_string());
    evidence.extend(annotations.iter().map(|annotation| format!("  {annotation}")));
    // Every hook in the mod crates names its event as a type argument of the call.
    let mut hooks = 0;
    for package in ["mod-theme", "mod-logger", "mod-statusbar", "mod-clock"] {
        for (_, text) in sources(package)? {
            hooks += text.matches(".on::<").count() + text.matches(".on_mut::<").count();
        }
    }
    ensure(hooks == 3, format!("expected the three hooks of the scenario, found {hooks}"))?;
    for line in [
        "that is the one a mod author writes: the parent type, once, on the constructor (a function passed as",
        "  constructor states it in its signature). The scenario's three hooks name their event as a type argument,",
        "  `.on::<Render>(..)`, and take every parameter type from it, also arguments that borrow (`RenderArgs<'a>`).",
        "  Nothing else is annotated: no child type, no `Cx`, no lifetimes",
    ] {
        evidence.push(line.to_string());
    }
    rejected("missing_parent_annotation", &["error[E0282]", "type annotations needed"], 40, &mut evidence)?;
    evidence.push(
        "a hook takes its parameter types from the call it is written in. Kept in a variable first, it needs all four"
            .to_string(),
    );
    evidence.push(
        "  written out, `|_: Cx<'_>, _: &mut Window, count: &mut Count, _: &mut ResizedArgs| ..` (the control form of"
            .to_string(),
    );
    evidence.push("  this fixture, which compiles); without them:".to_string());
    rejected("hook_in_variable", &["error[E0282]", "type annotations needed"], 40, &mut evidence)?;
    Ok(evidence)
}

/// Renders through a shared reference.
fn show(window: &Scope<Window>, cx: Cx<'_>) -> String {
    window.render(cx)
}

pub fn r6_shared_and_exclusive() -> Outcome {
    let registry = full_registry(&Log::new());
    let cx = registry.cx();
    let mut window = open_window(cx, "w");
    window.resize(cx, 320, 200);
    // Two shared borrows at once: both render.
    let (one, two) = (&window, &window);
    let renders = (show(one, cx), show(two, cx));
    ensure(
        renders.0 == "w 320x200 dark resizes=1 status[clock]" && renders.0 == renders.1,
        format!("through shared references the window renders {renders:?}"),
    )?;
    let mut evidence = vec![
        format!("`render(&self, cx)` through two `&Scope<Window>` held at once: `{}`", renders.0),
        "`resize(&mut self, cx, ..)` was called through `&mut Scope<Window>`".to_string(),
        control()?,
    ];
    rejected("exclusive_through_shared", &["error[E0596]", "cannot borrow `*window` as mutable"], 40, &mut evidence)?;
    rejected("shared_hook_mutates", &["error[E0594]", "error[E0596]"], 40, &mut evidence)?;
    // The method of the other kind: `di` words the error and names the method to use.
    rejected(
        "wrong_event_kind",
        &[
            "error[E0277]: `Resized` is not a shared event",
            "register its hooks with `on_mut` and emit it with `emit_mut`",
            "error[E0277]: `Render` is not an exclusive event",
            "register its hooks with `on` and emit it with `emit`",
        ],
        10,
        &mut evidence,
    )?;
    evidence.push(
        "  the second error of that output is the mirror image: `Render` is not an exclusive event, with the note `if \
         `Render` implements `di::Event` it is a shared event: register its hooks with `on` and emit it with `emit``"
            .to_string(),
    );
    Ok(evidence)
}

/// One run of the nest probe: the size of the parent and the stack the whole nest took, or
/// `None` if the stack overflowed.
fn nest(form: &str, bytes: usize, depth: u32) -> Result<Option<(usize, usize)>, String> {
    let nested = probe(&["nest", form, &bytes.to_string(), &depth.to_string()])?;
    if nested.success {
        let line =
            nested.stdout.lines().find(|line| line.starts_with("NEST ")).ok_or("the nest probe printed no result")?;
        return Ok(Some((number(line, "parent_bytes")? as usize, number(line, "stack_used")? as usize)));
    }
    ensure(
        nested.stderr.contains("overflowed its stack"),
        format!("the nest probe ended with {} and without a stack overflow: {}", nested.status, nested.stderr.trim()),
    )?;
    Ok(None)
}

/// The size of the parent and the stack one more level of nesting takes: the difference between
/// a nest of 16 and one of 8, per level.
fn stack_per_level(form: &str, bytes: usize) -> Result<(usize, usize), String> {
    let (parent, shallow) = nest(form, bytes, 8)?.ok_or("eight nested creates overflow the stack")?;
    let (_, deep) = nest(form, bytes, 16)?.ok_or("sixteen nested creates overflow the stack")?;
    Ok((parent, (deep - shallow) / 8))
}

/// The greatest depth at which the nest probe survives, between 16 and `limit`.
fn deepest(form: &str, bytes: usize, limit: u32) -> Result<u32, String> {
    let (mut works, mut overflows) = (16, limit);
    if nest(form, bytes, limit)?.is_some() {
        return Ok(limit);
    }
    while overflows - works > 1 {
        let middle = works + (overflows - works) / 2;
        if nest(form, bytes, middle)?.is_some() { works = middle } else { overflows = middle }
    }
    Ok(works)
}

/// What the docs of `di::Builder::max_depth` state for one level of nesting in a profile: their
/// wording, and the same as a factor on the size of the parent and a number of bytes.
fn stated_bound() -> (&'static str, f64, f64) {
    if profile() == "release" {
        ("about 2 times the size of the parent plus 0.5 KiB", 2.1, 512.0)
    } else {
        ("up to 6 times the size of the parent plus 1.5 KiB", 6.1, 1536.0)
    }
}

pub fn r7_large_parents() -> Outcome {
    let (wording, stated_factor, stated_base) = stated_bound();
    let documented = sources("di")?.iter().any(|(_, text)| text.contains(wording));
    ensure(documented, format!("the docs of di do not state `{wording}`"))?;
    let mut evidence = vec![format!(
        "{}, on a thread with a {} KiB stack; a mod of the parent creates the same parent type again, `depth` times:",
        profile(),
        STACK / 1024
    )];
    for (form, what) in
        [("inline", "the mod returns the nested scope"), ("boxed", "the mod returns the nested scope in a Box")]
    {
        let small = stack_per_level(form, 64)?;
        let middle = stack_per_level(form, 1024)?;
        let large = stack_per_level(form, 8192)?;
        // Stack per level as a line through the smallest and the largest parent.
        let factor = (large.1 - small.1) as f64 / (large.0 - small.0) as f64;
        let base = small.1 as f64 - factor * small.0 as f64;
        let limit = deepest(form, 8192, 1024)?;
        // The parent size at which 64 levels, the default depth, fill the stack.
        let fits = ((STACK as f64 / 64.0 - base) / factor) as usize;
        evidence.push(format!(
            "  {what}: one level takes {} B of stack for a parent of {} B, {} B for {} B, {} B for {} B:",
            small.1, small.0, middle.1, middle.0, large.1, large.0
        ));
        // A nest of depth `n` is `n + 1` creates inside each other.
        evidence.push(format!(
            "    {factor:.2} times the parent plus {base:.0} B. With parents of {} B {} nested creates work and the \
             next one overflows the stack",
            large.0,
            limit + 1
        ));
        evidence.push(format!(
            "    the default max_depth of 64 is reached before this stack ends for parents up to about {fits} B"
        ));
        ensure(
            factor <= stated_factor && base <= stated_base,
            format!(
                "one level takes {factor:.2} times the parent plus {base:.0} B; the docs of Builder::max_depth state at \
                 most {stated_factor} times plus {stated_base} B for this profile"
            ),
        )?;
    }
    evidence.push(format!(
        "within what the docs of `di::Builder::max_depth` state for this profile, `{wording}` per level (checked as at \
         most {stated_factor} times plus {stated_base} B)"
    ));
    evidence.push(
        "the depth limit turns a cycle into a panic; it does not bound the stack, which also depends on the parent type"
            .to_string(),
    );

    // What the limit does not count at all: scopes that own each other without their creates
    // being nested.
    let wording = "not the depth of what a scope owns";
    let documented = sources("di")?.iter().any(|(_, text)| text.contains(wording));
    ensure(documented, format!("the docs of di do not state that the limit bounds `{wording}`"))?;
    let (mut works, mut overflows) = (64, 128);
    ensure(owned_levels_drop(works)?, format!("{works} scopes that own each other overflow the stack when dropped"))?;
    while owned_levels_drop(overflows)? {
        works = overflows;
        overflows *= 2;
        ensure(overflows <= 1 << 24, "sixteen million scopes that own each other were dropped without an overflow")?;
    }
    while overflows - works > 1 {
        let middle = works + (overflows - works) / 2;
        if owned_levels_drop(middle)? { works = middle } else { overflows = middle }
    }
    evidence.push(format!(
        "scopes that own each other, built by a loop in which every create returns before the next one starts (a \
         child of each scope holds the scope before it; `max_depth(1)` never fires): {works} levels are dropped on \
         this stack,"
    ));
    evidence.push(format!(
        "  one more overflows it: the drop of a scope recurses once per level of scopes it owns, {} B of stack each. \
         The docs of di say that the limit bounds nested creates and emits, `{wording}`",
        STACK / works as usize
    ));
    Ok(evidence)
}

/// Whether `levels` scopes that own each other, built one after the other, can be dropped on the
/// stack of the probe thread.
fn owned_levels_drop(levels: u32) -> Result<bool, String> {
    let owned = probe(&["own", &levels.to_string()])?;
    if owned.success {
        return Ok(true);
    }
    ensure(
        owned.stdout.contains("built") && owned.stderr.contains("overflowed its stack"),
        format!(
            "the probe of {levels} owned scopes ended with {} and without a stack overflow in its drop: {}",
            owned.status,
            owned.stderr.trim()
        ),
    )?;
    Ok(false)
}

/// What `non_exhaustive` arguments do not prevent: a mod of `Window` that keeps a second window
/// and, in its `Render` hook, emits `Render` on that one with the arguments it was lent. Returns
/// the rendering of a window with that mod and the logger.
fn render_with_lent_arguments() -> String {
    let mut builder = Builder::new();
    mod_logger::register(&mut builder, None);
    // A window titled `mirror` gets no mirror of its own, which ends the recursion.
    builder
        .attach(|cx, window: &mut Window| (window.title != "mirror").then(|| open_window(cx, "mirror")))
        .on::<Render>(|cx, _, mirror, render| {
            if let Some(mirror) = mirror {
                render.out.push_str(" mirror[");
                mirror.emit::<Render>(cx, render);
                render.out.push(']');
            }
        });
    let registry = builder.build();
    let cx = registry.cx();
    open_window(cx, "w").render(cx)
}

pub fn x1_further_rejections() -> Outcome {
    let mut evidence = vec![control()?];
    rejected("foreign_emit", &["error[E0639]", "cannot create non-exhaustive struct"], 40, &mut evidence)?;
    let lent = render_with_lent_arguments();
    ensure(
        lent == "w 800x600 light resizes=0 mirror[ resizes=0]",
        format!("a hook that emits `Render` on another window with the arguments it was lent renders `{lent}`"),
    )?;
    evidence.push(
        "what that does not prevent: a hook of `Render` can pass the arguments it was lent on to the scope of another"
            .to_string(),
    );
    evidence.push(format!(
        "  window, which runs that window's hooks without core's own part (no title, no size): `{lent}`"
    ));
    rejected("child_borrows_parent", &["lifetime may not live long enough"], 40, &mut evidence)?;
    rejected("borrowed_parent", &["error[E0521]", "must outlive `'static`"], 40, &mut evidence)?;
    rejected("scope_is_not_send", &["error[E0277]", "cannot be sent between threads safely"], 6, &mut evidence)?;
    // A lint, not an error: the fixture denies it so that the compiler output can be quoted.
    rejected(
        "stray_semicolon",
        &["unused `di::Scope` that must be used", "a scope that is not kept drops its parent and its children at once"],
        40,
        &mut evidence,
    )?;
    Ok(evidence)
}
