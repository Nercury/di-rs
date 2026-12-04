# Use cases: di in four frameworks

Where `di` 0.3 solves a real problem inside popular frameworks, where plain framework code is as good or better, and what blocked each example. Each example is a Cargo workspace of its own under `examples/`, with a base crate that knows none of its features, several feature crates, an app, and in-process tests. clap and egui also carry a plain version of the same features for comparison.

As of: 2026-11-30, Rust stable 1.100, `di` 0.3.0 (the crate at the repository root) as it was before the registration signature changed; the examples have since been ported to plugin types ([registration-signature.md](registration-signature.md) has what changed in each). axum 0.8.9 with tokio 1.54; Bevy 0.20.1 (`bevy_app` and `bevy_ecs`, headless, multi-threaded executor); egui and eframe 0.37.0; clap 4.6.10.

| Example | What it is | Tests |
|---|---|---|
| [`examples/axum`](../examples/axum) | An accounts service: `App` (built once) and `Op` (one unit of work per request) in the base crate; db, auth, audit, telemetry and accounts as features | 7, through `oneshot` |
| [`examples/bevy`](../examples/bevy) | A turn-based dungeon: levels, item definitions and creature sheets in the base crate; weapons, status effects, achievements and a third-party "community" mod | 16, driving App updates; 3 must-not-compile doctests |
| [`examples/egui`](../examples/egui) | A tabbed text editor: `Workbench` and `Document`; word count, autosave, find, theme, text tools and a detach-to-window plugin; a trait-based baseline | 20, headless through synthetic `RawInput` |
| [`examples/clap`](../examples/clap) | A deployment CLI: `Cli` (the command tree) and `Invocation` (one run); deploy, scratch dir, dry-run, telemetry and JSON output features; a plain version | 14 + 5 for the plain version |

## Where di helped

The same shape came out of all four: **a unit of work or a document-like value defined by a base crate, extended by optional feature crates with per-instance state and hooks.** The axum `Op`, the clap `Invocation`, the egui `Document`, and the Bevy `ItemDef` and `Level` are all this shape. In each, a feature's state is a plain struct handed to its hooks by `&mut`, created with the instance and dropped with it, and the base crate and the code that creates the instance stay unaware of which features are registered. The axum test builds a core with only one feature and it still works.

Strengths that were real in at least two examples:

- **Any crate can declare an event on a base type** and any other crate can hook it, with no plumbing through the main crate. clap's `feat-deploy` declares `Deployed` on `Invocation` and another crate hooks it; the plain version had to pass listeners in from main and change the handler type. In egui's trait baseline only the base crate can add a hook.
- **Typed access to another feature's state from the holder**, by type, with no downcast loop (`Scope::child_mut::<Scratch>`).
- **Teardown order.** Children drop newest first, also when a command panics (clap). In Bevy, an `Exiting` event gets the whole `World` while entities still exist, then Bevy despawns, then the scope drops its children in order; Bevy itself despawns parents first and orders observers arbitrarily.
- **Ordered, synchronous adjustment inside a host.** In Bevy, every mod adjusts a hit in registration order inside an ordinary parallel system. The agent found no Bevy mechanism that gives an ordered synchronous "let every mod adjust this value": `world.trigger` needs exclusive access, `commands.trigger` is deferred, and observers of one event have no documented order.
- **Per-instance state that is not `Send`** (a script runtime holding an `Rc`, per level). Bevy can hold `!Send` data only as one singleton per type per World.
- **One plugin registering at several levels** (egui autosave on both `Workbench` and `Document`), and mods of mods (Bevy, egui).

## Where plain framework code is as good or better

| Use | Verdict | Evidence |
|---|---|---|
| Assembling routers, middleware, subcommands, flags, menus | Equal; plain is more explicit | axum: `Router::merge` in main has one line per feature either way. clap: a `di` patch is a `Vec<fn(&mut Cli)>` with extra steps. egui: a trait method does the same. |
| App-wide singletons (theme, settings, a pool) | Plain is simpler | A field, axum `State`, an egui plugin, or a parameter of `register` |
| Stateless extension lists (formatters, rules) | Plain is simpler | A name-to-function map (clap), a resource `Vec` of callbacks (Bevy) |
| Per-entity state in Bevy | Bevy is better | A required component is one line, parallel, queryable and removed automatically |
| A small app with a fixed set of plugins | Equal | egui's trait-plus-factory baseline is about as long (67 code lines for two plugins) and needs no `Send + Sync` |
| Setup that is mostly fallible IO or config | Plain is better | clap: `begin() -> Result` with `?` against a `problems` list on the base type that nothing forces anyone to check |
| Code size overall | Equal | clap: 691 code lines with `di`, 686 without. egui: the base crate's events take 70 code lines against 6 for a trait, the plugins about the same. |

## Gaps, by how many examples hit them

| Gap | axum | Bevy | egui | clap | Plan step |
|---|---|---|---|---|---|
| A hook cannot reach another scope's or a sibling's state: a sibling mod's child, the app-level child from a per-request mod, a level's child from a creature, the workbench setting from a document hook | yes | yes | yes | yes | Dependencies other than the parent; axum suggests scopes created inside another scope's lifetime |
| A scope cannot cross threads: held across `.await` in a handler (needs `Send`); a Bevy component or resource and an egui deferred viewport (need `Send + Sync`) | yes | yes | yes | yes | Cross-thread use, moving a scope; Bevy and egui need `Send + Sync` when the children are, not only `Send` |
| A fallible constructor compiles and stores `Err` as the child; `?` in a constructor is an error (Bevy's code stored such a child; the others probed it or worked around it) | yes | yes | yes | yes | Done since: `try_attach`, `Cx::try_create`, and a compile-time rejection of `Result` children ([registration-signature.md](registration-signature.md)) |
| Pure patches have no identity, order is registration order only, one contribution cannot be disabled or replaced | yes | yes | yes | yes | Partly done since: plugin types make adding a plugin twice harmless and let the app `disable` or `replace` a whole plugin; order and single contributions remain for Extension points |
| A child's `Drop` gets no parent and no context, so teardown needs an explicit event that the host must remember to emit (and a panic skips) | yes | | yes | yes | None; a new item |
| A hook cannot emit on its own parent (a plugin that changes the document cannot notify the others; a command handler cannot emit) | | | yes | yes | None; a new item (follow-up emits, or a scope handle) |
| An async constructor compiles and stores a future that never runs | yes | | | yes | Done since: `attach_async`, `Cx::create_async`, and a compile-time rejection of future children |
| `Send + Sync` on registered closures bites single-threaded apps (an `Rc` sink had to become `Arc<Mutex>`) | | | yes | yes | Cross-thread use: the bound decided in step 1 |
| An owned registry handle is missing: a `Cx` cannot reach `'static` handlers or observers, and a `Cx` borrowed from the World blocks lending the World | yes | yes | | | Cross-thread use, "a registry handle" |
| The `!Send` error names `di`'s private `Node` and `Chain` instead of saying a scope stays on its thread | | yes | yes | | None; a new small item |
| A child for some instances only becomes an `Option` child that allocates for `None` | | yes | | yes | None; a new small item (a constructor returning `None` stores nothing) |
| A missing required feature is found only at run time | | | | yes | Done since: `Builder::require`, checked at `build()` |
| `Fn` constructors cannot move a one-off resource made at registration into the single app | yes | | | | None; a new item |
| A layer added in a constructor wraps only routes merged before it, so the base crate needs a post-create phase event | yes | | | | Extension points (before/after) |
| Lending a host handle in event arguments (`Commands`, `Query`) needs a reborrow and `'static` spelled out | | yes | | | None; document the pattern |
| A child cannot be held across an emit (needs a clone) | | | | yes | None |
| Field borrows through `DerefMut` are not disjoint | | | yes | | Inherent; document it |

Costs measured on the way: in axum, running each request's unit of work on a pinned single-threaded pool (the workaround for `!Send` scopes) cost 12.4–14.2 µs per request against 0.75–1.24 µs creating the scope inline (release, sequential requests, no concurrency measured).

## Where a scope lives in each host

| Host | Where the scope lived | Consequence |
|---|---|---|
| axum | Inside a closure run on a `tokio_util::task::LocalPoolHandle` thread (`spawn_pinned`) | A thread hop per request |
| Bevy | A `NonSend` resource, or taken out onto the stack of an exclusive system that lends `&mut World` to hooks | Every system touching it runs on the main thread or exclusively; the `Registry` itself fits as an ordinary resource |
| egui / eframe | In the app struct, holding a `Cx<'r>` borrowed from a registry local to `main` | No friction: eframe's `App` needs neither `Send` nor `'static` (the web runner needs `'static`, so the registry would be leaked there) |
| clap | On the stack of `run()` | No friction |
