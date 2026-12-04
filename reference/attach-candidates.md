# Single-parent attach: four candidate designs compared

Step 1 of the new core is one problem: a value (a "mod") that is created because its single parent is created, may patch the parent while being created, rides along with it and dies with it. Single-threaded, sync, infallible. Four designs were built on one shared scenario, measured the same way, and judged from three angles. This page records what was measured and what the judges concluded.

As of: 2026-11-26/27, Rust stable 1.100.0, x86_64-pc-windows-msvc. The four builds are in `research/attach-*`. The judges' harnesses and probes are in [`research/attach-judging`](../research/attach-judging) (`audit`, `author`, `evolution`).

## The scenario

A core crate defines `Window`. Four mod crates depend on core, never the reverse: a patch-only theme mod; a stateful logger whose live resize count must show in the window's render; a status bar that is itself created through the registry; and a clock that mods the status bar (a mod of a mod). The app runs each crate's registration, opens a window, resizes it twice, renders and drops it. Every build passes the same checks: decoupling, patching, live state, nesting, drop order, panic safety, re-entrancy, no `unsafe`.

## The four designs

| Build | Idea | What an app holds |
|---|---|---|
| [`attach-lean-erased`](../research/attach-lean-erased) | A runtime registry keyed by `TypeId`. A scope owns the parent and its type-erased children. The lineage of the 2015 proof of concept, tuned for the least cost. | `Scope<Window>` |
| [`attach-components`](../research/attach-components) | A runtime registry. Children are components of the scope, reachable by type. Behaviour is dispatched through the scope to hooks kept in the registry. | `Scope<Window>` |
| [`attach-embedded-slot`](../research/attach-embedded-slot) | The parent type embeds a slot that holds its mods. Core declares a contract trait that mods implement. No wrapper type. | `Window` |
| [`attach-static`](../research/attach-static) | Composition at compile time: the registry's type is the list of mods, and children are stored inline. No runtime registry. | `Scope<Window, (children..)>` |

## What separates them: how a mod's state reaches the parent's behaviour

The logger has to count resizes and show the count when the window renders. In three designs the owner of both values lends them to the mod's code, so the mod is a plain struct. In lean-erased, as built, the mod pushes closures into hook lists inside the parent, and the count has to be shared between those closures and the riding value.

Lean-erased, state shared out of the scope:

```rust
builder.attach(move |_, window: &mut Window| {
    let resizes = Rc::new(Cell::new(0));
    let counted = resizes.clone();
    window.on_resize(move |_, _| counted.set(counted.get() + 1));
    let shown = resizes.clone();
    window.on_render(move |out| { let _ = write!(out, "resizes={}", shown.get()); });
    Logger { resizes, sink: sink.clone() }
});
```

Components, state lent by the scope:

```rust
registry
    .attach(move |_, _: &mut Window| Logger::new(sink.clone()))
    .on(|_, logger, _: &mut Resized| logger.resizes += 1)
    .on(|_, logger, render: &mut Render| { let _ = write!(render.out, " resizes={}", logger.resizes); });
```

Consequences the judges measured or provoked on the shared-state form:
- 6 allocations per window for the logger alone, against 1 (components, embedded-slot) or 0 (static).
- "Dies with the parent" depends on every mod author using `Weak` in hooks; a strong `Rc` in a hook lets the value outlive the window's own `Drop`, and nothing reports it.
- Hooks stay in the parent after the mods' values are gone.
- A scope that has to move to another thread would need `Arc`, atomics and `Send` hook lists in the base crate.

The author judge also showed that the lean-erased library itself does not force this: on the unchanged library, behaviour invoked on the scope can find a plain-struct mod by type (`research/attach-judging/author/attach-lean-erased/misuse/src/bin/state_by_type.rs`). The `Rc` comes from keeping behaviour on the bare parent, not from the registry.

## Cost and soundness (auditor)

Allocation counts, bytes and sizes are exact and agree between the auditor's harness and each builder's. Ratios between builds are stable within 5% over three passes. Absolute nanoseconds are medium confidence: the machine was shared, and the uniform rows below were taken on a busy-sibling core, about 1.4 times slower for allocating code than an idle core.

| | lean-erased | components | embedded-slot | static |
|---|---|---|---|---|
| Allocations / bytes per create+drop, window with no mods (m0) or theme only (m1) | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Logger only (m2) | 6 / 200 | 1 / 16 | 1 / 32 | 0 / 0 |
| Status bar + clock (m3) | 7 / 293 | 4 / 181 | 4 / 197 | 2 / 101 |
| All four mods (m4) | 12 / 429 | 6 / 229 | 5 / 229 | 2 / 101 |
| The same behaviour written by hand | 2 / 101 | 2 / 101 | 2 / 101 | 2 / 101 |
| m4 time against hand-written, uniform harness | 4.9x (+369 ns) | 2.8x (+161 ns) | 2.2x (+115 ns) | 1.01x (+1 ns) |
| A parent nobody mods: extra time against the bare value | +4.9 ns | +4.2 ns | +5.6 ns | 0 |
| Patch-only mod: extra time | +3.3 ns | +8.1 ns | +4.1 ns | 0 |
| Handle bytes over the parent | +16 (and `Window` carries 48 B of hook lists) | +32 | +16, inside the type | 0 |
| One resize: hand-written → with mods | 1.76 → 3.01 ns | 0.64 → 8.65 ns | 0.64 → 5.34 ns | 0.64 → 0.64 ns |
| Resize + render: extra over hand-written | +6 ns | +23 ns | +8 ns | +4 ns (noise) |
| Registering the four mods: allocations / bytes | 10 / 776 | 18 / 1284 | 8 / 476 | 0 / 0 |
| `di` crate code lines | 205 | 246 | 284 | 278 |
| Dependencies, `unsafe` | none, 0 | none, 0 | none, 0 | none (`no_std`), 0 |

One rule explains every create row: cost = the hand-written floor + extra allocations × one allocator round trip (20–24 ns on an idle core) + a few nanoseconds.

The use-time rows were taken on a busy-sibling core and read high. In a later quiet session with one harness, resize + render cost +15 ns over hand-written on components and +5.8 ns on embedded-slot ([attach-design.md](attach-design.md)).

What broke under attack:

| | lean-erased | components | embedded-slot | static |
|---|---|---|---|---|
| Panic in a constructor | correct | correct | correct | correct |
| A child's destructor panics | order kept | **order broken** | order kept | order kept |
| 10,000 children on one parent | fine (1.7 ms create) | fine (2.8 ms) | create is quadratic (64 ms); **drop overflows the stack** | not buildable; 512 mods overflow the stack in debug |
| Registering while a scope exists | **impossible by type** | panics, or is silently accepted for a type that had no mods yet | silently accepted | a new registry value |
| Constructor cycle | clean panic at a configurable depth; a constructor that bypasses its context overflows the stack | clean panic at 64 | clean panic at 128 | does not compile, even when it would end |
| Nested creates of 8 KB parents | overflow before 40 levels | before 20 (debug) | before 80 | not expressible |
| The same mod registered twice | rejected by closure type, which also rejects registration loops | a patch runs twice; a component type twice is rejected | rejected by closure type, same false rejections | attached twice |

Auditor's ranking on cost and soundness: static, embedded-slot, lean-erased, components. Lean-erased was "the only runtime build that passed every panic and scale probe" and had the most reliable report. Its cost is structural to its state model, not to its registry.

Timings taken through `cargo run` on this machine were unreliable for allocating code (the same binary gave 288 and 595 ns). Start the built exe directly, pin it, and bracket each run with a calibration.

## The mod author's seat (author judge)

The judge wrote the same two extra mods against each build (a stateful mod of `Window` that is itself a parent, and a mod of that mod) and provoked the obvious mistakes with 69 fixtures.

| | lean-erased | components | embedded-slot | static |
|---|---|---|---|---|
| The two extra mods, code lines | 102 | 72 | 101 | 115 |
| `Rc` / `Weak` / `Cell` occurrences in them | 6 / 4 / 6 | 0 / 0 / 0 | 0 / 0 / 6 | 0 / 0 / 6 |
| What core writes for mods | ~27 lines: two hook lists and their loops | ~30 lines: two event structs, a trait on `Scope<Window>`; `Window` untouched | ~53 lines: slot field, contract trait, macro, view struct; two rules kept by hand | ~65 lines: hook trait, forwarding impls, generic creation functions |
| Behaviour is invoked on | `Window` | `Scope<Window>` (render needs `&mut`) | `Window` | `Scope<Window, K>` |
| A parent type not designed for mods | any `'static` type | any `'static` type; a third crate can add a patch point | needs a wrapper chosen by the creator | needs a declaration and a generic creator |
| Making a mod's value moddable | one `create` call, but in practice `Rc<Scope<V>>` that the holder cannot mutate | one `create` call | embed a slot, implement two traits, declare a contract | declare a parent, bound a generic, add a newtype |
| A forgotten registration or a mod for the wrong type | silent | silent | partly a compile error with the fix named | compile error with custom text |
| Scores: fit / mod author / core burden / app / model / errors (of 10) | 6 / 4 / 7 / 7 / 8 / 4 | 8 / 9 / 8 / 5 / 7 / 3 | 7 / 6 / 4 / 9 / 7 / 6 | 5 / 5 / 2 / 3 / 3 / 7 |

Ranking: components, embedded-slot, lean-erased, static. The first two are close.

Pitfalls that stayed silent, per build:
- **lean-erased:** a strong `Rc` in a hook; a lookup under the wrong stored type; a zero-sized child that is not stored; hooks that keep running after `into_parent`.
- **components:** a hook for an event nobody emits; a field written through `DerefMut` past the hooks; events that cannot borrow; one component per type per parent.
- **embedded-slot:** a parent with its own `Drop` impl runs before its mods unless it clears the slot by hand; a `&self` contract method forces `Cell` into mods.
- **static:** a leaf mod registered twice is attached twice; a mod of X that creates an X cannot be written.

## The next problems (evolution judge)

Each extension was compiled and run against a copy of the candidate's real library with the unchanged scenario crates.

| | lean-erased | components | embedded-slot | static |
|---|---|---|---|---|
| The scenario's logger when scopes must move between threads | rewritten with `Arc<AtomicU32>`; core's hook lists need `Send` | unchanged plain struct | unchanged; core's contract must say `Send` | unchanged |
| Registry shared, scopes stay on their thread ("islands") | free, mods unchanged | needs a mode that was not built | free | free |
| Create+drop on 1 thread → 8 threads | 37–41 → 70–72 ns | 52–67 → 212–399 ns (an `Arc` to the plan in every scope) | not measured | not measured |
| Fallible constructors: change to the library | +132/−39 lines incl. async; scenario unchanged | +77/−39; the plan had to be split | +109/−33 incl. async | +166/−5 incl. async |
| Async constructors | one boxed future per async mod | not built | built; core needs a twin of `open_window` | one unboxed future, no allocation |
| App disables or replaces a mod | +76/−14 lines; mods must publish a key | +50/−2; patches have no key | +41/−10; all patches of a type go together | +114 lines of type-level code |
| Hardest corner | state shared by `Rc` between hooks in the parent and the child | a pointer to the plan in every scope | the base crate decides contract, `Send` and every creation flavour | no recursion, order only by list position, duplicates as inference errors |

Findings that hold for every design:
- **Several parents is mostly independent of the step-1 choice.** Two routes ran on all four. As two ordinary mods sharing a weak index and a pair cell, it needs nothing new in the library, but the older parent no longer drops in reverse construction order and dead cells accumulate. As an arena with a pair table and `get_disjoint_mut` (crate `space`, 160 lines, no `Rc`, `RefCell` or `unsafe`), the constructor gets `&mut` to both parents, the order is right and nothing is left behind; the price is handles and explicit removal.
- **Every parameter added to a runtime registry lands in every mod crate's registration signature.** An app whose constructors may fail cannot use mods written as `fn register(&mut Builder)`. A registration trait with the error as an associated type compiled on a toy registry.
- **An `async` closure cannot be erased into a `Send` boxed future on stable 1.100.** A mod written as a trait impl returning `impl Future + Send` can.

Ranking: components, lean-erased, static, embedded-slot. The first two are one point apart and complementary.

## What the three judges agreed on

No candidate should be taken as built. All three recommended the same combination:

- **Lean-erased's skeleton.** A builder that locks into an immutable registry by type; per-create data passed by value in a context; no pointer from scope to registry and no interior mutability in the registry; a typed table per parent type; one allocation per stored value; a drop loop that keeps the order when a destructor panics.
- **State lent by the owner**, not shared through `Rc` and hook lists in the parent. Two forms were verified: hooks kept in the registry that receive the parent, the mod's own value and the event (components), and a contract trait declared by core (embedded-slot). The contract is cheaper at use time (+8 ns against +23 ns per resize + render) and checked at compile time, but the base crate then decides what can ride, what is `Send`, and every creation flavour. The registry-side hooks leave the parent type untouched and let any crate add a patch point.
- **Static composition as the measured floor** and an optional path where the set of mods is fixed at compile time, not as the core.

None of the judges built that combination. It was built and verified afterwards in [`research/attach`](../research/attach); [attach-design.md](attach-design.md) has its results.
