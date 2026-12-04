# Plan: DI core

Replace di 0.2 one problem at a time. Each problem is explored in research builds first. Its design moves into the crate once it holds, and the next problem starts after that.

## The use case every step serves

- Parents live in base "core" crates. Children ("mods") live in crates that depend on core, never the other way round.
- A mod's value is created because its parent is created. While being created it may patch the parent to change its behaviour. It rides along with the parent and dies with it.
- The main crate runs the registration each crate wants and so collects everything together. Core crates never inject mod items; mod crates do that themselves when their registration runs.
- The registry is locked once the app has initialised. Registrations go into a builder; locking it yields an immutable registry that can be cloned as often as needed. Registering after the lock is impossible by construction, not a runtime error.
- Lightweight: nothing costs anything until it is used. No `Arc` unless something is shared, no async or error machinery unless a constructor needs it, no thread-safety bounds unless values cross threads. No `unsafe`.

## Where the core stands

Step 1, a mod attached to one parent, is in the crate. [`reference/attach-design.md`](../reference/attach-design.md) has what it is, what was measured and verified, and its limits; [`reference/attach-candidates.md`](../reference/attach-candidates.md) has the four candidates it came from.

The registration signature is decided and in the crate: plugin types (`builder.add(XPlugin { .. })` with `require`, `disable`, `replace`), no type parameters on `Builder`, `Registry` or `Cx`, fallible and async constructors as additive methods with one erased `di::Error`, and a compile-time rejection of `Result` and future children. [`reference/registration-signature.md`](../reference/registration-signature.md) has the measurements and how it landed.

Which problem comes next is open (see [`tracking.md`](tracking.md)). The framework examples in `examples/` are where each next step gets checked.

Small items step 1 left open:

- [ ] A consuming accessor on `Children` (`into_mut` or similar), so that a function can return the parent and a child together and hold two children mutably at once. Today the limit is documented and pinned by the fixture `child_outlives_children`.
- [ ] Whether `Registry` implements `UnwindSafe` and `RefUnwindSafe`. Until then a host wraps what it runs under `catch_unwind` in `AssertUnwindSafe`, as documented; the fixture `unwind_needs_assert` pins that.
- [ ] Run the crate's tests on a 32-bit target and on a non-Windows target. No verifier has; the stack figures in the docs are stated for x86-64 Windows. Blocked on this machine with the Linux/wasm platform check in [`tracking.md`](tracking.md).
- [ ] A home in the crate for the cost statements of its docs (a benchmark or an ignored test). Today they rest on the research harness.
- [ ] Owner's calls: delete the 0.2 `.travis.yml`; drop `/target-install` from `.gitignore`; the keywords `di, dependency, injection`; `rust-version = 1.100` as a declared floor (the code passes on 1.88).
- [ ] Design questions that are documented as they behave today: whether a shared event that lends its own scope is acceptable use; whether one type may be both `Event` and `EventMut`.

## Step 2: several parents (a join)

A child that exists while one instance of each of its parents exists, like joining two streams. It builds on the crate as it is now. Whether it comes before the gaps the framework examples found is open.

- The product is owned by the pair and dies when either parent dies, with no `Arc<Mutex<P>>`. Two routes ran on the four step-1 candidates and again on the combined design, unchanged (`research/attach-judging/evolution` and `final-evolution`); choose between them:
  - Two ordinary mods that share a weak index of live instances and a pair cell. Needs nothing new in di, and through hooks on the membership value the product takes part in the behaviour of both parents. But the older parent no longer drops in reverse construction order, dead cells accumulate until ids are added, the helper holds `Rc`, `RefCell` and `Weak`, and a type joined with itself is rejected by the rule of one value per type.
  - An arena with a pair table and `get_disjoint_mut` (crate `space`, no `Rc`, `RefCell` or `unsafe`). The constructor gets `&mut` to both parents, the order is right and nothing is left behind. The price is handles and explicit removal. Its clean form needs nothing new in di either: the join attaches a collection value to each parent type at registration, with hooks, and the arena's constructor writes into it; the arena needs a callback that ends a product while both parents are alive.
- One product value written by hooks of both parents needs a shared cell, because state lent by its owner has one owner. Decide whether that is acceptable or the product needs a different shape.
- Assert: the product drops with either parent; children drop before parents; no zombie after a failed create; no deadlock on self-pairs or re-entrant creates; a panic in a join constructor leaves the registry usable. Reuse the `research/legacy-0.2-defects` harness.
- Duplicate `(P1, P2, C)` registrations and self-pairs are rejected or given a stated meaning.

## Later problems, one at a time

The order is decided after step 2. Each is its own step with its own research build.

- **Cross-thread use.** The island model is confirmed on the combined design: one locked registry shared by several threads, each with scopes that never leave it. The crate has it since step 1, through `Send + Sync` on what the registry stores, and it costs nothing measurable: create plus drop took 38.4 ns on one thread and 39.8 ns on eight with a shared registry, the same as with a private registry per thread. What is left for this step:
  - Nested islands work with no change to di, but a constructor cannot pass its own context to another thread, so the app hands the registry over itself; a strong handle captured by a registered closure leaks the registry, and `max_depth` does not span islands. Decide whether di should offer a registry handle for this.
  - Moving a whole scope to another thread needs every riding value to be `Send`. For everybody, that is 13 lines and forbids `Rc` values. As a mode with a default it is +280/-108 lines, keeps single-threaded users exactly as they are, and spreads into crate signatures: crates written for the default mode do not serve other modes.
  - Sharing one scope between threads at the same time needs `Sync` and locks; probably something to avoid.
  - A join whose parents live on different islands has no single owner thread and needs its own answer.
  - A statically composed scope gets `Send`/`Sync` from its members with no marker (`research/attach-static` needed no change for threads).
- **Hooks that reach further.** Hooks get the parent, their own child and the event's arguments. The framework examples wanted hooks that read sibling children or other scopes' state (all four) and hooks that emit on their own scope (egui, clap). Both can likely be added as further hook kinds without changing existing hooks (an inference, not tested). Related: collecting several constructor failures into one report (clap reports only the first config error since the port).
- **Fallible constructors, what remains.** The crate has `try_attach`, `Cx::try_create` and one erased `di::Error` ([`reference/registration-signature.md`](../reference/registration-signature.md)). Open: collecting several failures into one report instead of stopping at the first (clap's config); a hook that fails and stops the dispatch (today a hook can only report through its event's `&mut` arguments); whether `Cx::create` on a type with a fallible mod should be caught before run time by default rather than with `Builder::infallible::<P>()`.
- **Async constructors, what remains.** The crate has `attach_async`, `try_attach_async`, the `AsyncMod` trait and `Cx::create_async`, one boxed future per async mod, run one after another. Open: running independent constructors concurrently with `join` on one task (no `Send`, borrowing allowed) before considering `spawn`, holding completed outputs so that a failure drops them in reverse construction order (`try_join!` does not); async hooks (+75 lines on the research build: a third event kind and `emit_async`); explicit `async fn shutdown`, since there is no async drop; a registration in which the registry creates the nested parent (`attach_scope`, +29 lines), which lets one registration serve sync, fallible and async creates and removes the cascade where a crate that creates a nested parent with `cx.create` panics once another crate adds a fallible or async mod of it.
- **Dependencies other than the parent.** Borrowed from a frozen container (`&'c T`) instead of `Arc`; find where `Arc`, `Weak` or `self_cell` becomes unavoidable. A first probe on the combined design took +27/-6 lines. Mods of one parent cannot reach each other today: a hook gets the parent and its own value, never a sibling.
- **Extension points, override, decoration.** Ordered collections scoped to a registry, with stable keys, so the app can disable, replace or add a contribution by key; before/after constraints. Decoration stacks. Never silent last-registration-wins. Keys belong in the builder phase. On the combined design, disable and replace took +201/-34 lines: a hook is tied to its mod by an id until `build()`, which drops, orders and numbers, so slot assignment moves from registration to the lock and the hot paths stay untouched. A mod with a value needs no key, since parent type and value type already identify it; a pure patch needs a key published by its crate. Keys also make registration idempotent, which lets a crate run the registration of a crate it builds on.
- **Registration beyond explicit calls.** The feature unit (services, config section, resources, joins declared as data, required features) and an assemble phase that validates the whole graph and reports every problem. Declared parent types would let the lock step report a mod of a type nothing creates and a missing middle registration, the two mistakes every runtime candidate accepted silently. The generator from `research/manifest-registration` makes `cargo add` the only step; time it on a large workspace and settle its offline story first.
- **Static composition as an optional path.** `research/attach-static` equals hand-written code in every measured row. Keep it as the floor to measure against, and consider it as a second front end for apps whose set of mods is fixed at compile time. Its walls: no mod of X that creates an X, order only by list position, duplicates as inference errors, compile time that grows about eightfold per doubling of the list.
- **Costs at scale.** Benchmarks of resolve and create against the step 1 numbers; a type-level registry with 20/100/500 providers (compile time, diagnostics on both trait solvers).

## Constraints already fixed by the research

- No `unsafe impl Send/Sync`. Auto traits come from what is stored (research/poc-2015 check 3).
- A crate the app's code never names is not linked, so registration always appears in code, written by hand or generated (research/registration, research/manifest-registration).
- Order always comes from data: registration order chosen by the app, priority plus name, or before/after constraints. It never comes from link order. Problems go into one sorted report.
- Cargo features cannot activate a join when two independently added crates are both present. Joins activate at runtime or when the container is assembled.
- Async fn traits are not dyn-compatible, on stable or nightly. An erased async constructor costs at least one allocation per resolve; sync constructors erase with zero. Async and sync need separate erased paths.
- `TypeId` keys need `'static`. Borrowed values can only flow through a static (generic or GAT) path.
- No user closure runs while an internal lock or `RefCell` borrow is held. Creation is transactional. Teardown runs in `Drop`, in reverse construction order, and never panics (research/legacy-0.2-defects).
- Diagnostics:
  - In type-level lookups, bind every associated-type projection to an impl parameter; bounding the projection directly loses the `on_unimplemented` text under the next trait solver.
  - Detect duplicate registrations at runtime with a clear error, never through E0283/E0282.
  - Do not bound both a closure and its output with `Send` in one call.
- On stable, a get-or-create where constructors take `&mut` registry costs two hash lookups per hit until Polonius stabilizes; an identity hasher for `TypeId` keys makes the second one cheap.
- No proc macros in the core; `macro_rules!` where sugar is needed. Any macro that reads resource files emits `include_*` per file or requires `rerun-if-changed`.

## Not in this plan

Config layering, resource layering (templates, assets, translations, slots), framework adapters and the Linux/wasm platform check are listed in [`tracking.md`](tracking.md).
