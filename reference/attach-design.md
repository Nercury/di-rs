# Single-parent attach: the design in the crate, as built and verified

The crate (`src/lib.rs`) holds step 1 of the new core: a mod attached to one parent. The design is the lean-erased skeleton with mod state lent by its owner through hooks kept in the registry; [`attach-candidates.md`](attach-candidates.md) records the four candidates it came from. It was first built and verified as a research build, [`research/attach`](../research/attach), and then moved into the crate with four decisions by the owner applied. This page records what was measured and verified on both, and what the probes for the later problems showed. Registration through plugin types and fallible and async constructors came later; [`registration-signature.md`](registration-signature.md) covers them. The guarantees, the list of what is not checked, and the per-role rules are in the crate docs.

As of: 2026-11-28, Rust stable 1.100.0, x86_64-pc-windows-msvc. The verifiers' probes are in [`research/attach-judging`](../research/attach-judging): `final-*` against the research build, `crate-*` against the crate.

## The design in one screen

```rust
// base crate: plain data, two marker events, behaviour that emits them
pub struct Window { pub title: String, pub size: (u32, u32), pub theme: Theme }
pub enum Resized {}
impl di::EventMut for Resized { type Parent = Window; type Args<'a> = ResizedArgs; }
pub enum Render {}
impl di::Event for Render { type Parent = Window; type Args<'a> = RenderArgs<'a>; }

pub fn open_window(cx: di::Cx<'_>, title: &str) -> di::Scope<Window> { cx.create(Window::new(title)) }
impl WindowOps for di::Scope<Window> {
    fn resize(&mut self, cx: di::Cx<'_>, width: u32, height: u32) {
        self.size = (width, height);
        cx.emit_mut::<Resized>(self, &mut ResizedArgs { width, height });
    }
}

// a mod crate: a plugin type
pub struct LoggerPlugin { pub sink: Option<Log> }
impl di::Plugin for LoggerPlugin {
    fn register(self, builder: &mut di::Builder) {
        let sink = self.sink;
        builder
        .attach(move |_, _: &mut Window| Logger::new(sink.clone()))
        .on_mut::<Resized>(|_, _, logger, _| logger.resizes += 1)
        .on::<Render>(|_, _, logger, render| { let _ = write!(render.out, " resizes={}", logger.resizes); });
    }
}

// the main crate
let mut builder = di::Builder::new();
builder.add(mod_logger::LoggerPlugin { sink: None });
let registry = builder.build();              // locked: Registry has no registering method
let cx = registry.cx();                      // Copy: (&Registry, depth)
let mut window = open_window(cx, "main");    // di::Scope<Window>
window.resize(cx, 1024, 768);
let resizes = di::Scope::child::<Logger>(&window).map(|logger| logger.resizes);
```

- `Builder` takes registrations; `build()` consumes it and returns an immutable `Registry` with no interior mutability. The app shares the registry as a plain value: by reference, in an `Rc` or `Arc`, or leaked.
- `attach` registers a constructor `Fn(Cx, &mut P) -> C`. Returning `()` makes a pure patch with nothing stored. Any other value rides along, one value of a type per parent type.
- Hooks are registered on the handle `attach` returns. A shared event (`Event`, `on`, `cx.emit`) lends `&P, &C`; an exclusive event (`EventMut`, `on_mut`, `cx.emit_mut`) lends `&mut P, &mut C`. Both get `&mut Args`, which may borrow.
- `Scope<P>` owns the parent and its values, holds no pointer to the registry, and dereferences to `P`. Children drop before the parent, newest first.

Four decisions by the owner shaped the crate beyond the research build:

- **Registered constructors and hooks are `Send + Sync`.** `Registry`, `Cx` and `Builder` are then `Send + Sync`, so one locked registry serves every thread, each with its own scopes. A registered closure cannot capture an `Rc`. Parent types, the values mods build and event arguments stay unrestricted, and a scope stays bound to its thread.
- **A scope has no methods of its own**, following the standard library's rule for types that dereference. Dispatch is on the context (`cx.emit::<E>(&scope, ..)`), and the scope's own operations are associated functions (`Scope::child(&scope)`, `Scope::child_mut`, `Scope::child_count`, `Scope::parts`, `Scope::into_parent`). A parent with methods of those names gets every one of them through `scope.method()`.
- **The use-time cost below is accepted.** There is no second dispatch path.
- **Mod crates name `di::Builder` and base crates name `di::Cx`.** Traits in their place were compared and deferred.

## Measured cost

Counts and sizes are exact. Ratios are high confidence. Absolute nanoseconds are medium confidence: the machine was never idle.

| | Combined design | By hand |
|---|---|---|
| Window with no mods, create + drop | 0 allocations, 12.4 ns | 9.7 ns for the bare window |
| Theme only (a pure patch) | 0 allocations, 17.7 ns | |
| Logger only | 1 allocation (32 B), 37.9 ns | |
| Status bar + clock | 4 allocations (197 B), 107.9 ns | |
| All four mods | 5 allocations (229 B), 132.1 ns | 2 allocations (101 B), 59.5 ns |
| Ratio, all four mods | 2.2 | 1 |
| Scope bytes over the parent | +16, rounded up to the alignment (a scope of a `u8` takes 24 bytes) | |
| Registering the four mods | 14 allocations, 1064 B (1128 B in the crate, which also keeps the constructor's type for the duplicate report) | |
| One emit with 0 / 1 / 3 hooks | 0.8 / 5.5 / 11.2 ns | |
| One resize + one render | +16 ns over hand-written (median of 43 runs: +16.5) | |
| A child by type | 1.2 ns | |

- **Create cost** is the hand-written floor plus one allocation per riding value. At 2.2 times the floor it equals embedded-slot, the cheapest runtime candidate, and beats components (2.6–2.8) and lean-erased (4.9).
- **Use-time cost** is about 2.5 ns per emit that has hooks plus about 3 ns per hook. Measured side by side in one program, it equals attach-components within the harness's 1.7 ns (+16.5 against +15.3 ns), although this build does one emit and one hook fewer. It is about 2.7 times embedded-slot's contract trait (+5.8 ns). The earlier "+23 ns" recorded for components was taken on a busy core; under those conditions this build measured +21 to +23 ns as well.
- **Why use time is structural.** The emit finds its hooks through the registry because the scope holds no pointer (3.2 ns against 1.6 ns for a pointer in the scope). The child sits in a chain because value and link share one allocation. Each hook costs two indirect calls, the second for the checked downcast of its erased child. No verifier found a small change that lowers it.
- **At scale** (10,000 children on one parent): creation and drop stay linear and the drop does not recurse. A lookup of the last child takes 0.13 ms, and an emit that runs a hook of every mod costs 28 ns per hook.
- The fixes changed code only at registration; no timing moved.

A measurement caveat that outlived the fix round: the build's `layouts` tool claims to relink the program at other addresses, but on cargo 1.100 its builds have identical code. `-C link-arg=/FUNCTIONPADMIN:<bytes>` does move every function. The comparison above held with every function moved.

## Verified behaviour

All 19 scenario checks pass in debug and release, and the three verifier suites pass against the fixed build (138 audit probes, 205 evolution tests, 25 + 23 + 7 must-not-compile fixtures).

- A constructor panic drops the children built so far, newest first, then the parent. 1,000 failed creates leak nothing and the registry stays usable.
- A child's destructor panic keeps the order for the remaining children, through `drop` and through `into_parent`.
- A hook that panics mid-dispatch leaves the scope usable.
- Registering after `build()` does not compile. A hook for an event of another parent type does not compile (E0271). The wrong event kind is E0277 with the other method named.
- A second value of the same type for one parent type panics at registration and names both call sites. A mod registered for `Scope<X>` panics at registration. `max_depth(0)` panics at the call.
- Closures need two type annotations in total: the parent type on `attach` and the event on `on::<E>`. Borrowing arguments, hooks on nested scopes and hooks without a value all infer.
- No `unsafe` outside the measurement crate.

## Limits found

- **"A stateful mod is a plain struct" holds for state changed in exclusive events.** State changed inside a shared event's hook needs a `Cell`, because that hook gets `&`. The two extra mods of the author test took 78 lines with 0 `Rc`, 0 `Weak` and 6 `Cell`; with rendering as an exclusive event they took 77 lines and no `Cell`. Core's choice of event kind therefore binds every mod, and changing it later breaks every hook.
- **Behaviour that mods join lives on the scope.** A bare `Window` has no `render`, a field written through `DerefMut` or `parts()` emits nothing, and core cannot implement a foreign trait such as `Display` for `Scope<Window>`.
- **The context is the only link between a scope and its registry.** It is one more argument on every behaviour call in the app, and no burden in mod code (9 of 12 constructors and hooks ignore it). It is a real burden where a signature is fixed by others (`Display`, `Drop`) and in `'static` callbacks. With two registries, the wrong `cx` silently runs the other registry's hooks when the children line up.
- **di never hands a hook the scope.** A hook gets the parent, its own value and the event's arguments. It reaches the scope, and through it a sibling mod's value, only where something lends it: the arguments of a shared event, or a handle to the scope that the parent, the child or the app keeps. Otherwise mods of one parent cooperate through the parent's fields or an event's arguments.
- **Registration is not idempotent and nothing checks the list.** A forgotten registration, a mod for a type nothing creates through the registry, a hook for an event nobody emits, and a pure patch registered twice are all accepted silently. A crate cannot run the registration of a crate it builds on.
- **A nested parent has two names.** Its mods register for `T`, but it rides as `Scope<T>`, so `child::<T>()` is `None` while `child::<Scope<T>>()` is the value.
- **In the research build, `Scope`'s own methods hide same-named methods of the parent** behind `Deref`. The crate has none. What can still answer before the parent there is a method of a trait the scope implements, where that trait is imported (`Debug::fmt`, `Deref::deref`), and through `&Scope`, `scope.clone()` copies the reference.
- **Depth.** `max_depth` counts creates and emits along one context. It does not bound scopes nested by a loop, and a constructor that asks the registry for a fresh context restarts the count. Nested creates use about twice the parent's size in stack per level in release and six times in debug, so 8 KB parents overflow a 1 MiB stack before the default limit of 64.
- **Size.** The library is about 630 code lines in the crate, more than double any candidate.

Two small defects remain in the research build after its fix round: the duplicate-registration message gives the wrong diagnosis in two cases when registration functions are `#[track_caller]`, and the `layouts` tool's claim above. The crate tells duplicates apart by the constructor's type instead, and does not carry the measurement tools.

## From research build to crate

An auditor compared the crate with the research build in one session, a reviewer used the crate from its docs alone, a fix round followed, and a confirmation checked the fixes.

- **Behaviour is unchanged.** Of the 69 attack probes run against both, 65 give the same verdict and detail; the 3 that differ are the two intended changes (the duplicate report, the registration bytes) and a bisection that moved by 0.2%. The crate's own 113 probes per profile found no defect.
- **Cost is unchanged.** Allocations and bytes per create are identical in every row. All 37 timing rows overlap within 0.3 ns. Of 105 functions compared by name, 92 have identical machine code, among them every create, emit, lookup and drop path; the 9 that differ are all registration.
- **The decisions hold.** `Registry`, `Cx` and `Builder` are `Send + Sync`; a scope, a `Box`, `Option` or `Mutex` of one, and `Children` are neither. All five registering calls reject a closure that captures an `Rc` or a `Cell`, with an error that names the type, the captured variable and the bound. Eight threads share one registry by reference, through an `Arc` and from a static, with children that hold an `Rc`. The library contains no atomic instruction and no interior mutability.
- **From the docs alone,** the reviewer wrote a base crate, three mod crates (one nesting a parent that a third crate mods) and an app sharing the registry between two threads; all five compiled at the first attempt.
- **The fix rounds changed documentation, packaging and tests,** not behaviour: statements about what a hook can reach, stack figures per build profile, how to go on after a caught panic (`AssertUnwindSafe`), the `Send + Sync` remedy in the registering functions' docs, `Debug` for `Attached` and `Children`, and an include list so that a package ships 18 files of the crate and nothing else.
- **Tests in the crate:** 99 on stable and nightly, in debug and release: 7 unit, 33 behaviour, 5 islands, 23 must-not-compile (22 control-paired fixtures in a crate of their own, checked by running `cargo check` with one feature each), 2 package, 4 panics, 10 registration, 1 scale, 8 scenario, 2 stack and 4 doc tests. The stack test holds its measurements to the bounds the docs state for any build, and passes under six non-default profiles.

Not run by any verifier: a 32-bit target and a non-Windows target. The crate type-checks for x86_64-unknown-linux-gnu. The stack figures in the docs are stated for x86-64 Windows.

## What the probes for later problems showed

Each was compiled against a patched copy of the research build's library, with the unchanged scenario crates building against it wherever possible. Every problem probed was additive to the library; none needed a redesign of the scope, the chain or the dispatch.

| Problem | Patch to the library | What broke |
|---|---|---|
| Islands: one locked registry shared by threads, scopes stay on their thread (now in the crate) | 10 lines: `Send + Sync` on what the registry stores | Registered closures that capture an `Rc`: 3 of the 4 scenario mod crates |
| Nested islands: a mod on the main thread owns a worker thread with its own scopes | none | Nothing; the app has to hand the registry over itself, and `max_depth` does not span islands |
| Moving a whole scope to another thread | 13 lines if children are `Send` for everybody; +280/−108 as a mode with a default | Children that hold an `Rc`; as a mode, crates written for the default do not serve other modes |
| A join as two mods plus a weak index | none | A self-join is rejected by the one-value rule; dead cells accumulate |
| A join through an arena with a pair table | none in the library; +36/−17 in the arena for an undo callback | Without the callback, stale entries |
| Fallible and async constructors | +194/−68 | Nothing for infallible sync users; an app with errors cannot use step-1 crates |
| Async hooks | +75 | Nothing |
| A nested scope created by the registry (`attach_scope`) | +29 | Nothing |
| Keys: the app disables or replaces a mod | +201/−34 | Nothing; a pure patch needs a key published by its crate |
| Dependencies other than the parent | +27/−6 | Nothing |

- **Islands cost nothing measurable.** Create + drop of a parent with one child took 38.4 ns on one thread and 39.8 ns on eight with one shared registry, against 38.3 and 39.6 ns with a private registry per thread. A single-threaded user pays the bound and nothing else: no atomics, no bytes, no time. The bound forbids registered closures from capturing thread-bound state such as an `Rc`; it puts no bound on the values a mod builds.
- **A join needs nothing new in the library.** The clean form attaches a collection child to each parent type at registration, with hooks, and the arena's constructor writes into it. Late-added values, hooks for them, and removal are not needed. One product value written by hooks of both parents still needs a shared cell, since state lent by its owner has one owner.
- **What is not additive sits at the crate boundary.** `di::Cx` and `di::Builder` are named in every base-crate behaviour method and every registration function, and each parameter the registry gains changes them: 13 lines across the five scenario crates per added parameter, 8 of them in core. A registration trait plus a context trait (105 lines, built outside the library) made one set of crates serve an app with errors and one without, for 19 changed lines once. The two parameters were tested separately, not together.
- **A hook can fail** through its event's `&mut` arguments. The library has no short circuit, and a hook cannot pass on the error of a create.
