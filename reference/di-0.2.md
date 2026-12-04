# di 0.2: behaviour of the old crate

What di 0.2.0 (written 2015–2016) does, and how it was observed to behave on today's Rust. That code was the crate until step 1 of the new core replaced it. A copy is kept in [`research/legacy-0.2-defects/di-0.2`](../research/legacy-0.2-defects/di-0.2), and the `src/` paths below refer to it. The code shows the API. This page records what you only learn by running it.

As of: di 0.2.0 at commit 4e46bc5, Rust stable 1.100.0, x86_64-pc-windows-msvc. The evidence comes from [`research/legacy-0.2-defects`](../research/legacy-0.2-defects). Run it with `cargo +stable run -q --bin defects` from that directory. Each finding below names its check.

## Model

- **`Deps`** is a registry. It maps the `TypeId` of a parent type to lists of type-erased constructors, kept in three maps: isolated constructors, shared constructors and post-create actions. It also holds one `Inceptor` per bridged type pair.
- **`deps.create(p)`** runs, in order: every isolated constructor for `P`; then, if any bridge involves `P`, every shared constructor; then every `when_ready` action. It returns a `Scope<P>` that owns `p` and every value constructed for it.
- **`attach::<P, C>(|deps, &mut P| -> Result<C>)`**: the child `C` is created through `deps.create`, so it gets its own children recursively. It is stored in the parent's scope. When `C = ()`, the closure runs only for its side effects.
- **`bridge::<P1, P2, C>(|&mut P1, &mut P2| -> Result<C>)`**: an `Inceptor<P1, P2>` keeps an `Arc<Mutex<_>>` handle to every live `P1` and `P2` instance. Creating either type runs the closure once for every live instance of the other type. Each product `C` is then created with its own dependencies. A `Destructor` stored in each instance's scope removes the instance from the inceptor when the scope drops. **Every instance of a type that takes part in any bridge is stored as `Arc<Mutex<T>>`**. Instances of other types are stored inline.
- **`collectable::<C>(|deps| C)` / `collect::<C>()`**: `collect` creates a `Collection<C>`. Each `collectable` registration acts as an isolated constructor on `Collection<C>` that pushes one item.
- **`Scope<T>`** holds `Instance<T>` (`Isolated(T)` or `Shared(Arc<Mutex<T>>)`) and `Vec<Box<dyn Any>>` children. `lock()` returns a guard over the parent. `explode()` drops the children and returns the parent.
- **`di::Result<T>`** is `Result<T, Box<dyn Error>>`.

## Observed behaviour

| # | Behaviour | Check |
|---|---|---|
| 1 | **Unsound auto traits.** `unsafe impl<T> Send/Sync for Scope<T>` (`src/scope.rs:47-48`) makes `Scope<Rc<i32>>` and `Scope<RefCell<i32>>` `Send + Sync`. Children are `Box<dyn Any>`, so a `!Send` child crosses threads even when the parent is `Send + Sync`. A run moved an `Rc` clone to another thread inside a scope and dropped it there while `main` held another clone. Adding `T: Send` to the impl would not fix this, because of the children. | check1 |
| 2 | The `unsafe impl Send/Sync for Deps` (`src/deps.rs:242-243`) is unnecessary but cannot be exploited. Every registration method already requires `Send + Sync` closures, and `bridge` requires `Send + Sync` parents. The only field that is not automatically `Send`/`Sync` is the inceptor map's `Box<dyn Any>`. | check1 |
| 3 | `di::Result` cannot cross threads (`Box<dyn Error>` is not `Send`), while `Scope` can because of the unsound impl. | check6 |
| 4 | **A duplicate bridge registration multiplies.** Registering `bridge::<A, B, _>` k times runs the first closure k² times per A/B pair; later closures never run. If the two closures return different types (C1, C2), C1 values are processed under C2's `TypeId`. Once C2 has its own registrations, this panics on a downcast and leaks a parent. | check2 |
| 5 | **A bridge product outlives a parent.** The product lives in the scope of whichever parent was created second, regardless of the A/B roles. If the first parent is dropped first, the product stays alive. A unit bridge's side effect on a parent also persists: in the `examples/bridge.rs` pattern, the window keeps logging through the closure after the logger scope is dropped. | check3 |
| 6 | **Deadlocks.** Each of these deadlocks: holding `a.lock()` and calling `create(B)` on the same thread; a `when_ready` on a bridged type that creates a partner (it runs while di holds the instance mutex); any self-bridge `bridge::<A, A, _>` on the first `create`; and a two-thread lock-order inversion, where a `Destructor` running in `Drop` waits for the inceptor mutex while the other thread holds it inside `create(B)` and waits for the instance lock. On Windows, std's `Mutex` deadlocks silently on re-lock rather than panicking. | check4, check6 |
| 7 | **The poison cascade.** A panic while holding an instance lock, or inside a bridge closure, poisons the inceptor. From then on, every `create` of either type panics (`failed to lock ic1/ic2`), and every drop of a scope of either type panics inside `Drop`. Values stay alive and unreachable. On MSVC, a panic in `Drop` during unwinding aborts the process (`0xC0000409`). | check5 |
| 8 | **A failed `create` leaves a zombie.** The inceptor inserts the new instance before running bridge closures. On `Err`, no `Destructor` is installed, so the instance stays registered and keeps pairing with new partners. A partner that always fails makes every later `create` of the other type fail. | check6 |
| 9 | **Drop order depends on bridges.** Without a bridge on the type, the parent drops before its children (field order; `Scope` has no `Drop` impl). With a bridge, children drop first. `explode()` always drops children first. | check6 |
| 10 | A bridge registered after an instance exists never pairs with that instance. Registration and creation can interleave, because `Scope` does not borrow `Deps`. | check6 |
| 11 | All instances of a bridged pair share one inceptor lock. A drop of an unrelated instance waited 350 ms behind another thread's 400 ms bridge closure. | check6 |
| 12 | `explode()`'s `expected arc to be last remaining` is unreachable through the safe API: 0 hits in 550,045 calls under 24-thread contention. `explode()` does panic on a poisoned instance mutex, but only for bridged types. | check5 |
| 13 | The crate's own tests pass (8/8) and exercise none of the above. The build prints 66 unique warnings (50 bare trait objects, 13 `try!`, 2 in the example, 1 manifest warning). It compiles on 1.100 only because the crate is still on the 2015 edition. | root `cargo +stable test` |

## Relation to the 2015 proof of concept

The proof of concept in GitHub issue #1 compiles unchanged in meaning on edition 2024, with zero `unsafe` ([`research/poc-2015`](../research/poc-2015) check 1). Its `Dependencies` and `Scope` are neither `Send` nor `Sync`. Adding `Send + Sync` bounds to the boxed constructors and `Send` to the boxed children makes it thread-safe without `unsafe` (check 3). Both the PoC and 0.2 drop the parent before its children, because of struct field order. Rust code alone cannot express the `Arc<Mutex<_>>` storage of bridged types, the inceptor bookkeeping, or the defects above; they arrived after the PoC.

## Not verified

- Miri is not installed, so the data races of row 1 were not run under it. The two racing programs are `no_run` doctests in `research/legacy-0.2-defects/src/must_not_compile.rs`. They compile, which together with the static assertions settles the unsoundness.
