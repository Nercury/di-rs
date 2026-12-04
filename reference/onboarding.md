# Onboarding: how developers from other ecosystems find, judge and use a Rust DI crate

Scope: the search surfaces and trust signals a developer meets when looking for "dependency injection in Rust", the outcomes they bring from other frameworks and the words they use for them, how each outcome is met in idiomatic Rust and by `di` 0.3, how comparable crates present themselves, and what crates.io and docs.rs offer for discoverability.

As of: 2026-11-30. crates.io API, lib.rs, docs.rs, the GitHub search API, users.rust-lang.org and the Stack Exchange API checked live that day; framework versions are from their registries the same day. Rust stable 1.100.0. `di` 0.3.0 is the unreleased crate in `src/lib.rs`; crates.io still serves 0.1.2. Reddit could not be read (every route returned 403), so r/rust is absent.

Related documents: [rust-ecosystem.md](rust-ecosystem.md) §1 (mechanisms, safety and maintenance of the DI crates; not repeated here), [desktop-and-non-web.md](desktop-and-non-web.md) §6–7 (.NET Generic Host, Angular, IntelliJ, VS Code, OSGi; owner-scoped lifetimes), [symfony-composition.md](symfony-composition.md) §4–7 (bundles, tags, decoration, Spring Boot), [attach-design.md](attach-design.md) (the design in the crate), [../plans/di-core.md](../plans/di-core.md) (the steps named below).

Labels: *observed* means fetched, read in source, or run; *inferred* is a conclusion drawn from observations. Confidence H/M/L where it matters. Source keys `[n]` are listed at the end.

## Key findings

- **The exact name is `di`'s only reliable crates.io entry, and today it shows a dead crate.** crates.io always ranks an exact name match first, so `q=di` returns `di` at #1. What that result shows: 0.1.2 of 2015-01-03, "Dependency injection container.", keywords `dic, container, injection, dependency, di`, no categories, 9,966 downloads (52 in 90 days), and on docs.rs "failed to build di-0.1.2" (observed, re-checked 2026-11-30 [1]).
- **Plain-language queries cannot reach a crate with few downloads.** crates.io ranks only the 1,000 matching crates with the most 90-day downloads, plus the exact name match. For `dependency injection` that cutoff is about 1,577 recent downloads (observed in source and measured [2][3]).
- **The 0.3 metadata carries none of the searched terms.** Description "Mods that ride along with a parent value and die with it."; keywords `di, dependency, injection`; no categories; the README never says "dependency injection", "container", "IoC" or "service" (observed, `Cargo.toml`, `README.md`).
- **Most of the audience brings .NET or Spring expectations.** Stack Overflow questions tagged `dependency-injection` intersect most with C# (8,709), Java (4,429), Spring (2,743), asp.net-core (1,988); Rust has 12 (observed [4]). The top two reasons every framework gives for DI, swapping an implementation (11 of 13 rationale pages) and not hand-wiring the graph (9 of 13), are the two `di` serves least (§2, §3).
- **Rust answerers tell migrants they do not need a container**: constructor parameters, trait generics, `#[cfg(test)]` swaps, axum/Bevy extractors. Microsoft's RustTraining maps "DI Container" to `Generic<R: Repo>` [5]. Plugins compiled together, and extending a type across crates the owner does not know, are the needs those answers leave open (observed in threads, §1.6; the gap is inferred, M).
- **The outcome `di` fully provides (state and behaviour attached to every instance of a type, from crates its owner does not know, dropped with it in reverse order) is filed elsewhere under extension mechanisms**, not DI basics: Laravel `resolving`/`extend`, Spring `BeanPostProcessor`, Symfony decoration and tags, IntelliJ extension points with the Disposer tree, Angular element injectors (§3, row O17).
- **No DI crate has a "coming from X" section, and none keeps a comparison table up to date** (teloc's is from 2021). blessed.rs lists no DI crate (observed [6]).

## 1. How migrants find and judge a Rust DI crate

### 1.1 crates.io search mechanics

Read in source [2], high confidence:

- **Match.** A crate matches when `plainto_tsquery('english', q)` matches its tsvector, or its name contains `q` (`LIKE %q%`; for queries of two characters or fewer, word similarity). The tsvector weights: name **A**, keywords **B**, description **C**, README **D**. `publish.rs` stores the README and the trigger re-indexes it on every update. English stemming applies ("injection" and "inject" share a stem).
- **Order (relevance).** Exact name match (with `-` and `_` equal), then `ts_rank_cd`, then 90-day downloads, then name.
- **Candidate limit.** `RELEVANCE_CANDIDATE_LIMIT = 1000`: "rank only the `limit` matches with the most recent downloads, plus any exact name match regardless of its download count."

| Query | Matches | Ranked | Lowest 90-day downloads still ranked |
|---|---|---|---|
| `dependency injection` | 7,841 | 1,000 | ~1,577 |
| `di` | 6,837 | 1,000 | ~1,760 (`di` included as exact match) |
| `inversion of control` | 1,146 | 1,000 | 11 |
| `dependency-injection` | 401 | all | 1 |
| `ioc container` | 194 | all | 1 |
| `plugin` | 17,888 | 1,000 | ~7,833 |

So froodi (1,556 recent), rudi, syrette, teloc, waiter_di, ferrunix, springtime-di, portaldi and async-injector cannot appear for `dependency injection` at all (observed [3]).

### 1.2 What each surface returns

| Surface and query | Top results, in order (observed 2026-11-30) |
|---|---|
| crates.io `dependency injection` | reinhardt-di, nject-macro, nject, reinhardt-web, fundle, dependency-injector, service-builder, more-di, dill, instancebuilder, rust-dix, r2e-core; shaku #15, minfac #33, cgp #38, entrait #59 |
| crates.io `di` | **di** (exact match), reinhardt-di, reinhardt-web, volga-di, reinhardt-admin, dependency-injector, dill-impl; dill #10, shaku #28; nject, more-di, froodi absent |
| crates.io `dependency-injection` | rakka-di, atomr-di, grass_scheduler, blazingly-di, nject-macro, nject, simple-di, … (401, all ranked) |
| crates.io `di container` | di-container (44 total downloads), ru-di, flow-di, hosting-di, mostly under 3k downloads |
| crates.io `ioc` | `ioc` (exact, last release 2022), then malware-IOC and EPICS tooling |
| crates.io `service container`, `service provider` | Docker, AWS, tower crates; only dependency-injector (#2 for `service container`) |
| crates.io `plugin system` | tauri-plugin-system-*, cglue, bevy_auto_plugin; no DI crate |
| docs.rs `dependency injection` | same order as crates.io (inferred: it uses crates.io search, M–H); `docs.rs/di` says "failed to build di-0.1.2" |
| lib.rs `search?q=di` | more-di, tx-di-core, deno_features, nidus-redis, cargo-nidus, dependency-injector, **di (#7)**; `/crates/di` labels "Uses old Rust 2015", "nightly" |
| lib.rs `search?q=dependency+injection` | injection, more-di, shaku, nject, aerosol, dependency-injector, blazingly-di, … |
| lib.rs `search?q=ioc+container` | froodi, noema, dependency-injector |
| GitHub `topic:dependency-injection language:rust` (85 repos, by stars) | cgp 254, rutis 192, rudi 98, nject 91, waiter 86, cordis-rs 81, … 15th has 28. shaku (619 stars) and dill have no topics. The `di` repository (42 stars) is absent: the generic search below returns it with an empty topic list. With the topic it would rank 12th, between ddi (43) and lifeline-rs (40) |
| GitHub `dependency injection language:rust` (149 repos, by stars) | rudi, nject, waiter, a tutorial repo, aerosol, rust-ioc, dilib, nakago, async-injector, ddi, then the `di` repository at #11, description "Dependency injection container for Rust", topics `[]` |
| Web "rust dependency injection" | articles first: zero-cost DI (DZone/dev.to), jmmv 2022 [7], a URLO compile-time DI thread (2026), matklad Call Site DI [8], a URLO beginner thread; crates: waiter_di, derive_di, fundle, injectium, more-di |
| Web "rust di container" | ru-di, kamikaze_di, **lib.rs/crates/di**, an ecosyste.ms page for the `di` repository, rust-digger's copy of the 0.1.2 README, a 2014 blog post on building a DI container in Rust |
| Web "rust equivalent of .NET dependency injection" / "AddScoped" | yadir, rust-dicore, service-rs, ferrous-di (all "inspired by Microsoft.Extensions.DependencyInjection"), fundle, matklad |
| Web "rust spring like dependency injection" / "@Autowired" | spring-rs, auto-di, autowired, dilib, derive_di, syrette, springtime-di, rudi |
| Web "rust plugin system" | URLO Rust-ABI thread, plux-rs, plugin-system, plugy (WASM), Nautilus cdylib docs, minfac dev.to post; no DI crate |

The web engine used is not Google; treat web orderings as indicative (L–M). Inferred (M): people search by the mechanism name they know ("autowired", "AddScoped", "IoC container"), and no Rust crate holds the role Microsoft.Extensions.DependencyInjection, Spring or Dagger hold in theirs.

### 1.3 Metadata of the DI crates

crates.io API, 2026-11-30. Downloads are total / 90 days. Changes since [rust-ecosystem.md](rust-ecosystem.md) §1: shaku 0.6.3→0.6.4, dill 0.17.2→0.18.0; fundle took 30.4k of its 33.3k downloads in the last 90 days.

| Crate | Latest (date) | Downloads | Rev deps | Keywords | Categories |
|---|---|---|---|---|---|
| shaku | 0.6.4 (2026-11-26) | 277,565 / 38,061 | 26 | dependency, dependency-injection, di, inversion, ioc | — |
| cgp | 0.8.0 (2026-11-18) | 120,058 / 25,688 | 42 | cgp, dependency-injection, dsl, macros, traits | no-std, rust-patterns |
| dill | 0.18.0 (2026-11-29) | 74,489 / 5,756 | 0 | dependency-injection, dependency-inversion, di, ioc | config, development-tools |
| async-injector | 0.20.0 (2025-09-24) | 65,419 / 735 | – | async, di | asynchronous |
| nject | 0.5.1 (2026-06-29) | 59,799 / 32,303 | 0 | dependency, dependency-injection, injection, ioc | — |
| entrait | 0.7.1 (2024-10-30) | 47,960 / 2,413 | 0 | di, inversion-of-control, ioc, macro, pattern | development-tools::testing, rust-patterns |
| fundle | 0.4.1 (2026-10-21) | 33,254 / 30,439 | 1 | di, oxidizer | rust-patterns |
| springtime-di | 1.0.4 (2025-09-16) | 28,173 / 608 | 3 | dependency-injection, di, injection, ioc, spring | asynchronous |
| rudi | 0.8.3 (2024-03-26) | 25,484 / 654 | 5 | ioc, di, dependency, dependency-injection | — |
| minfac | 0.1.6 (2026-05-11) | 25,130 / 3,406 | – | dependency-injection, di, dynamic, inversion-of-control, ioc | config |
| more-di | 3.2.1 (2026-04-10) | 24,379 / 1,681 | 6 | dependency, di, injection, ioc, more | — |
| dependency-injector | 2.1.0 (2026-07-27) | 24,131 / 7,493 | 1 | container, dependency-injection, di, ioc, service-locator | development-tools, concurrency, rust-patterns |
| **di** | **0.1.2 (2015-01-03)** | **9,966 / 52** | 0 | dic, container, injection, dependency, di | — |
| froodi | 1.0.0-beta.20 (2026-10-20) | 6,045 / 1,556 | 2 | dependency-injection, di, ioc | development-tools, no-std, config |

- **Keyword pages** (`crates_cnt`): dependency-injection 231, di 202, ioc 153, injection 87, inversion-of-control 26, service-locator 5, container 513, dependency 183, plugin 1,788, plugins 160, plugin-system 9, extension 287, modding 188, mods 14, hooks 254, lifecycle 125. The de-facto DI set is `dependency-injection`, `di`, `ioc`, then `inversion-of-control`. The plain `dependency` keyword is dominated by package-resolution crates. The `hooks` page, sorted by downloads, is git-hook tools and Yew/Dioxus (React-style) hooks: rusty-hook, yew-hooks, husky-rs, dioxus-sdk; the `lifecycle` page mixes daemons, process pools and cordis-rs (a DI crate) (observed [3]).
- **Categories**: no DI, IoC or plugin category exists. Counts from the categories API: rust-patterns 4,637, config 2,957, gui 7,202, game-development 4,876, asynchronous 13,439, development-tools 41,200 in the category list, which includes its subcategories: `/categories/development-tools` itself reports 28,282, and its seven subcategories add up to the other 12,918 (observed [9]).
- **Rev deps mislead in both directions.** shaku's 26 are mostly the mycelium-* family plus its own satellite crates; cgp's 42 are mostly hermes-* and hypershell-*; nject has 32k recent downloads and 0 rev deps (observed). Inferred (M): published adoption of DI containers in Rust is a niche.

### 1.4 What migrants ask, and what they are told

users.rust-lang.org (Discourse API) and Stack Overflow; views and votes from the APIs.

| Date | Thread | Asker's background and need | Accepted or top answer |
|---|---|---|---|
| 2016-05 | [A mock injection strategy](https://users.rust-lang.org/t/a-mock-injection-strategy-for-rust/5714) (4.8k) | C++/C#; testable classes | Generic parameters with defaults, `struct House<S: ISink = Sink>` |
| 2021-01 | [Inversion of control in rust](https://users.rust-lang.org/t/inversion-of-control-in-rust/54731) (8.4k) | .NET; "separately compiled assemblies register their services" | `Arc<dyn …>`; one reply calls IoC "a dead wrong anti-pattern… use the Builder pattern"; another: "marketing is often the linch pin to adoption" |
| 2021-01 (SO) | [Trait as app data in Actix](https://stackoverflow.com/questions/65645622) | swap implementations or a mock | `Data<dyn Search>` from an `Arc` |
| 2022-01 (SO) | [Axum server designed for testability](https://stackoverflow.com/questions/69415050) | Go interfaces | spawn the app on a real port |
| 2023-11 | [Comparing DI libraries (shaku, nject)](https://users.rust-lang.org/t/comparing-dependency-injection-libraries-shaku-nject/102619) (3.1k) | split a backend into crates | "You don't need any of these": trait-bound generics plus a common "vocabulary" crate |
| 2025-09 | [Beginner guidance on DI and globals](https://users.rust-lang.org/t/beginner-guidance-on-dependency-injections-and-globals/134207) (1.7k) | Go; `Rc` arguments get unwieldy | "6 to 8 parameters are completely fine"; extractors (axum, Bevy); hide the `Arc` in a struct |
| 2025-10 | [Mocking internal dependencies](https://users.rust-lang.org/t/mocking-objects-internal-dependencies/134827) | Spring/Java | constructor parameters: "the reliable, boring, safe, non-magic way to do dependency injection" |
| 2025-11 | [Abstract dependencies for unit testing](https://users.rust-lang.org/t/what-is-the-ideomatic-way-to-abstract-dependencies-for-unit-testing-dependency-injection/135081) | mockall on reqwest | a fake HTTP server; `#[cfg(test)] #[path]` module swap |
| 2026-04 | [Compile-time DI](https://users.rust-lang.org/t/compile-time-dependency-injection-in-rust-no-dyn-no-arc-no-runtime-container/139426) | "at some scale, composition becomes the harder problem" | compile-time binding as baseline, dynamic binding for plugin hosts |
| 2026-10 | [How to make app plugins/extensions?](https://users.rust-lang.org/t/how-to-make-app-plugins-extensions/143329) | separately shipped plugins implementing the app's traits | no stable ABI: C ABI, abi_stable or IPC; "if you build it all together… and want to ship subsets, that's entirely feasible" |

Needs by frequency in these threads (inferred, M): testability and mocking, by far first; swapping an implementation; avoiding argument sprawl when wiring many services; splitting an app into crates that do not know each other; plugins (compiled together, or separately); request scopes (rare, appears as framework state). No answer offers a mechanism for one crate to add behaviour to another crate's type without that crate's knowledge.

### 1.5 Trust signals at evaluation time

- RFC 1824's survey: "By far the most common attribute… was whether a crate had good documentation", including "the desire to quickly find an example" [10].
- A 2026 newcomer thread ([140896](https://users.rust-lang.org/t/newbie-how-do-i-choose-a-crate-from-all-those-on-docs-rs/140896)): blessed.rs, then lib.rs ("crates.io search feature is notoriously low-tech"); then monthly downloads, release history, repository, docs; an empty docs.rs page is a "cheap sign" of low quality; reverse dependencies carry trust.
- lib.rs ranks by a quality score in which downloads are "only a small fraction": rev deps, trend, docs and examples, README length and quality, release history, nightly use, CI, metadata completeness, maintenance; it fills missing categories and keywords itself and flags "Uses old Rust 2015", "nightly", outdated dependencies and advisories [11].
- Rust API Guidelines: C-CRATE-DOC, C-EXAMPLE, C-METADATA (description, license, repository, documentation, homepage, keywords, categories), C-RELNOTES [12].
- Organisational gates: unsafe code, dependency count, cargo-audit/cargo-deny, license (Chromium, Fuchsia, Mozilla checklists [13]). froodi and entrait advertise `forbid(unsafe_code)`; dependency-injector and minfac carry real `unsafe` ([rust-ecosystem.md](rust-ecosystem.md) §1.4). `di` 0.3 has no dependencies and `#![forbid(unsafe_code)]`.
- `di` declares `rust-version = "1.100"`, the newest stable (rustc 1.100.0 is dated 2026-11-09). Cargo refuses an older toolchain outright: `cargo +1.88 check` stops with "di@0.3.0 requires rustc 1.100". With `--ignore-rust-version`, the library, the example and the doctests build and pass on 1.88 (observed 2026-11-30; `plans/di-core.md` says the same). Its weight with evaluators was not measured.

## 2. Outcomes developers bring, and their words for them

Audience (observed [4], cumulative SO tag intersections with `dependency-injection`, 27,043 total): C# 8,709 · Java 4,429 · Spring 2,743 (2,765 in `/tags/…/related`) · asp.net-core 1,988 · Android 1,456 · PHP 1,381 · Angular 1,359 · .net-core 1,200 · dagger-2 865 · TypeScript 771 · Symfony 759 · spring-boot 699 · Kotlin 540 · NestJS 295 · Laravel 266 · Python 205 · FastAPI 79 · Go 73 · Rust 12. The tags overlap and must not be added up: 1,890 of the Spring questions are also tagged `java` and 1,385 of the asp.net-core ones `c#`, so C# ∪ asp.net-core is about 9.3k and Java ∪ Spring about 5.3k. Top-voted DI questions include "Why do I need an IoC container as opposed to straightforward DI code?" (598), "One DbContext per web request… why?" (449), "Why is IoC/DI not common in Python?" (443), "How to avoid DI constructor madness?" (369).

Versions checked: Spring Boot 4.2.0 / Framework docs 7.1.0, Guice 7.0.0, Dagger 2.60.1, Microsoft.Extensions.DependencyInjection 11.0.0, NestJS 12.6.3, Angular 22.3.0, symfony/dependency-injection 8.2.0 (2026-11-26), Laravel 13.44.1, FastAPI 0.165.0, python dependency-injector 4.49.1, Go fx 1.24.0, dig 1.19.0, wire 0.7.0 (archived 2025-08-25).

"Cited" counts which of 13 official rationale pages name the outcome as a reason for DI: .NET overview, Guice README and Motivation, Android DI guide, Dagger dev guide, Angular DI guide, NestJS custom providers, Laravel container, FastAPI dependencies and overrides, python dependency-injector intro, fx home, Wire README, the top two answers to SO "Why does one use DI?" [14]. It measures what docs state, not what users want (L–M).

| # | Outcome | .NET | Spring / Guice | Angular / NestJS | Symfony / Laravel | Android (Dagger, Hilt) | Python / Go | Cited |
|---|---|---|---|---|---|---|---|---|
| O1 | Swap an implementation behind an interface (tests, environments) | `AddX<I,T>` | `@Primary`, `@Qualifier`, `@Profile`; `bind().to()` | `useClass`/`useValue`, test doubles | alias; `bind`, `#[Bind(environments:)]` | `@Binds`* | `dependency_overrides`; fx `Replace` | 11/13 |
| O2 | Build the whole object graph from one call | `GetRequiredService` | autowiring, component scan; Injector | module providers | autowire; zero-config `make` | `@Component` | `Depends`; `fx.Provide`, `wire.Build` | 9/13 |
| O3 | No globals, explicit dependencies | — | Guice against factory globals | — | — | against service locator | "implicit becomes explicit"; fx | 5/13 |
| O4 | Reusable modules that register themselves | `Add{Group}()` extension methods | starters, auto-configuration; Module | dynamic modules `forRoot` | bundles; service providers, package discovery | modules, `@InstallIn` | `fx.Module` | 5/13 |
| O5 | One shared instance per app | `AddSingleton` | singleton scope; `@Singleton` | `providedIn:'root'`, `Scope.DEFAULT` | shared service; `singleton` | `SingletonComponent` | `Singleton` provider | implicit everywhere |
| O6 | One instance per request or unit of work, cleaned up at its end | `AddScoped`, `CreateScope`, dispose | `request`/`session` scope | component providers; `Scope.REQUEST` | none, `kernel.reset`; `scoped` | component lifetimes ("Created at / Destroyed at") | `yield` deps | 2/13; a section in every container's docs |
| O7 | Typed configuration injected | `IOptions<T>`, `ValidateOnStart` | `@ConfigurationProperties` | env switch (`NODE_ENV`) | `%env()%`; `#[Config]` | — | `Configuration` provider | 3/13 |
| O8 | Startup/shutdown hooks in order | `IHostedService` | `@PostConstruct`/`@PreDestroy`, `SmartLifecycle` | `onModuleInit`…`onApplicationShutdown` | — | — | `init_resources`; `OnStart`/`OnStop` | 1–2/13 |
| O9 | Collect all implementations (multi-binding) | `IEnumerable<T>` | `List<T>`; `Multibinder` | `multi: true` | tagged iterator; `tagged` | `@IntoSet`/`@IntoMap` | fx value groups | 0/13 |
| O10 | Decorate or wrap a service | not built in | `BeanPostProcessor` | — | `#[AsDecorator]`; `extend` | — | `fx.Decorate` | 0/13 |
| O11 | Validate the graph at startup | `ValidateOnBuild`, `ValidateScopes` | fails at refresh | — | compiler passes | compile errors | — | 1/13 |
| O12 | Lazy creation | singletons on first request | `@Lazy`* | — | lazy services | `Lazy<T>`* | — | 1/13 |
| O13 | No threading of parameters through layers | `IHttpContextAccessor` | constructor injection | `inject()` | `#[CurrentUser]` | — | — | implied |
| O14 | Conditional activation, profiles | — | `@Profile`, `@ConditionalOnClass` | env-based providers | `when@env`; `#[BindWhen]` | — | — | — |
| O15 | Library default the app can override | `TryAdd*` | `@ConditionalOnMissingBean` | — | alias override; `bindIf` | — | — | — |
| O16 | Keyed or named instances | `AddKeyed*` | `@Qualifier` | injection token | `#[Target]`; contextual binding | — | — | — |
| O17 | Extend instances of a type you do not own | — | `BeanPostProcessor` | element injectors | decoration, tags; `resolving`/`extend` | — | — | — |
| O18 | Async or fallible construction | async factories | — | async `useFactory`, `forRootAsync` | — | — | `Resource`; fx constructors returning `error` | — |
| O19 | Mocking | Moq | Mockito | test doubles | — | — | — | — |

\* named from memory, not re-verified on 2026-11-30. Sources [14]; Symfony from [symfony-composition.md](symfony-composition.md) §4.4–4.5, §6, §7; .NET, Angular and IntelliJ detail in [desktop-and-non-web.md](desktop-and-non-web.md) §6.

Observed caveats inside the frameworks: Spring does not call destroy callbacks for prototype beans; NestJS does not call lifecycle hooks for request-scoped providers and recommends singletons for performance; fx value groups have "random order"; .NET `ValidateOnBuild` defaults to on in Development only and does not validate open generics; Symfony has no scopes at all [14].

## 3. How each outcome is met: idiomatic Rust, and `di` 0.3

Status is graded strictly against `src/lib.rs` as of 2026-11-30: **provided**, **differently** (same outcome by another mechanism; *partial* when part of the outcome is missing), **planned** (names the step in `plans/di-core.md` or `plans/tracking.md`), **not planned**.

| # | Idiomatic Rust without a DI crate | `di` 0.3 | How, and what is missing | Step that would close the gap |
|---|---|---|---|---|
| O1 swap | Constructor parameter `T: Trait` or `Box/Arc<dyn Trait>`; `#[cfg(test)]` module swap; mockall (36.6M/90d) | **Differently, partial** | No resolution by interface. A test builds its own `Builder` with other mods, or a registration function takes the implementation as an argument its closures capture (`register(builder, sink)`, `examples/editor.rs`), or a patch overwrites a `Box<dyn T>` field the base crate exposes; two patches on one field: the last registered silently wins | "Dependencies other than the parent"; "Extension points, override, decoration" (replace by key) |
| O2 graph | Hand-written composition root `fn build_app(cfg) -> App`; builders; compile-time crates (nject, fundle, cgp) | **Differently, partial** | One `cx.create(parent)` runs every mod and nested creates, building a tree of add-ons, not a dependency graph: a constructor gets only `Cx` and `&mut P`; mods of one parent cannot reach each other | "Dependencies other than the parent" |
| O3 explicit | Parameters, context structs | **Partly met** | Registration is explicit code; shared things are captured by `Send + Sync` closures, no global needed. A missing registration is silent; `Scope::child` returns `None` both for "not registered" and "wrong type" | "Registration beyond explicit calls" (declared parent types, assemble report) |
| O4 self-registering modules | `pub fn register(&mut App)` (Bevy `Plugin`, axum `Router::merge`); inventory (50M/90d), linkme | **Differently, partial** | Each mod crate exports `#[track_caller] pub fn register(&mut Builder)`; the main crate calls each once, in order. No discovery from `cargo add`; a crate must not run the registration of one it builds on (duplicate child panics, duplicate patch runs twice) | "Registration beyond explicit calls" (manifest generator); keys make registration idempotent ("Extension points") |
| O5 singleton | Build in `main`, share `Arc<T>` or leaked `&'static`; `LazyLock`/`OnceLock`; axum `State` + `FromRef` | **Not provided** (plain Rust works with it) | Closures capture an `Arc<T>` the app built; the registry is not a place to fetch it from; no container-owned disposal | "Dependencies other than the parent" (borrow `&'c T` from a frozen container) |
| O6 scoped | A struct per unit of work owning its resources; `Drop`; per-request extractors (`FromRequestParts`) | **Differently, partial; the closest match** | With the unit as a parent type (`Request`, `Window`, `Job`), `cx.create` builds one child per mod; children drop newest first, then the parent; a constructor panic rolls back. Missing: (a) eager, all mods run at create; (b) scoped children cannot depend on each other; (c) consumers call `Scope::child::<C>()` with the concrete type, nothing is injected; (d) `Drop` gets the child alone, teardown needing the parent is an event the holder must emit; (e) `Scope` is neither `Send` nor `Sync`, so a scope held across `.await` makes the future `!Send`, and axum handler futures and `tokio::spawn` require `Send` [15]. A scope created and dropped between awaits is unaffected | "Cross-thread use" (moving a scope: +280/-108 lines as a mode); "Async constructors"; "Dependencies other than the parent" for (b) |
| O7 typed config | serde + config (24M/90d) or figment; clap `env`; garde | **Not provided** | Registration functions take arguments that closures capture | "Config per feature" (`tracking.md`, outside di-core) |
| O8 lifecycle | Sequential `main`; `Drop`; tokio-util `CancellationToken`; axum graceful shutdown | **Differently, per instance only** | Constructor = init, `Drop` = dispose, reverse order; events can model "before close". No app-level host lifecycle, phases, async teardown or timeouts | Async step (explicit `async fn shutdown`); app-level hooks: **not planned** |
| O9 multi-binding | `Vec<Box<dyn Trait>>` built in `main`; inventory/linkme slices | **Differently, partial** | An event runs every hook of every mod in registration order; shared-event arguments lend `&mut` buffers hooks collect into. No `Vec<&dyn Trait>` of children, no keys, priorities, disabling | "Extension points" (ordered keyed collections, before/after) |
| O10 decorate | Wrapper struct implementing the same trait; tower `Layer` | **Differently, partial** | A patch can wrap a parent field the base crate exposes; another mod's child cannot be decorated | "Extension points" (decoration stacks) |
| O11 validate | Manual wiring fails to compile | **Partial** | Compile time: event/parent mismatch, shared vs exclusive misuse, non-`Send` captures, registering after `build`. At registration (panic naming both call sites): duplicate child type, `Scope<X>` mistake, depth 0. Not checked: mod of a type nothing creates, missing registration, hook nobody emits | "Registration beyond explicit calls" (assemble phase) |
| O12 lazy | `OnceCell`/`LazyLock` fields | **Not provided, not planned** | Mods run eagerly; a child can hold a `OnceCell` itself. "Nothing costs until used" in the plan is a cost statement (1–6 ns for a type without mods) | — |
| O13 parameter threading | Context struct; extractors; `tokio::task_local!` | **Partial** | Hooks get the parent and their own state without extra parameters, but every behaviour function of a base crate takes `cx: Cx<'_>`: one parameter is threaded instead | "The registration signature" (context trait) reshapes it |
| O14 conditional | `if`/`#[cfg]`/Cargo features in `main`; features cannot express "A and B both present" ([rust-ecosystem.md](rust-ecosystem.md) §7) | **Plain code** | The main crate decides with `if`/`cfg` which `register` functions to call | Step 2 (join) and "Registration beyond explicit calls", in part |
| O15 default + override | Builder with defaults; `Option` fields | **Not provided** | A duplicate child type panics; pure patches stack | "Extension points" (replace by key, "never silent last-registration-wins") |
| O16 keyed | Newtypes; `HashMap<K, Box<dyn T>>` | **Not provided** | One child per type per parent; newtypes are the workaround | Keys in "Extension points" serve override, not lookup |
| O17 extend instances you do not own | No general idiom: Bevy components/observers, GPUI `observe_new`, hand-written fields | **Provided** (core of the crate) | The base crate stays unaware of mods; mods patch at creation, keep per-instance state, join events, are dropped before the parent. 37–39 ns create+drop with one child vs 10 ns bare (crate docs, Costs) | Done (step 1) |
| O18 async / fallible | `async fn new() -> Result<Self, E>` in `main` | **Not provided** | Constructors are synchronous and infallible | "Fallible constructors"; "Async constructors" |
| O19 mocking | mockall; trait generics | **Out of scope** | — | — |

Count (each row once): provided O17; differently or partial O1, O2, O3, O4, O6 (the closest match, for synchronous single-thread units), O8, O9, O10, O11, O13, O14; not provided but planned O7, O15, O18, and O5 by inference (the plan's frozen container for dependencies is not described as a home for app-wide instances); not planned O12, O16 (keys in "Extension points" identify contributions for override, not for lookup) and app-level O8. Step 2 (join), the next step in the plan, closes no row by itself; it contributes to O14 only.

Observed: crates aimed at a specific outcome are what Rust users download instead: mockall 36.6M, axum 182M, config 24M, inventory 50M over 90 days, against 38k for shaku, the most downloaded DI crate (crates.io API).

## 4. How comparable crates present themselves

### 4.1 DI crates

| Crate | Description | README opens with | Foreign vocabulary | Aimed at other languages | Guide | Stars |
|---|---|---|---|---|---|---|
| shaku | "Compile Time Dependency Injection for Rust" | one sentence, links to 3 guides, full example | Component "(aka singletons)", Provider "(aka transient)" | examples named `autofac_*`; axum/rocket/actix crates | `shaku::guide` doc module | 619 |
| nject | "Zero cost dependency injection module" | install, "Why nject?" (zero cost, compile time, benchmarks) | provider, injectable, module | — | README | 91 |
| cgp | "A language extension for Rust, with pluggable trait implementations at compile-time." | bold one-liner, "Still ordinary Rust…", links | component, provider, context | avoids "DI" except as keyword | website, tutorials | 254 |
| entrait | "Loosely coupled Rust application design made easy" | "Zero-cost loose coupling and inversion of control" | inversion of control, mock | "Philosophy" contrasts "Object-Oriented DI" | cargo-rdme README, blog | 106 |
| dill | "Runtime depenency injection library." [sic] | banner, then example, no prose | Transient/Singleton/Transaction | — | — | 34 |
| teloc | "Simple, compile-time DI framework for Rust" | "inspired by C# Dependency Injection Framework"; "What is DI?" | ServiceProvider, Transient/Singleton | **comparison table** vs shaku, waiter_di (2021) | README | 170 |
| rudi | "an out-of-the-box dependency injection framework" | example first | Singleton/Transient, Context | "inspired by Koin" | README | 98 |
| more-di | "Provides support for dependency injection (DI)" | links, features, lifetimes | whole .NET API (ServiceCollection, ServiceProvider); lib name `di` | .NET mirror | mdBook with "Design Tenets" | 31 |
| froodi | "An ergonomic Rust IoC container" | one-liner, "Purpose", features, quickstart | IoC container, App/Request scopes, finalizers | "Purpose" states when it fits | README | 23 |
| springtime-di | "…automatic component discovery and runtime autowiring." | — | Spring | Spring | — | 104 |

Sources: crates.io API and raw READMEs [16]. Inferred correlations (L–M, confounded by age, maintenance and framework integrations): crates that gloss foreign terms in their own vocabulary ("components (aka singletons)") sit above crates that copy a foreign API name for name (more-di, rudi, syrette, springtime-di: 22–104 stars, ≤28k downloads); the higher-adoption crates pitch what Rust users value (compile time, zero cost, no `dyn`); a guide outside the README does not by itself separate them (more-di has a polished book and 31 stars). No crate has a "coming from X" section.

### 4.2 Onboarding structures elsewhere in Rust

| Source | Structure | Content relevant here |
|---|---|---|
| [Microsoft, Rust for C#/.NET Developers](https://microsoft.github.io/rust-for-dotnet-devs/latest/) (mdBook) | chapter per C# topic; prose, C# block, Rust block | non-goal: "Discussion of design patterns and architectures"; no DI chapter |
| [Microsoft RustTraining, Rust for C# Programmers](https://microsoft.github.io/RustTraining/) [5] | "Migration Patterns" chapter: diagram C# pattern → Rust, paired code | "Dependency Injection → Constructor Injection + Traits"; `services.AddScoped<IUserRepository, UserRepository>()` vs `struct UserService<R: UserRepository>` |
| [Rust for Java Programmers](https://zcg.github.io/RustTraining/java-book/) (fork; authorship L) | Spring → Rust mapping table; "translates cleanly" / "needs redesign" | "Where Java Developers Commonly Overbuild: recreating dependency injection containers before understanding ownership" |
| [corrode, TypeScript to Rust](https://corrode.dev/learn/migration-guides/typescript-to-rust/) | tool table, language table, paired code, npm → crate table | no DI |
| winnow [`_topic::nom`](https://github.com/winnow-rs/winnow/blob/main/src/_topic/nom.rs) | doc-only modules behind `unstable-doc`, built on docs.rs | "search in the docs for the name of the `nom` combinator… where names diverge, a doc alias exists"; 83 `#[doc(alias)]` in 0.7.13 (latest is 1.0.5, not counted), e.g. `literal` aliased `tag`, `bytes`, `just` |
| clap [`_tutorial`, `_cookbook`, `_faq`](https://github.com/clap-rs/clap/blob/master/src/lib.rs) | doc-only modules behind `unstable-doc` | leading underscore marks docs-only |
| jiff [`_documentation::comparison`](https://github.com/BurntSushi/jiff/blob/master/COMPARE.md) | COMPARE.md included as a module, doc-tested | "facts of comparison", admits "incomplete and biased" |
| sqlx [README](https://github.com/launchbadge/sqlx/blob/main/README.md) | "SQLx is not an ORM!" | names the expected category, rejects it, says what it does instead |
| [Tokio tutorial](https://tokio.rs/tokio/tutorial) | "When not to use Tokio" | each limit points to the alternative (rayon, blocking reqwest) |
| [axum 0.8.9 docs](https://docs.rs/axum/0.8.9/axum/index.html#sharing-state-with-handlers) | "Sharing state with handlers": four ways, each with its downside | recommends `State` (type safe) over extensions ("runtime errors"); `FromRef` substates; what web migrants use instead of DI |
| Bevy | no official Unity/Godot page found (M) | "Migration Guides" cover Bevy versions only |

Recurring structures (inferred): a concept table "your term → Rust direction → note"; paired code; "what does not translate" lists; a negative-identity heading; "when not to use"; doc aliases carrying the old names; fact-only comparison.

### 4.3 The idiomatic-Rust case a migrant will read alongside

- DI is constructor parameters; generics give static dispatch [5][7]. jmmv notes a cost: a public trait forces the types in its signatures to be public.
- OOP object graphs need `Box`/`Arc` and reference counting in Rust; "These OOP patterns just don't tend to fit well with Rust" [17]; entrait README "Philosophy".
- Pass dependencies at the call site, which "sometimes works with lifetimes better"; it "has little to do with enterprise DI" [8].
- Lookups keyed by type turn compile errors into runtime errors (axum on extensions).
- The Rust Design Patterns book has no DI chapter; its "Deref polymorphism" anti-pattern exists, and `Scope<P>: Deref<Target = P>` uses `Deref` in the smart-pointer sense, as `Rc` does [18].
- `research/attach-static` showed `di`'s static form equals hand-written code: the plain-Rust alternative to `di` is an app-owned struct with one field per mod, filled at every create site ([attach-design.md](attach-design.md), [attach-candidates.md](attach-candidates.md)).

### 4.4 Term collisions

| Term | Collision |
|---|---|
| `di` (crate name) | more-di's lib name is `di` (`use di::*`); web snippets with `use di::` may mean it; an app with both renames one in `Cargo.toml` |
| "mod" | Rust's `mod` keyword, in prose ("mod crate" vs module) and rustdoc search; `modding` keyword pulls game tooling |
| `Scope` | .NET `IServiceScope`, Autofac lifetime scope, Spring scopes: things services are resolved from; `di`'s `Scope` resolves nothing |
| "plugin" | a whole unit of app composition in Bevy and Tauri; dynamic loading in forum usage; the `plugin` crate (0.2.6, 2015, 2.6M downloads, "Lazily evaluated, order-independent plugins for extensible types", typemap-based, no events or lifetime ownership) |
| "extension" | `http::Extensions`/axum `Extension`: values keyed by type on a host, close to a child |

## 5. Discoverability mechanisms on crates.io and docs.rs

| Mechanism | What it does (observed) | Limits |
|---|---|---|
| `keywords` | search weight B; keyword page per keyword; lib.rs uses them for categorising | max 5; ASCII, ≤20 chars, start alphanumeric, letters/digits/`_`/`-`/`+` [19] |
| `categories` | category pages; lib.rs and crates.io browsing | max 5; exact slugs from [crates.io/category_slugs](https://crates.io/category_slugs); none for DI/IoC/plugins |
| `description` | search weight C; the line shown in every result list | free text |
| README | search weight D (re-indexed on publish); shown on crates.io; lib.rs scores its length and quality | |
| Exact name | always ranked first, always inside the candidate set | |
| Crate-level docs | docs.rs front page; the first paragraph is the summary shown in docs.rs and lib.rs listings | |
| `#[doc(alias)]` | item found in rustdoc search under the alias | no quotes, no leading/trailing space, inner ASCII spaces allowed; several via `alias("a", "b")` [20]. Tested on stable 1.100: aliases with spaces and mixed case on a `pub mod`, a struct and a method compile without warnings and land in the search index. An alias equal to the item's own name is a hard compile error, in `cargo build` as well as `cargo doc`: ``error: `#[doc(alias = "get"]` is the same as the item's name`` (observed 2026-11-30). Aliases only affect the rustdoc search box of the crate's own docs, not crates.io, lib.rs or web search |
| Doc-only module | plain `pub mod guide` (shaku) is doc-tested by `cargo test` and part of the API path; `#[cfg(feature = "unstable-doc")] pub mod _guide` plus `[package.metadata.docs.rs] features = ["unstable-doc"]` (clap, winnow) keeps it off the API but needs CI to test with the feature | |
| `#[doc = include_str!("../docs/x.md")]` | Markdown that GitHub renders and rustdoc doc-tests (jiff) [21] | intra-doc links do not resolve on GitHub |
| README doctest | `#[doc = include_str!("../README.md")] #[cfg(doctest)] pub struct ReadmeDoctests;` runs README code blocks as doctests [22] | |
| Foreign-language blocks in docs | a block tagged `csharp` or `java` is not compiled as a doctest (tested on stable 1.100) | highlighting is the browser's |
| `examples/` | shown on GitHub and in the crates.io source; not rendered by docs.rs | |
| Scraped examples | still unstable (`-Zrustdoc-scrape-examples`; docs.rs needs `cargo-args`) [23] | |
| cargo-rdme 2.2.3 | generates the README from crate docs; `--check` for CI | intra-doc links need a pinned nightly; README mirrors long crate docs |
| mdBook 0.5.4 | separate book; `mdbook test` needs `-L target/debug/deps` | separate toolchain and hosting |
| GitHub topics, repo description | GitHub topic pages and search; the `di` repository has no topics at all (observed through a generic search, §1.2) | |
| Default version | crates.io shows and searches the default version: the highest non-yanked release that is not a pre-release (`default_versions.rs` in crates.io). A `0.3.0-alpha.1` would leave 0.1.2 as what the page shows; a plain `0.3.0` replaces it | |
| Small queries | the candidate limit only bites when a query has more than 1,000 matches. Queries under it on 2026-11-30: `dependency-injection` 401, `ioc` 508, `di container` 512, `ioc container` 194; just over it: `inversion of control` 1,146 (cutoff 11). Every query term has to be somewhere in the tsvector, so `di container` and `ioc container` reach `di` only if "container" appears in its keywords, description or README. Queries far over it: `dependency injection` 7,841, `inject` 10,933, `plugin system` 6,792, `plugin hooks` 2,721, `hooks` 14,228, `lifecycle` 12,065, `service container` 12,108 | |
| blessed.rs | curated list; no DI section, no DI crate | editorial |

## Sources

1. crates.io API `/api/v1/crates/di` and `docs.rs/di`, fetched 2026-11-30.
2. crates.io source: [search.rs](https://github.com/rust-lang/crates.io/blob/main/src/controllers/krate/search.rs), [krate.rs](https://github.com/rust-lang/crates.io/blob/main/crates/crates_io_database/src/models/krate.rs), migration `20160219125609_dumped_migration_105`, [publish.rs](https://github.com/rust-lang/crates.io/blob/main/src/controllers/krate/publish.rs), [default_versions.rs](https://github.com/rust-lang/crates.io/blob/main/crates/crates_io_database/src/models/default_versions.rs). No later migration in the repository's migration list is named for search, tsvector or keywords beyond `fix_keywords` (2017), `trigger_search_reindex_less` (2018, changes only when the trigger fires) and `change_keywords_to_text` (2019); the 2016 weights are taken to still hold (M–H).
3. crates.io API `/api/v1/crates?q=…`, `/api/v1/crates/<name>`, `/api/v1/keywords/<kw>`, `/reverse_dependencies`, 2026-11-30.
4. Stack Exchange API: tag info and tag intersections for `dependency-injection`, top-voted questions, 2026-11-30.
5. [Microsoft RustTraining](https://microsoft.github.io/RustTraining/), Rust for C# Programmers, "Migration Patterns and Case Studies".
6. [blessed.rs/crates](https://blessed.rs/crates), grepped for inject, shaku, IoC.
7. [jmmv, Rust traits and dependency injection (2022-04-22)](https://jmmv.dev/2022/04/rust-traits-and-dependency-injection.html).
8. [matklad, Call Site Dependency Injection (2020-12-28)](https://matklad.github.io/2020/12/28/csdi.html).
9. crates.io API `/api/v1/categories`, 2026-11-30.
10. [RFC 1824, crates.io default ranking](https://rust-lang.github.io/rfcs/1824-crates.io-default-ranking.html).
11. [lib.rs/about](https://lib.rs/about); lib.rs search, keyword and crate pages, 2026-11-30.
12. [Rust API Guidelines checklist](https://rust-lang.github.io/api-guidelines/checklist.html).
13. [Chromium third_party/rust review checklist](https://chromium.googlesource.com/chromium/src/+/HEAD/third_party/rust/OWNERS-review-checklist.md), [Fuchsia external crate review](https://fuchsia.dev/fuchsia-src/development/languages/rust/external_crates/review), [Mozilla websec rust checklist](https://github.com/mozilla-services/websec-check/blob/master/rust.md).
14. Spring: [beans intro](https://docs.spring.io/spring-framework/reference/core/beans/introduction.html), factory-scopes, factory-nature, [Boot external config](https://docs.spring.io/spring-boot/reference/features/external-config.html). Guice: [README](https://raw.githubusercontent.com/google/guice/master/README.md), [Motivation](https://github.com/google/guice/wiki/Motivation). Android: [DI guide](https://developer.android.com/training/dependency-injection), [Hilt](https://developer.android.com/training/dependency-injection/hilt-android), [Dagger dev guide](https://dagger.dev/dev-guide/). .NET: [DI overview](https://learn.microsoft.com/en-us/dotnet/core/extensions/dependency-injection), service lifetimes, [ValidateOnBuild](https://learn.microsoft.com/en-us/dotnet/api/microsoft.extensions.dependencyinjection.serviceprovideroptions.validateonbuild), [options](https://learn.microsoft.com/en-us/dotnet/core/extensions/options). NestJS: [injection scopes](https://docs.nestjs.com/fundamentals/injection-scopes), custom providers, lifecycle events, dynamic modules. [Angular DI](https://angular.dev/guide/di). [Laravel 13 container](https://laravel.com/docs/13.x/container). FastAPI: [dependencies](https://fastapi.tiangolo.com/tutorial/dependencies/), dependencies with yield, [testing dependencies](https://fastapi.tiangolo.com/advanced/testing-dependencies/). [python dependency-injector](https://python-dependency-injector.ets-labs.org/introduction/di_in_python.html). Go: [fx](https://uber-go.github.io/fx/), [pkg.go.dev fx](https://pkg.go.dev/go.uber.org/fx), [wire README](https://github.com/google/wire/blob/main/README.md). SO "Why does one use dependency injection?" (question 14301389), top two answers. Registry versions from Maven Central, NuGet, npm, Packagist, PyPI and the Go proxy, 2026-11-30.
15. [axum `Handler`](https://docs.rs/axum/latest/axum/handler/trait.Handler.html), [`tokio::spawn`](https://docs.rs/tokio/latest/tokio/task/fn.spawn.html); `Scope` thread rules in the `src/lib.rs` crate docs, section Phases.
16. READMEs: [shaku](https://github.com/AzureMarker/shaku), [nject](https://github.com/nicolascotton/nject), [cgp](https://github.com/contextgeneric/cgp), [entrait](https://github.com/audunhalland/entrait), [dill](https://github.com/kamu-data/dill-rs), [teloc](https://github.com/p0lunin/teloc), [rudi](https://github.com/ZihanType/rudi), [more-di](https://github.com/commonsensesoftware/more-rs-di); froodi and ferrunix via `crates.io/api/v1/crates/<c>/<v>/readme`; GitHub API for stars.
17. [Halland, Testability: reimagining OOP design patterns in Rust (2022-04-30)](https://audunhalland.github.io/blog/testability-reimagining-oop-design-patterns-in-rust).
18. [Rust Design Patterns, SUMMARY](https://github.com/rust-unofficial/patterns/blob/main/src/SUMMARY.md).
19. [Cargo manifest reference](https://doc.rust-lang.org/cargo/reference/manifest.html); `Keyword::valid_name` in crates.io.
20. [rustdoc advanced features, doc alias](https://doc.rust-lang.org/rustdoc/advanced-features.html).
21. [rustdoc, the doc attribute](https://doc.rust-lang.org/rustdoc/write-documentation/the-doc-attribute.html).
22. [rustdoc, documentation tests, `cfg(doctest)`](https://doc.rust-lang.org/rustdoc/write-documentation/documentation-tests.html).
23. [rustdoc, scraped examples](https://doc.rust-lang.org/rustdoc/scraped-examples.html).
