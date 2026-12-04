# Plan: onboarding for developers from other ecosystems

Make the crate findable and understandable for people who search for "dependency injection" in Rust after using a container elsewhere, without claiming outcomes it does not give. Facts behind every item: [`reference/onboarding.md`](../reference/onboarding.md). Every item waits for the owner's acceptance.

## Identity (Cargo.toml, GitHub)

- [ ] **Keep the name `di`.** An exact name match is the only way a small crate gets into crates.io search results for a broad query (ranking covers the 1,000 most-downloaded matches plus the exact name). A rename loses that and the download history; crates.io has no redirects.
- [ ] **Description:** "Plugin crates attach state and event hooks to another crate's type, dropped with each value: the plugin side of dependency injection, not a service container." The line is what result lists, lib.rs and web snippets show; it is judged on honesty, since broad queries cut a small crate before ranking anyway.
- [ ] **Keywords:** `dependency-injection`, `ioc`, `plugin`, `di`, `lifecycle` (or `extension` for the last). Not `hooks`: its keyword page is git hooks and React-style UI hooks.
- [ ] **Category:** `rust-patterns`. Add `gui` or `game-development` only with an example for them.
- [ ] **GitHub:** topics `dependency-injection`, `ioc`, `plugin-system`; replace the repository description "Dependency injection container for Rust", which overclaims.
- [ ] **MSRV:** declare 1.88 with a CI job on it, or say why 1.100 is required. Cargo refuses older toolchains outright, 1.100 is three weeks old, and the code passes on 1.88.

## Front page (README and the top of `src/lib.rs`, same order)

- [ ] First sentence in the searchers' words: plugin crates extend a type they don't own, and the extension lives and dies with each value. It is the summary docs.rs and lib.rs show; today neither the README nor the crate docs say "dependency injection", "container", "IoC" or "service" anywhere.
- [ ] One status line: what 0.3 is (step 1: synchronous, infallible, scopes on one thread, no service lookup) and that the API changes each step.
- [ ] "If you came from…": Symfony bundles, .NET `services.AddX()`, Spring `BeanPostProcessor`, Laravel `resolving`, Angular component providers, IntelliJ Disposer. `di` does the registration and extension half of that outcome by ownership; it does not make services resolvable by others.
- [ ] The existing example, doctested through `#[doc = include_str!("../README.md")] #[cfg(doctest)] pub struct ReadmeDoctests;`.
- [ ] "di is not a service container": no lookup by interface, no singleton/scoped/transient lifetimes, no auto-wiring, no async, no fallible constructors, each with its plain-Rust answer or plan step. The word "container" in this section is also what makes the `di container` and `ioc container` queries match.
- [ ] "When to use plain Rust instead": a known set of components → a struct or generics; mocks → a trait parameter or mockall; web handler state → axum `State`/`FromRef`; a per-request object held across `.await` → extractors, until scopes can move.
- [ ] One line on the name: more-di's library is also called `di`, so `use di::` snippets on the web may be that crate.

## Migration guides

- [ ] `pub mod guide` with doc-only modules filled by `#![doc = include_str!(...)]` from Markdown (built and doctested on docs.rs with no extra setup). Links to `plans/` and `examples/` use absolute GitHub URLs, since the package leaves those out.
- [ ] `coming_from_containers`: one outcome-first page with term columns for .NET, Spring and Angular/Nest. These are the largest audiences: about 9.3k C#/ASP.NET Core, 5.3k Java/Spring and 1.65k Angular/Nest Stack Overflow DI questions.
- [ ] `coming_from_symfony`: Symfony/Laravel, about 2.4k; cheap because the research exists.
- [ ] `coming_from_plugin_hosts`: IntelliJ/VS Code/Eclipse extension points, Bevy, game modding; little traffic, best fit for what `di` does.
- [ ] Each guide: how the model differs (three sentences); a mapping table (their term | outcome | `di` today | plain Rust | plan step); four to six tasks side by side, the foreign snippet in a ```csharp/```java block, which rustdoc does not compile, next to a doctested Rust one; "what does not translate".
- [ ] Defer Android/Dagger, Python and Go guides (low fit). No mdBook for now.

## Doc aliases

Aliases only help someone already on the crate's docs; they do nothing for discovery. Only equivalent meanings go on items; foreign terms that are not equivalent go on the guide modules, so a search lands on the explanation. An alias equal to the item's own name is a compile error.

- [ ] Items: `Builder` "registration", "register"; `Builder::attach` "register", "on_create", "on_add", "resolving"; the four `on`/`on_mut` "subscribe", "listen", "listener", "hook", "observer"; `Builder::build` "lock", "freeze", "finalize"; `Cx` "context", "ctx"; `Cx::create` "instantiate", "construct", "make"; `Cx::emit`/`emit_mut` "dispatch", "trigger", "notify", "fire", "publish"; `Event`/`EventMut` "signal", "extension point", "hook point"; `Scope` "disposer", "owner"; `Scope::child`/`child_mut` "get_component", "component", "extension"; `Children::get`/`get_mut` "get_component", "component", "extension"; `Scope::into_parent` "into_inner", "unwrap", "detach"; `Scope::parts` "split"; `Scope::child_count` "len"; `Attached` "registration". None on `Registry`.
- [ ] `guide`: "dependency injection", "DI", "IoC", "inversion of control", "container", "service container", "injector", "service provider", "service", "inject", "resolve", "autowire", "singleton", "transient", "scoped", "provider", "bean", "bundle".
- [ ] `coming_from_containers`: "IServiceCollection", "ServiceCollection", "AddSingleton", "AddScoped", "AddTransient", "GetRequiredService", "CreateScope", "Autowired", "ApplicationContext", "BeanPostProcessor", "PostConstruct", "PreDestroy", "Qualifier", "Injectable", "providedIn". `coming_from_symfony`: "compiler pass", "tagged", "decorates", "extend", "service provider" (Laravel).

## Examples (each writable with today's API)

- [ ] `per_request.rs`: one unit per request with cleanup, a shared instance, teardown order. An `Arc` pool captured at registration; each request on a worker thread is `cx.create(Request)`; a `Transaction` child commits on an event and rolls back in `Drop`. States the `.await` limit.
- [ ] `plugins.rs`: plugins enabled from config, contributing menu items through a shared event with `Args = &mut Vec<Item>`. Calls each registration through a closure or a `match`, not through `fn(&mut Builder)` pointers, which would make `#[track_caller]` report the plugin's own line instead of the main crate's.
- [ ] `testing.rs`: a production and a fake registration side by side, with the plain-Rust generic alternative. States that swapping works through registration arguments or a field the base crate exposes, not by replacing a child type.
- [ ] No inventory/linkme auto-registration example: it would take order from link order.

## Release

- [ ] Publish a plain `0.3.0`, not a pre-release: crates.io keeps showing the highest non-pre-release version, so an alpha would leave the 2015 page (nightly, failed docs build) as the default. Conflicts with "decide the registration signature before any release" in [`di-core.md`](di-core.md); the owner decides which goes first.
- [ ] CHANGELOG: 0.3 is unrelated to the 0.1 container on crates.io (0.2 was never published there); copies of the 0.1.2 README still surface on the web.

## Input for the order of plans/di-core.md (owner's call)

The outcomes migrants cite most need, in order: dependencies other than the parent (contributes to swapping implementations, shared instances, per-request scopes); scopes across `.await` with async constructors (the web meaning of "scoped"); fallible constructors; extension points (default plus override, multi-binding, decoration, idempotent registration); graph validation at lock. Step 2 (joins) closes none of them; it serves the bundle-bridge vision. If adoption by migrants matters for the first release, the order would be: fallible constructors with the registration signature, then dependencies other than the parent, then joins.

## Claims never to make

"DI container", "IoC container", "service container" or "DI framework"; "zero-cost" (a create costs about 38 ns against 10 ns bare); "compile-time verified graph" (a missing registration is silent); "thread-safe scopes", "async-ready", "per-request scopes in axum"; "auto-registration" or "just `cargo add`"; "plugins" without "compiled together"; "replacement for Spring or .NET DI"; singleton, transient or scoped lifetimes as features. Avoid "resolve", "inject" and "provide" for `di`'s own operations, an unglossed "mod" in the pitch (it collides with the keyword), and `Scope` without "not a service scope: nothing is resolved from it".
