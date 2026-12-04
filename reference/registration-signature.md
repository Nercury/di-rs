# The registration signature: what was tried and measured

Every mod crate copies the registration signature and every base crate names `di::Cx`, so a later feature that changes them changes every crate. [`research/registration-signature`](../research/registration-signature) compiled four candidate shapes against the editor scenario and added, in turn, a fallible mod, an async mod, a mod that two other crates depend on, and an app that disables a mod. This page records what changed and what it cost. The owner chose H1 with the plugin form (candidate C); the last section records how it landed in the crate.

As of: 2026-11-30, Rust stable 1.100 and nightly 1.102. 62 tests and 11 control-paired must-not-compile fixtures pass on both toolchains; no candidate uses `unsafe`. Reproduce with `bash tools/run-all.sh`; `tools/changes.py --show` prints every changed line.

## The candidates

| | What a mod crate writes | Added to the library |
|---|---|---|
| A | `pub fn register(builder: &mut di::Builder, ..)`, called by the app | (the crate as it is) |
| H1 | as A | Fallible and async constructors as additive methods: `try_attach` / `cx.try_create`, `attach_async` / `cx.create_async`, an `AsyncMod` trait for a single mod, and one erased `di::Error`. `Builder`, `Registry` and `Cx` get no type parameter. +358/−12 code lines |
| B | as A, and the app (or a dependent crate) runs it through `builder.include(mod_x::register)` | H1 plus identity for registration functions: `include`, `include_with`, `require`, `disable`. +187/−11 |
| C | `pub struct XPlugin { .. }` with `impl di::Plugin for XPlugin { fn register(self, b: &mut Builder) }`; the app writes `builder.add(XPlugin { .. })` | H1 plus `Plugin`, `add`, `require`, `disable`, `replace`. About +200/−11 |

## Lines changed per added feature (code lines)

| | A fallible mod | An async mod | Two crates depend on one mod | The app disables a mod |
|---|---|---|---|---|
| A | app +1, new crate. Not real fallibility: the child holds a `Result` and the window opens anyway | app +1, new crate. The constructor blocks the thread | app +1. The app must list the shared dependency; a dependent that registers it panics on the second run; forgetting it is silent | app −1 |
| B | core +3 (a new `try_open_window`), app +3/−2, new crate; the other four mods 0 | core +3 (`open_window_async`), app +4/−2; others 0 | the two dependents +1 each (`include`), app 0 | app +1 |
| C | as B | as B; the async mod in the trait form is 11 lines longer than as a closure | as B | app +1 |

- No existing signature changed in any crate under B or C. The core changes are new behaviour functions that the feature itself needs. For comparison, a type parameter on `Builder` cost 13 changed lines across the five scenario crates per parameter (reference/attach-design.md).
- C costs about 20 lines once, on 217: a struct and an impl per mod crate, and the app's calls become `add`.
- One cascade remains under H1: if the fallible or async mod is on a nested parent, the crate that creates that parent with `cx.create` panics, and has to switch to `try_attach` plus `try_create` (2 lines). A registration in which the registry creates the nested parent (`attach_scope`, measured earlier at +29 lines) removes it.

## Costs of H1

Counts and sizes are exact; timings are low confidence (the machine was busy).

- Success path: the editor's create allocates the same in A and H1 (4 blocks, 160 bytes), 133–137 ns against 137–151 ns. A fallible mod that succeeds allocates the same as an infallible one.
- Failure path: one extra allocation of 40 bytes; the user's error sits inside the boxed failure.
- Sizes: `di::Error` is 16 bytes. `Result<Scope<P>, di::Error>` is the size of the scope when the parent has a spare bit pattern for the niche (a `String` or `bool` field, as `Window` has), and 8 bytes larger otherwise (a scope of 24 bytes gives 32).
- Async: one boxed future per async mod (72–80 bytes). `create_async` with no async mods costs 179–257 ns against about 140 for `create`, so both are kept.
- Registration of the editor's four mods: the same 6 allocations, 744 bytes instead of 584.
- `cx.create` on a type that has a fallible or async mod panics before any mod runs, at the `create` call site, naming the mod and the method to use instead. `build()` cannot see who calls `create`; an opt-in `builder.infallible::<P>()` moves the check to the lock and lists every offending type.
- Typed errors are reachable through `downcast_ref` and `is` (which look through nested `di::Error`s), plus `parent()`, `child()`, `site()` and `registered_by()`. There is no owned downcast and no exhaustive `match`.

## What identity buys, and B against C

Both B and C did all of this with the same line counts: idempotent registration (a registration without configuration runs once however often it is included; one with configuration panics on its second run and names both places), `require` checked at `build()`, `disable` (disabling after the registration ran panics), and readable names in every report (`mod_palette::register`, `mod_palette::PalettePlugin`).

| | B (function items) | C (plugin types) |
|---|---|---|
| Boilerplate | none | a struct and an impl per mod crate |
| Identity always present | no: a direct call bypasses it, and mixing a direct call with `include` of the same function panics; `disable` does not reach a direct call | yes: `add` is the only natural path |
| Configuration | function arguments | named fields, a natural key for a later config step and for `replace` with another type; `pub` fields make adding one a breaking change unless the struct is `#[non_exhaustive]` with a constructor |
| Growing later | a function signature cannot grow | the trait can gain defaulted items (declared requirements, a config section) without touching mod crates |
| `#[track_caller]` diagnostics | lost for included functions (the location reported is inside `core`) | not needed: the type names the plugin |
| Generic or runtime-chosen | — | one plugin per type parameter works; boxed closures chosen at runtime share one type, so the second `add` panics and they must be called directly |
| A blanket `impl Plugin for` closures | — | works on stable, but on nightly 1.102 replaces the custom "is not a plugin" message with a projection mismatch; it should not ship |

The trait form of a single async mod fits C naturally (the plugin type is its own `AsyncMod` and reads its fields without captures). An `AsyncFn` closure cannot be erased into a `Send` boxed future, while a trait method returning `impl Future + Send` can (confirmed on stable and nightly), but today nothing needs a `Send` create future, since a scope is `!Send`.

## Messages for the main mistakes (H1, C)

- `cx.create` on a type with a fallible mod: "di: `Cx::create` cannot create `Window`: the mod that attaches `Connection` registered at mod-db/src/lib.rs:46:14 by `mod_db::DbPlugin` may fail or is async; create `Window` with `Cx::try_create`, or `Cx::create_async` if one of them is async".
- A failed create, displayed: "creating `Window`: the mod that attaches `mod_db::Connection` registered at … by `mod_db::DbPlugin` failed: cannot connect to `file:///nowhere`"; nested failures chain the same way.
- `build()` reports one sorted list ("`mod_palette::PalettePlugin` is required at … by `NeedsPalette`, but it never ran"; "… is disabled at …, but nothing tried to run it").
- Still silent: `attach(|_, _| async { .. })` attaches the future itself as the child.
- An async closure passed to `attach` gives a poor E0308 ("one type is more general than the other … no two async blocks … have the same type").

## In the crate

The crate now has H1 and the plugin form, keeping its earlier rules (registered closures are `Send + Sync`; `Scope` has only associated functions). Its crate docs have the guarantees and the API; what this page adds is how it was checked.

- **Attribution.** `attach` and the other registering methods stay public: a plugin's `register` calls them, and so can the app for its own mods. Places registered inside `Builder::add` are reported as "file:line:col by `the::Plugin`" in panics, in `build()` reports and in `Error::registered_by`; places outside a plugin carry the location alone. Calling `XPlugin.register(&mut builder)` directly leaves no record, so a later `add` runs it again and the duplicate-child panic says so.
- **A child that is a `Result` or a future is rejected at compile time** on stable 1.100, without `unsafe` and without breaking inference of ordinary closures. `attach`, `try_attach` (for the `Ok` type), `attach_async`, `try_attach_async` and `attach_async_mod` require the child type to implement `Child<K>` for an inferred `K`. A plain type matches one impl, while a `Result` or a `Future` matches two, so inference fails with an error that names `NotAFutureOrResult`; for E0283 a note names `ResultNeedsTryAttach` or `FutureNeedsAttachAsync`. An `async` block gives E0282 without the note.
  - Caught: any child that is literally a `Result` (including `io::Result`); any type that implements `Future` (async blocks, `async fn` futures, `Pin<Box<dyn Future>>`, third-party futures such as a task handle); an async closure passed to `attach`.
  - Missed: a `Result` or future inside another type (`Option<Result<..>>`, a struct field); `Box<dyn Future>` without `Unpin`, which is not itself a `Future`; a child type that is a type parameter of a generic forwarding function.
  - Cost: a child that is a `Result` or future on purpose (an abort-on-drop task handle) needs a wrapper type; an explicit turbofish needs one more `_`.
- **Allocations** (counting allocator, the scenario of `examples/editor.rs`): a create allocates the same as before the change, 6 blocks and 209 bytes with the title, also through `try_create` and with mods registered by a plugin. A failing create allocates one block of 56 bytes plus the user's error. Registering the scenario's mods directly takes 11 blocks and 1392 bytes (1104 before); the real editor with four plugins takes 17 blocks and 2452 bytes. Timings showed no consistent difference on a busy machine.
- **Tests:** 153 on stable and nightly, among them 35 must-not-compile fixtures (13 new) and new test files for fallible and async constructors (17) and for plugins (18).
- **The four framework examples** were ported to plugin types and still pass their tests. Changes beyond the port:
  - Bevy: the per-level script that stored `Result<Script, String>` as its child now uses `try_attach` and `Cx::try_create`. A level whose data does not parse is now reported and skipped instead of played without its script. Bevy's own plugins take the `*Plugin` names, so the `di` plugin types there are named `*Mods`.
  - clap: the `problems` list on the base type is gone; the config constructors use `try_attach` with `?` and `run` uses `Cx::try_create`. Only the first config error is reported now, where the workaround reported all of them; nothing in `di` collects several failures. `DeployPlugin` adds `ScratchPlugin` itself, and adding `JsonPlugin` twice is now harmless.
  - axum and egui: plugin types only; neither stored a `Result` or future child. axum still connects to its database before registration, because `AccountsPlugin` needs the database handle when it is added.
