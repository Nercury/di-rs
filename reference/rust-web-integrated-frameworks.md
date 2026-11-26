# Integrated Rust web frameworks vs. the Symfony composition model

Scope: batteries-included and DI-centric Rust web frameworks (Rocket, Loco, Pavex, Cot, summer-rs (formerly spring-rs), Leptos, Dioxus fullstack, Topcoat, autumn-web, Shuttle, plus Rwf, Tuono and two small DI-centric entrants), measured against Symfony's registry, container, bundle and resource model. Minimal routers (axum, actix-web, ...) are in [rust-web-minimal-frameworks.md](rust-web-minimal-frameworks.md).

As of: 2026-11-25. Rust stable 1.100.0. Rocket 0.5.4 / 0.6.0-rc.1, Loco 1.3.1, Pavex 0.2.10 (docs and code read from `main` @ `6303881`, 2026-10-14), Cot 0.8.0, summer-rs 0.7.x (`summer` 0.7.2, `summer-web` 0.7.3), Leptos 0.8.23 / 0.9.0-rc1, Dioxus 0.7.10 / 0.8.0-alpha.3, Topcoat 0.12.1, autumn-web 0.11.0 (crate source; the files read match tag `v0.11.0` @ `cc4a0af`, where the docs were read), Shuttle (`shuttle-runtime` 0.57.0, archived), Rwf 0.2.1, Tuono 0.19.7, Reinhardt 0.3.25 / 0.4.0-alpha.22, Roadster 0.9.0-alpha.9.

Symfony terms used below (bundle, Flex recipe, compiler pass, tag, decoration, configuration tree) are defined in [symfony-composition.md](symfony-composition.md); resource override and container compilation in [symfony-assets-and-performance.md](symfony-assets-and-performance.md).

## Key findings

- **Of the frameworks checked, only Pavex validates the whole dependency graph before the app runs.** It is a code generator: it reads rustdoc JSON (nightly-only), checks the graph, and emits plain Rust with no container at runtime. Missing constructors, cycles, lifecycle violations and borrow-checker conflicts are reported at build time.
- **Pavex has had no release in 12 months, and its activation service is unreachable.** The last release is 0.2.10 (2025-11-10). The README still says "closed beta", the CLI needs an activation key for `pavex new`/`pavex generate`, `pavex.dev` now redirects to GitHub, and the activation hosts `api.pavex.dev` and `console.pavex.dev` do not resolve (checked 2026-11-25).
- **summer-rs (spring-rs was renamed at 0.5.0, March 2026) is closest to Symfony/Spring in vocabulary.** It has plugins, components, `Configurable` config prefixes, an event bus and prototype services. Underneath is a runtime `TypeId → Arc<dyn Any>` map with string-named plugin dependencies, and errors are panics at startup or 500 responses at request time.
- **"Install the crate and it works" exists only in pieces.** Pavex `from![*]` makes services from dependencies available. Topcoat `discover()` collects pages and routes from dependencies. summer-rs, Leptos and Dioxus use `inventory` for components, routes and server functions; the mechanics and caveats of link-time registration are in [rust-ecosystem.md](rust-ecosystem.md). Even this needs the app to name each dependency crate in code (`use dep as _;`): a crate listed only in `Cargo.toml` is not linked, and its `inventory` items are silently missing (measured on Windows MSVC in all profiles in [research/registration](../research/registration)). autumn-web edits source instead: `autumn plugin add` writes a first-party plugin's dependency and its `.plugin(..)` call and prints the config it still needs, and `autumn plugin remove` takes both out. No framework checked registers routes, services, middleware, config and resources as one unit from the dependency alone; an autumn-web `Plugin` bundles most of them, but still needs the `.plugin(..)` line, loads its own config, and ships nothing the app can override.
- **None of the frameworks checked has tag-style collections that users can define, or decoration.** Override is either "last registration wins" (Pavex constructors, Rocket singleton fairings, Loco `SharedStore`, Cot static files, autumn-web `with_<subsystem>` slots) or forbidden (Rocket `manage`, summer-rs components panic on duplicates). autumn-web adds a third rule: a second plugin with an already registered `name()` is skipped with a warning, so the first wins. Its interceptors wrap mail, jobs, DB checkouts, channels and OAuth HTTP calls, but each is one slot, "installs, not a stack".
- **No framework checked documents a runtime override chain for resources shipped by dependencies.** The one implicit case is Cot's static-file map, where a later-registered app's file silently replaces an earlier one. autumn-web documents one fixed case: its bundled htmx yields to a copy the app vendors into `static/` with `autumn assets`. Templates are compiled in (Cot/Askama, Topcoat `view!`) or come from a single app directory (Rocket, Loco). The newer answer is to *vendor* sources into the app: the Topcoat UI registry (with a 3-way merge on update), Dioxus `dx components add`, and Loco generator templates.
- **Rocket was revived:** 0.5.2 shipped on 2026-10-23 (the first release since 2024-05) and 0.6.0-rc.1 on 2026-11-21. **Shuttle's platform shut down**: its repo is archived and Pro projects were stopped on 2026-01-16. **Topcoat** (Tokio team, announced 2026-07-22) and **autumn-web** (first release 2026-03-26) are the 2026 newcomers. autumn-web has more 90-day downloads (140k against 124k) but 11 GitHub stars against Topcoat's 7.3k, and one crates.io account published it and all 48 of its reverse dependencies.

## Status snapshot

Download counts are crates.io `recent_downloads` (last 90 days), queried 2026-11-25.

| Framework | Latest stable (date) | Pre-release | 90-day downloads | 2026 activity / status |
|---|---|---|---|---|
| Rocket | 0.5.4 (2026-11-19) | 0.6.0-rc.1 (2026-11-21) | 2.19M | Revived; 0.5.2 on 2026-10-23 was the first release since 0.5.1 (2024-05-23) |
| Loco (`loco-rs`) | 1.3.1 (2026-11-06) | — | 172k | 1.0.0 published 2026-07-29 (Sea-ORM 2.0); 1.1–1.3 since |
| Pavex | 0.2.10 (2025-11-10) | — | 2.1k | Commits until 2026-05-03 plus one on 2026-10-14; no release in 12 months; "closed beta" |
| Cot | 0.8.0 (2026-11-09) | — | 3.3k | 0.5 → 0.8 in 2026; 0.8 removed the axum dependency (uses hyper directly) |
| summer-rs | `summer` 0.7.2 (2026-10-17) | — | 2.1k | Renamed from spring-rs at 0.5.0; last `spring` 0.4.8 (2026-01-13) |
| Leptos | 0.8.23 (2026-10-31) | 0.9.0-rc1 (2026-10-31) | 2.11M | Active |
| Dioxus | 0.7.10 (2026-07-30) | 0.8.0-alpha.3 (2026-10-16) | 1.50M | Active |
| Topcoat | 0.12.1 (2026-11-10) | (all 0.x, "experimental") | 124k | Repo created 2026-04-03; 7.3k GitHub stars |
| autumn-web | 0.11.0 (2026-11-19) | (all 0.x, "pre-`1.0`") | 140k | 11 releases, 0.1.0 (2026-03-26) to 0.11.0; repo created 2026-03-21, 11 GitHub stars; it and all 48 reverse dependencies published by one account |
| Shuttle | `shuttle-runtime` 0.57.0 (2025-09-11) | — | 98k | Repo archived; "Shuttle is ceasing operations" |
| Rwf | 0.2.1 (2024-12-05) | — | 0.3k | Commits Jan/Apr 2026; README: "beta" |
| Tuono | 0.19.7 (2025-05-25) | — | 0.3k | `main` last commit 2025-07-23 |
| Reinhardt (`reinhardt-web`) | 0.3.25 (2026-10-20) | 0.4.0-alpha.22 | 2.5k | Small (28 stars) |
| Roadster | 0.8.1 (2025-08-05) | 0.9.0-alpha.9 (2026-11-04) | 0.2k | Small (32 stars) |

## Yardstick

| Symfony concept | Meaning used in this doc |
|---|---|
| Registry / auto-registration on install | Adding the package registers its feature (Flex writes `config/bundles.php`) |
| Conditional bridges | Wiring that activates only when two features coexist (bridge packages, `willBeAvailable()`, prepend extensions) |
| Contracts | Interface packages; the container binds an interface to an implementation |
| Tag-style extension points | Services tagged by any package and collected by a consumer (tags + compiler passes, tagged iterators) |
| Decoration / override | Replacing a service by id, or wrapping the previous one (`decorates:`) |
| Layered config with validation | A per-bundle config tree that merges files, environments and env vars, then normalizes and validates them |
| Resource override | The app overrides templates, translations or assets a bundle ships (`templates/bundles/<Bundle>/...`) |
| Environment-specific features | Bundles or config enabled per environment (`['dev' => true]`, `when@prod`) |
| Container validated before serving | Container compilation fails on missing or invalid references before any request is served |

---

## Pavex (deep dive)

### Model

Pavex calls itself a transpiler ([ARCHITECTURE.md](https://github.com/LukeMathWalker/pavex/blob/main/ARCHITECTURE.md)). A project is a workspace of three crates ([project structure](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/project_structure/index.md)):

| Crate | Role |
|---|---|
| `app` (lib) | Annotated components plus `fn blueprint() -> Blueprint` |
| `server_sdk` (lib) | **Generated** by `pavex generate`; "Don't touch the generated code" |
| `server` (bin) | `main`, telemetry, integration tests; calls `ApplicationState::new` and `run` |

The pipeline works like this:

1. A generator binary (`app/src/bin/bp.rs` in the [`pavex new` template](https://github.com/LukeMathWalker/pavex/blob/main/compiler/pavexc_cli/template/app/src/bin/bp.rs)), run by `cargo px` before `server_sdk` compiles, builds the `Blueprint` value and serializes it to `blueprint.ron`.
2. `pavex_cli_client` invokes `pavex generate`.
3. `pavexc` builds rustdoc JSON for every crate involved and resolves the signatures of all registered callables.
4. It writes `server_sdk/src/lib.rs`.

rustdoc JSON is still nightly-only ([rust-lang/rust#76578](https://github.com/rust-lang/rust/issues/76578)): rustdoc 1.100.0 rejects `--output-format=json` unless `-Z unstable-options` is passed ([librustdoc/config.rs#L467](https://github.com/rust-lang/rust/blob/1.100.0/src/librustdoc/config.rs#L467)), and stable rejects `-Z`. Local observation, 2026-11-25, Windows MSVC, a one-file crate in a temp directory outside this repository:

- `rustdoc +stable --edition 2021 --crate-type lib --output-format json -o out lib.rs` (rustdoc 1.100.0, `0ef1bc386`) exits 1 with `error: the -Z unstable-options flag must be passed to enable --output-format=json for documentation generation (see https://github.com/rust-lang/rust/issues/76578)`.
- Adding `-Z unstable-options` exits 1 with ``error: the option `Z` is only accepted on the nightly compiler``.
- With `+nightly` (1.102.0-nightly, `6905905bb`, 2026-11-19), the `-Z unstable-options` command writes `out/lib.json`.

Nightly is used only for analysis; the generated code builds on stable. `main` pins `DEFAULT_DOCS_TOOLCHAIN = "nightly-2026-05-01"` ([pavexc/src/lib.rs](https://github.com/LukeMathWalker/pavex/blob/main/compiler/pavexc/src/lib.rs)). A build script cannot run `cargo` ([cargo#6412](https://github.com/rust-lang/cargo/issues/6412)), so builds go through the `cargo-px` wrapper. JSON docs of third-party crates are cached per user in SQLite.

### Modularity unit and registration

The unit is the **annotated item**: `#[singleton]`, `#[request_scoped]`, `#[transient]`, `#[prebuilt]`, `#[config(key = ..)]`, `#[error_handler]`, `#[error_observer]`, `#[pre_process]`, `#[post_process]`, `#[wrap]`, `#[get]`/`#[route]`. Methods need `#[pavex::methods]` on the `impl` block. Each attribute generates a strongly typed constant (the component id, e.g. `USER_EXTRACT`). Passing it to the wrong `Blueprint` method does not compile. Ids are unique per crate, not globally ([component ids](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/attributes/component_id.md)).

Annotated items do nothing until they are registered ([`Blueprint::import`](https://github.com/LukeMathWalker/pavex/blob/main/runtime/pavex/src/blueprint/blueprint.rs)):

| Call | Brings in |
|---|---|
| `bp.import(from![crate])` / `from![crate::a]` | Constructors, error handlers, config types and prebuilt types of the crate or module |
| `bp.import(from![pavex_session, pavex_session_sqlx])` | The same, from **direct** dependencies |
| `bp.import(from![*])` | The current crate **and all direct dependencies** |
| `bp.routes(from![crate])` / `bp.route(ID)` | Routes |
| `bp.wrap` / `pre_process` / `post_process` / `error_observer` | Middleware and observers, one at a time; **order is significant** |

```rust
pub fn blueprint() -> Blueprint {
    let mut bp = Blueprint::new();
    bp.import(from![crate, pavex, pavex_session, pavex_session_sqlx::postgres]);
    bp.post_process(FINALIZE_SESSION);        // must run before the next one;
    bp.post_process(INJECT_RESPONSE_COOKIES); // a wrong order fails code generation
    bp.prefix("/api").routes(from![crate]);
    bp
}
```

With `from![*]`, adding a crate to `Cargo.toml` makes its constructors, config and error handlers *available*. They are invoked only if something in the graph needs their output. Routes and middleware from a dependency still need explicit registration: the session crates require the app to add `FINALIZE_SESSION` and `INJECT_RESPONSE_COOKIES` itself ([sessions installation](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/sessions/installation.md)).

### Constructors: lifecycles, async, fallibility, borrowing

| Kind | When built | Where it lives | Notes |
|---|---|---|---|
| Singleton | At most once, inside `async ApplicationState::new(config, prebuilt...)` | Field of the generated `ApplicationState` | Must be `Send + Sync` if used at runtime; cannot depend on request-scoped values; cannot have non-`'static` lifetime parameters |
| Request-scoped | At most once per request | Local variable in the generated per-route functions | Shared by `&` or moved |
| Transient | Every time it is needed | Local variable | e.g. a DB connection taken from a pool |
| Prebuilt | Supplied by the caller of `ApplicationState::new` | Discarded after startup, or stored as a singleton | Equivalent to a Symfony synthetic service ([prebuilt types](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/dependency_injection/prebuilt_types.md)) |
| Config | Deserialized into the generated `ApplicationConfig` | Treated as a singleton | See [Configuration](#configuration) |
| Framework primitive | Always available | — | `RequestHead`, `RawIncomingBody`, `RawPathParams`, `AllowedMethods`, `ConnectionInfo`; their construction cannot be customized |

Source: [constructors](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/dependency_injection/constructors.md), [framework primitives](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/dependency_injection/framework_primitives.md).

- **Async:** constructors, handlers, middleware, error handlers and observers can all be `async fn`; the generated code `.await`s them.
- **Fallible:** a constructor may return `Result<T, E>`.
  - For request-scoped and transient constructors, `E` goes to a specific error handler (it takes `&E`, must be infallible, may inject other components). If none is registered, the fallback handler for `pavex::Error` runs; by default that is `pavex::Error::to_response()`.
  - Error observers then receive `&pavex::Error`, in registration order. An observer only sees errors from routes and middleware registered *after* it ([errors](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/errors/index.md), [error observers](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/errors/error_observers.md)).
  - A fallible singleton needs no handler. Its error becomes a variant of the generated `ApplicationStateError` enum, returned from `ApplicationState::new` at startup.
- **Borrowing:** constructors may take `&T`, but not `&mut T`, because their invocation order is not guaranteed. Handlers and pre/post-processing middleware may take `&mut T`. Pavex orders calls to satisfy the borrow checker. It inserts `.clone()` only for types marked `CloningPolicy::CloneIfNecessary` (`#[singleton(clone_if_necessary)]` or `.cloning(..)`); otherwise it reports an error.
- **Borrowed types:** injected types may carry lifetimes that borrow other components. The UI test [`elided_lifetimes_are_handled`](https://github.com/LukeMathWalker/pavex/blob/main/compiler/ui_tests/dependency_injection/elided_lifetimes_are_handled/src/lib.rs) accepts a transient `Generic<'a>(&'a A)` built from a singleton `A`. No `Arc` is needed for that sharing.
- **Generics:** only *output-driven* generic parameters on constructors are allowed. Trait bounds on generic parameters are ignored by the analysis, so bound errors surface only when rustc compiles the generated crate. "Naked" generic outputs (`fn f<T>() -> T`) are rejected ([limitations](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/dependency_injection/limitations.md), [generics](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/dependency_injection/generics.md)).

### What code generation produces

Below is an excerpt from the expected output of the UI test [`app_builder`](https://github.com/LukeMathWalker/pavex/blob/main/compiler/ui_tests/app_builder/expectations/app.rs), abridged. The test defines a singleton `HttpClient` (`clone_if_necessary`), a prebuilt `Config`, a fallible async request-scoped `extract_path`, and a transient `logger`.

```rust
pub struct ApplicationState { pub http_client: app::HttpClient }
impl ApplicationState {
    pub async fn new(_app_config: crate::ApplicationConfig, v0: app::Config)
        -> Result<crate::ApplicationState, crate::ApplicationStateError> { /* calls app::http_client(v0) */ }
}
// Router::route: matchit::Router<u32> → match on route id, then on method
&pavex::http::Method::GET => route_1::entrypoint(state.http_client.clone(), request_head).await,
// mod route_1
async fn handler(v0: pavex::request::RequestHead, v1: app::HttpClient) -> pavex::Response {
    let v2 = app::extract_path(v0).await;
    let v3 = match v2 {
        Ok(ok) => ok,
        Err(v3) => return {
            let v4 = app::logger();                              // transient, built for the error path
            let v5 = app::handle_extract_path_error(&v3, v4);    // error handler with DI
            <pavex::Response as pavex::IntoResponse>::into_response(v5)
        },
    };
    let v4 = app::logger();
    let v5 = app::stream_file(v3, v4, v1);
    <pavex::Response as pavex::IntoResponse>::into_response(v5)
}
```

What the generated code shows:

- One `Arc<ServerState>` (router plus `ApplicationState`) is shared by connections. There is no type map, no `TypeId` lookup and no `dyn` for DI per request.
- The `.clone()` exists only because the handler takes `HttpClient` by value and the type allows cloning. A `&HttpClient` parameter would be passed as a borrow.
- Middleware chains become `Next0 { s_0, .., next: fn(..) -> T }` structs that carry request-scoped values between stages. A minimal example is [user_middleware/server_sdk](https://github.com/LukeMathWalker/pavex/blob/main/docs/examples/dependency_injection/user_middleware/server_sdk/src/lib.rs).
- `pavex generate --check` (used in CI) verifies that the committed SDK is up to date. `--diagnostics <path>` dumps graph diagnostics.

### Errors reported at build time

Source: [UI tests](https://github.com/LukeMathWalker/pavex/tree/main/compiler/ui_tests) and [constructibles.rs](https://github.com/LukeMathWalker/pavex/blob/main/compiler/pavexc/src/compiler/analyses/constructibles.rs).

| Category | Example diagnostic |
|---|---|
| Missing dependency | "I can't find a constructor for `std::path::PathBuf`" (help: register a constructor, or mark it prebuilt) |
| Cycle | "The dependency graph cannot contain cycles, but I just found one!", followed by the cycle path |
| Borrow conflict | "I can't generate code that will pass the borrow checker *and* match the instructions in your blueprint": two by-value consumers without a clone policy, moves while borrowed, or `&mut` conflicts |
| Lifecycle | "Singletons can't depend on request-scoped components"; non-`'static` singletons |
| Required traits | A singleton used at runtime that is not `Send` or `Sync`; a config type, or a component marked `clone_if_necessary`, that is not `Clone` |
| Singleton ambiguity | "You can't register multiple constructors for the same singleton type" across blueprint scopes: a nested blueprint overriding a parent's singleton, or the same singleton constructor registered in sibling blueprints (within one blueprint the later registration simply replaces the earlier one) |
| Config | "Each configuration type must have a unique key"; invalid keys; unused config (lint) |
| Error plumbing | Error handler registered for an infallible constructor; fallible error handler; observer depending (directly or transitively) on a fallible non-singleton constructor; fallible singletons are allowed |
| Middleware shape | Wrapping middleware without `Next`; post-processing without a `Response` input; wrong order of dependent post-processors |
| Router | Path, method or domain conflicts; invalid paths; ambiguous fallbacks |
| Generics | Input-driven generics; naked generic outputs |
| Lints | Unused constructor, config or prebuilt (warnings that can be allowed) |

Pavex ignores trait bounds on generic parameters; those errors come from rustc on the generated code ([limitations](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/dependency_injection/limitations.md)). The only trait requirements it checks itself are the fixed ones in the "Required traits" row (UI tests `trait_constraints_on_runtime_singletons`, `config_must_be_clone`, `cloning_if_necessary_requires_clone`). A singleton constructor that fails at startup surfaces as `ApplicationStateError` at runtime.

### Configuration

- A type annotated `#[pavex::config(key = "pool")]` (requires `Debug + Clone + Deserialize`) in **any imported crate** becomes a field of the generated `ApplicationConfig`.
- Duplicate keys for different types are a build error. `bp.config(ID).default_if_missing().include_if_unused()` adjusts a single entry.
- `ConfigLoader` merges sources in precedence order: `PX_{KEY}__{FIELD}` env vars, then `{configuration_dir}/{profile}.yml`, then `base.yml`. The profile comes from `PX_PROFILE` via a user `ConfigProfile` enum ([loading](https://github.com/LukeMathWalker/pavex/blob/main/docs/guide/configuration/loading.md)).
- Validation is serde deserialization only.

### Composition across crates

- **Nesting:** `bp.nest(sub)`, `bp.prefix("/x").nest(sub)`, `bp.domain(..)`. Constructors registered in a nested blueprint are private to it. Parents' constructors are inherited. A nested registration takes precedence over the parent's, *except for singletons*, which must be registered exactly once in a common ancestor ([nesting.rs, "Precedence"](https://github.com/LukeMathWalker/pavex/blob/6303881d328f85012823ae66a514521e036be030/runtime/pavex/src/blueprint/nesting.rs#L142)).
- **Override in one blueprint:** the later registration for a type wins (UI test [`the_latest_registered_constructor_takes_precedence`](https://github.com/LukeMathWalker/pavex/tree/main/compiler/ui_tests/blueprint/constructors/the_latest_registered_constructor_takes_precedence)). There is no decoration: a constructor of `T` that takes `T` is a cycle.
- **Kits:** 0.1.x had `pavex::kit::ApiKit`, a struct of `Option<Constructor>` fields that could be swapped or disabled before `register(&mut bp)` ([docs.rs 0.1.80](https://docs.rs/pavex/0.1.80/pavex/kit/struct.ApiKit.html)). 0.2.1 (published to crates.io on 2025-07-25; its CHANGELOG entry is dated 2025-03-22, the day 0.1.80 shipped; there is no 0.2.0 on crates.io) replaced manual paths with annotations and imports ([CHANGELOG](https://github.com/LukeMathWalker/pavex/blob/main/CHANGELOG.md)); the `kit` module is gone and first-party constructors come from `from![pavex]`.
- **Resources:** none. Pavex has no template, asset or static-file system.

### Ecosystem and status

- The 8 crates.io reverse dependencies are all first-party: `pavex_session` with memory, Redis and SQLx stores, `pavex_tracing`, and the compiler and CLI crates (`pavexc`, `pavex_cli_client`, `pavexc_cli_client`).
- `pavex new` and `pavex generate` (without `--check`) require an activation key ([command.rs](https://github.com/LukeMathWalker/pavex/blob/6303881d328f85012823ae66a514521e036be030/compiler/pavex_cli/src/command.rs#L150)), exchanged with `https://api.pavex.dev` ([http_client.rs](https://github.com/LukeMathWalker/pavex/blob/main/compiler/pavex_cli/src/activation/http_client.rs)). On 2026-11-25:
  - `pavex.dev/*` returned `301` to the GitHub repo;
  - `api.pavex.dev` and `console.pavex.dev` returned NXDOMAIN on 1.1.1.1 and 8.8.8.8.
- The CLI validates a cached token offline against a JWKS bundled in the binary, and calls `api.pavex.dev/v1/cli/login` only when no valid token is cached ([activation/mod.rs](https://github.com/LukeMathWalker/pavex/blob/6303881d328f85012823ae66a514521e036be030/compiler/pavex_cli/src/activation/mod.rs)). By the code, an installation without a valid cached token cannot run `pavex new` or `pavex generate` while that host does not resolve; `pavex generate --check` needs no key.
- Work on `main` after 0.2.10 (Jan–May 2026): performance work on the rustdoc cache (January), extraction of Pavex-agnostic rustdoc crates (`rustdoc_processor`, `rustdoc_ir`, `rustdoc_resolver`; March), and wider type support (const generics, unions, raw and function pointers; March–April). The extracted crates were published to crates.io on 2026-05-03 from a separate repository, `LukeMathWalker/officina`.

---

## summer-rs, formerly spring-rs (deep dive)

### Model and status

- Renamed at **0.5.0**: `spring*` crates became `summer*`, and the core API was unchanged ([migration post, 2026-03-21](https://summer-rs.github.io/blog/migrate-spring-rs-to-summer-rs)). The env var is now `SUMMER_ENV`.
- Built on tokio and axum (`summer-web`). The README says the core is under 5,000 lines ([README](https://github.com/summer-rs/summer-rs/blob/master/README.md)).
- `App::new()` returns an `AppBuilder` with three registries ([app.rs](https://github.com/summer-rs/summer-rs/blob/master/summer/src/app.rs)):
  - plugins: `DashMap<String, PluginRef>` keyed by `Plugin::name()`;
  - components: `DashMap<TypeId, DynComponentRef>`, where `DynComponentRef(Arc<dyn Any + Send + Sync>)`;
  - config: a TOML table.

### Plugins: dependencies and build order

```rust
#[async_trait]
pub trait Plugin: Any + Send + Sync {
    async fn build(&self, _app: &mut AppBuilder) {}
    fn immediately_build(&self, _app: &mut AppBuilder) {}
    fn name(&self) -> &str { std::any::type_name::<Self>() }
    fn dependencies(&self) -> Vec<&str> { vec![] }   // names, not types
    fn immediately(&self) -> bool { false }
}
```

Source: [plugin/mod.rs](https://github.com/summer-rs/summer-rs/blob/master/summer/src/plugin/mod.rs).

- **Dependencies** are name strings, by default `type_name` paths. For example, `summer-apalis` returns `type_name::<summer_redis::RedisPlugin>()` or `type_name::<summer_sqlx::SqlxPlugin>()` depending on Cargo features.
- **`build_plugins`** loops in rounds and builds every plugin whose dependencies are already built. A round with no progress panics: "Cyclic dependency detected or missing dependencies for some plugins" ([app.rs#L323](https://github.com/summer-rs/summer-rs/blob/9485d3e9bb5d06ec9b6efab0090bb0392dd5d671/summer/src/app.rs#L323)). Adding a duplicate plugin or a duplicate component type also panics. Within a round, plugins are visited in `DashMap` iteration order (default, randomly seeded hasher), so by the code plugins with no dependency between them have no fixed build order.
- **Immediate plugins** (`immediately() == true`) build inside `add_plugin`, before the others. Nacos remote config and OpenTelemetry use this so they can affect config and logging.
- **Plugins configure themselves** in `build`: `app.get_config::<SqlxConfig>()` reads the `[sqlx]` section, connects (async), then calls `app.add_component(pool).add_shutdown_hook(..)` ([summer-sqlx](https://github.com/summer-rs/summer-rs/blob/master/summer-sqlx/src/lib.rs)).
- **Cross-plugin contributions** go through components of well-known types: `Vec<Router>` (`add_router`), `Vec<RouterLayer>` (`add_router_layer`), scheduler closures (`add_scheduler`), tracing layers (`add_layer`).
- **`EventBus`** (0.7.0) publishes typed async lifecycle events: `ConfigEvent`, `PluginsBuiltEvent`, `ServicesInjectedEvent`, `AppBuiltEvent`, `ShutdownEvent`. Shutdown hooks run first-in-last-out.
- **Global access:** after build, `App::global()` returns the app from a `LazyLock<RwLock<Arc<App>>>` static, i.e. a service locator.

### Registration

- **Library plugins are explicit:** `App::new().add_plugin(SqlxPlugin).add_plugin(WebPlugin).run().await`.
- **App-level items self-register through `inventory`** when `build()` runs: `#[component]` functions, `#[derive(Service)]` types, and route, job and stream-listener macros.
- **`#[auto_config(WebConfigurator)]`** rewrites the `App::new()` call in `main` to `App::new().add_router(auto_router())` ([auto.rs](https://github.com/summer-rs/summer-rs/blob/master/summer-macros/src/auto.rs)).
- **Official plugins self-register only their config JSON Schemas** (`submit_config_schema!`).

### Components and services

- **Components** must be `Clone + Send + Sync`. `get_component::<T>()` does a DashMap lookup and then `T::clone`. The docs recommend wrapping large values in an `Arc` newtype ([Plugin.md](https://github.com/summer-rs/summer-rs/blob/master/summer/Plugin.md)).
- **`#[component]`** turns a function into a generated plugin `__Create{Type}Plugin` ([codegen.rs](https://github.com/summer-rs/summer-rs/blob/master/summer-macros/src/component/codegen.rs), [COMPONENT_MACRO.md](https://github.com/summer-rs/summer-rs/blob/master/summer/COMPONENT_MACRO.md)).
  - Parameters are `Config<T>` and `Component<T>`. The function may be async and may return `Result`, but an `Err` is turned into a startup panic via `.expect(..)`.
  - Dependencies are **inferred from the last path segment** of each `Component<T>` parameter as `"__Create{T}Plugin"` ([dependency.rs](https://github.com/summer-rs/summer-rs/blob/master/summer-macros/src/component/dependency.rs)). A component provided by a hand-written plugin (e.g. `ConnectPool` from `SqlxPlugin`) therefore needs `#[inject("<plugin name>")]`. By the code, without it the plugin loop never progresses and panics.
- **`#[derive(Service)]`** fields use `#[inject(component)]`, `#[inject(config)]`, `#[inject(func = ..)]`, `#[inject(component)] x: Option<T>` (optional component; a bare `Option<T>` field is set to `None`), `ComponentRef<T>`/`ConfigRef<T>` (`Arc` wrappers), or `LazyComponent<T>` (cycle breaker, resolved from `App::global()` on first access) ([inject.rs](https://github.com/summer-rs/summer-rs/blob/master/summer-macros/src/inject.rs)).
  - The derive generates a synchronous `fn build(registry) -> Result<Self>`.
  - Services are installed after all plugins, by a retry loop that returns the first error once no progress is made ([service.rs](https://github.com/summer-rs/summer-rs/blob/master/summer/src/plugin/service.rs)).
  - `#[service(prototype)]` instead generates `build(args..)`, which resolves dependencies from `App::global()` on every call.
  - The module doc calls Services "dependency injection at compile time": the wiring code is generated at compile time, but resolution is a `TypeId` lookup at startup.

### Configuration

- `#[derive(Configurable)] #[config_prefix = "web"]` maps a serde struct to a TOML table ([config/mod.rs](https://github.com/summer-rs/summer-rs/blob/master/summer/src/config/mod.rs)).
- `./config/app.toml` is deep-merged with `app-{env}.toml` ([toml.rs](https://github.com/summer-rs/summer-rs/blob/master/summer/src/config/toml.rs)). The env comes from `SUMMER_ENV`; only `dev`/`test`/`prod` are recognized, and **any other value silently maps to `dev`** ([env.rs#L49](https://github.com/summer-rs/summer-rs/blob/9485d3e9bb5d06ec9b6efab0090bb0392dd5d671/summer/src/config/env.rs#L49)). `.env` is loaded via dotenvy.
- `${VAR}` and `${VAR:default}` are interpolated; an unset `${VAR}` without a default stays in the text as written. A missing config file logs a warning and yields an empty table.
- `merge_config_str` overlays remote config (used by Nacos). `use_config_str(include_str!(..))` embeds a single config with no environment overlays.
- Validation is serde, at the moment a section is read. Schemas collected via `inventory` are merged into one JSON Schema for editor completion (`#:schema` line).

### Web integration and runtime costs

- **`Component<T>` axum extractor:** each request does `Arc<App>` → DashMap lookup → `T::clone`. A missing component yields `WebError` **at request time** ([extractor.rs](https://github.com/summer-rs/summer-rs/blob/master/summer-web/src/extractor.rs)).
- **`Config<T>` extractor:** each request calls `get_config`, which clones the TOML sub-table and deserializes it again. There is no cache in `TomlConfigRegistry::get_config`.
- **`add_router` / `add_router_layer`** push into an `Arc`-shared `Vec` component by casting `ComponentRef::into_raw` to `*mut` inside `unsafe` blocks ([summer-web lib.rs#L172](https://github.com/summer-rs/summer-rs/blob/9485d3e9bb5d06ec9b6efab0090bb0392dd5d671/summer-web/src/lib.rs#L172), [#L206](https://github.com/summer-rs/summer-rs/blob/9485d3e9bb5d06ec9b6efab0090bb0392dd5d671/summer-web/src/lib.rs#L206)).

### When each failure is detected

| Problem | Detected | Surface |
|---|---|---|
| Missing plugin dependency or cycle | Startup (`build_plugins`) | Panic |
| Duplicate plugin or component | Registration | Panic |
| `#[component]` returns `Err` | Startup | Panic (`expect`) |
| Missing component for a `Service` | Startup, after plugins | `AppError::ComponentNotExist`; `run()` logs it and returns |
| Missing component for `Component<T>` in a handler | Per request | `WebError` → 500 "Something went wrong: …" (error text included) |
| Bad config section | When read: plugin build or per request | `AppError::DeserializeErr` |

### Ecosystem

- `summer` has 25 crates.io reverse dependencies:
  - 15 from the main repo: plugins (web, sqlx, sea-orm, postgres, redis, mail, job, stream, opentelemetry, grpc, nacos, apalis, resilience, xxl-job) and `summer-test`;
  - 3 org-maintained contrib plugins (`summer-sa-token`, `summer-opendal`, `summer-pubsub`, from `spring-rs/contrib-plugins`);
  - 7 third-party crates (`summer-rfeign`, `summer-jaeb`, `summer-sqlx-migration-plugin`, `knife-4-summer-rs`, `summer-cos`, `summer-mqttx`, `sea-orm-ext`).
- IDE support comes from `summer-lsp` (an LSP server with a VS Code extension) and an IntelliJ/RustRover plugin. Both offer route navigation and duplicate-route detection. summer-lsp also lists "dependency injection validation with circular dependency detection" and "component registration verification"; the IntelliJ plugin validates `#[inject]` types and has a tool window listing endpoints, jobs, stream listeners, components, configurations and plugins ([summer-lsp README](https://github.com/summer-rs/summer-lsp), [JetBrains plugin](https://plugins.jetbrains.com/plugin/30040-summer-rs)). These checks run in the editor, not in the build.

---

## Rocket

- **Unit:** the fairing, plus route, catcher and managed-state sets. The `Fairing` trait has `info()`, `on_ignite`, `on_liftoff`, `on_request`, `on_response` and `on_shutdown` ([Fairing](https://api.rocket.rs/v0.6-rc/rocket/fairing/trait.Fairing.html)).
- **Registration is explicit:** `rocket::build().mount("/", routes![..]).manage(x).attach(f)`.
- **Ignite fairings** may arbitrarily modify `Rocket<Build>`: mount routes, register catchers, `manage` state, attach fairings, read config.
  - They run breadth-first in attach order. An `Err` aborts launch, though all ignite fairings still run.
  - `Kind::Singleton` fairings keep only the last attached instance.
  - Fairings "cannot inject arbitrary, non-request data into a request" ([fairings guide](https://rocket.rs/guide/v0.6-rc/fairings/)).
  - A fairing shipped by another crate is the closest Rocket analogue of a bundle. In the contrib crate `rocket_db_pools`, `Logs::init()` reads `databases.<name>`, builds the pool and manages it ([Initializer](https://api.rocket.rs/v0.6-rc/rocket_db_pools/struct.Initializer.html)).
- **DI:**
  - `manage(T)` requires `Send + Sync + 'static` and **panics if `T` is already managed** ([Rocket::manage](https://api.rocket.rs/v0.6-rc/rocket/struct.Rocket.html)).
  - `&State<T>` is a request guard that borrows from the type map.
  - Request guards (`FromRequest`) compute per-request values. They are `#[rocket::async_trait]`, so each call is a boxed future, and they return `Outcome::{Success, Error(status), Forward}`.
  - `request.local_cache` memoizes per request ([state guide](https://rocket.rs/guide/v0.6-rc/state/)).
- **Validation before serving:**
  - **Sentinels:** after ignition, every type in a mounted route's signature that implements `Sentinel` is queried. `State<T>` aborts launch if `T` is unmanaged.
  - Types hidden behind type aliases, `impl Trait` or macros escape detection; such routes return 500 at runtime ([Sentinel](https://api.rocket.rs/v0.6-rc/rocket/trait.Sentinel.html)).
  - Route and catcher collisions are launch errors.
- **Config:**
  - Figment merges, in rising priority: `Config::default()`, then `Rocket.toml` (or `ROCKET_CONFIG`), then `ROCKET_*` env vars.
  - The profile defaults to `debug` or `release` and can be set with `ROCKET_PROFILE`. The meta-profiles are `default` (fallback) and `global` (overrides every profile).
  - App values come from `rocket.figment().extract()`, or from `AdHoc::config::<T>()`, which extracts, pretty-prints errors and manages the value ([configuration guide](https://rocket.rs/guide/v0.6-rc/configuration/)).
- **Templates:** `rocket_dyn_templates` 0.3.0 (2026-11-18, released with Rocket 0.5.3; 0.4.0-rc.1 accompanies 0.6.0-rc.1) replaced `Template::fairing()` with `Templating`. It supports Handlebars, Tera and MiniJinja ([templating docs](https://api.rocket.rs/v0.6-rc/rocket_dyn_templates/)).
  - Templates load from one `template_dir` (default `templates/`) and reload in debug builds.
  - Extra templates can be registered from strings in `Templating::init` / `on_load` callbacks.
  - There are no per-crate namespaces and no override chain.
- **DB pools:** `#[derive(Database)] #[database("name")] struct Logs(sqlx::SqlitePool)`, with `Connection<Logs>` as a guard. In `rocket_db_pools` 0.4.0-rc.1, pools connect lazily on first request; previously an unreachable DB aborted launch ([CHANGELOG](https://github.com/rwf2/Rocket/blob/v0.6-rc/CHANGELOG.md)).
- **0.6.0-rc.1 (2026-11-21):** tracing-based logging, pluggable connection listeners and Unix sockets, HTTP/3 preview, significant trailing slashes, `Rocket::fairing::<F>()` retrieval by type, and a public API for route matching and collision checks.
- **Ecosystem:** 634 crates.io reverse dependencies. Third-party integrations include `rocket_cors` (0.6.0, 2023-11), `rocket_prometheus` (0.11.0, 2026-07), `rocket_oauth2` (0.5.1-rc.1, 2026-04) and `rocket_okapi`.

## Loco

- **Unit:** the application's `Hooks` impl, plus `Initializer`s, workers, tasks and mailers. It is Rails-like, built on axum and Sea-ORM 2.0 ([`Hooks`](https://github.com/loco-rs/loco/blob/0fce092950d4989b9d4add2c70439cf59ee47557/src/app.rs#L433), [`Initializer`](https://github.com/loco-rs/loco/blob/0fce092950d4989b9d4add2c70439cf59ee47557/src/app.rs#L611)).
- **Registration is explicit, inside `Hooks`:**
  - `routes()` → `AppRoutes::with_default_routes().add_route(..)`
  - `initializers()` → `Vec<Box<dyn Initializer>>`
  - `connect_workers()` → `queue.register(Worker::build(ctx))`
  - `register_tasks()` and `middlewares()`
  - Generators write these lines: the controller template injects `.add_route(controllers::x::routes())` after the `AppRoutes::` marker in `src/app.rs` ([controller.t](https://github.com/loco-rs/loco/blob/master/loco-gen/src/templates/controller/api/controller.t)). This is the closest analogue to a Flex recipe, but it applies only to the app's own scaffolding.
- **`Initializer`:** `name`, `before_run(&AppContext)`, `after_routes(router, &ctx)`, and `check(&ctx)`, which `cargo loco doctor` runs.
  - Third-party initializers are wired with a Cargo dependency, a YAML block under `initializers.<name>`, and a `Box::new(..)` in `initializers()` ([loco-openapi README](https://github.com/loco-rs/loco-openapi-Initializer)).
- **DI:**
  - `AppContext` is `Clone + FromRef` and `#[non_exhaustive]`. Its fields are `environment`, `db`, `queue_provider`, `config`, `mailer`, `storage`, `cache` and `shared_store`.
  - `SharedStore` is a `DashMap<TypeId, Box<dyn Any + Send + Sync>>`. The `SharedStore<T>` extractor clones `T`; a missing `T` gives `Error::InternalServerError` **at request time** ([shared_store.rs](https://github.com/loco-rs/loco/blob/master/src/controller/extractor/shared_store.rs)).
  - `Hooks::after_context(ctx) -> Result<AppContext>` can replace parts of the context via `into_builder()`.
  - The docs reject compile-time DI explicitly: it "adds a second configuration language on top of Rust itself" ([AppContext and DI](https://github.com/loco-rs/loco/blob/master/website/src/content/docs/docs/explanation/appcontext-and-di.md)).
- **Contracts:** driver traits are selected by config. `bgworker::Queue` has been a newtype over `Arc<dyn QueueProvider>` since 1.0. Storage drivers and strategies, cache drivers and the `ViewRenderer` view engine work the same way.
- **Config:**
  - `config/{env}.yaml` is deep-merged with `{env}.local.yaml`.
  - The env is the first of `LOCO_ENV`, `RAILS_ENV`, `NODE_ENV` that is set, else `development`; `LOCO_CONFIG_FOLDER` moves the folder.
  - The YAML is **rendered as a Tera template first**: `<%= get_env(name="PORT", default="5150") %>`.
  - The result is one typed `Config` struct with free-form `settings` and `initializers.<name>` (`serde_json::Value`). Errors are reported at boot ([configuration model](https://github.com/loco-rs/loco/blob/master/website/src/content/docs/docs/explanation/configuration-model.md)).
- **Resources:**
  - Tera views live in `assets/views` and static files in `assets/static`. The `embedded_assets` feature embeds both at compile time ([views and assets](https://github.com/loco-rs/loco/blob/master/website/src/content/docs/docs/explanation/views-and-assets.md)).
  - Mailer templates are embedded per mailer with `include_dir!`.
  - **Generator templates** can be overridden: `cargo loco generate override` copies them to `.loco-templates/`, and deleting the copy falls back to the built-in ([override templates](https://github.com/loco-rs/loco/blob/master/website/src/content/docs/docs/how-to/override-templates.md)).
  - A dependency crate has no way to ship runtime views that the app overrides.
- **Ecosystem:** 24 reverse dependencies, including `loco-openapi`, `loco-oauth2`, `loco-inertia`, `loco-keycloak-auth`, `rhai-loco` and admin panels.
- **Feature gating:** subsystems are behind Cargo features (`with-db`, `db-postgres`, `mailer`, `notifications`, `embedded_assets`, `generators`). 1.3.0 reports 31–44% less clean-build compiler work for generated apps, from new feature gates and six replaced dependencies ([CHANGELOG](https://github.com/loco-rs/loco/blob/master/CHANGELOG.md)).

## Cot

- **Unit:** the Django-like **app**. The `App` trait has `name`, `init(&mut ProjectContext)`, `router`, `migrations`, `admin_model_managers` and `static_files`. The project implements `Project` with `config`, `register_apps`, `register_tasks`, `auth_backend`, `middlewares` and `error_handler` ([project.rs](https://github.com/cot-rs/cot/blob/master/cot/src/project.rs)).
- **Registration is explicit:** `apps.register(MyApp)` or `apps.register_with_views(app, "/prefix")`. Apps' `init` runs in registration order.
- **DI:**
  - Framework services form a fixed set on a typestate `ProjectContext<Phase>`: config, apps, router, database, auth backend, cache, email. A `Bootstrapper` moves it through `Uninitialized` → `WithConfig` → `WithApps` → `WithDatabase` → `WithCache` → `Initialized`.
  - Handlers obtain these services through built-in extractors (`Database`, `Cache`, `Email`, `Session`, `Auth`, `Urls`, `StaticFiles`).
  - There is no registry for app-defined service types.
- **Cross-app extension points:** fixed `App` hooks aggregated across all registered apps. The admin panel collects every app's `admin_model_managers()`; migrations, static files and routers are collected the same way.
- **Config:**
  - One TOML file per environment: `--config <name>` (default `dev`) reads `config/<name>.toml`. There is no layering.
  - Unknown top-level tables are kept in `ProjectConfig::extra` for apps ([configuration](https://github.com/cot-rs/cot/blob/master/docs/configuration.md)).
  - `cot check` boots the project to verify config and connections ([cli.rs](https://github.com/cot-rs/cot/blob/master/cot/src/cli.rs)).
- **Resources:**
  - `static_files!("x.css")` embeds `static/x.css` from the app crate via `include_bytes!`. Files are served under the configured prefix, with optional content-hash query rewriting, and `collect-static` exports them.
  - Files from all apps go into one `HashMap` by path in registration order, so **a later app's file silently replaces an earlier one with the same path** ([static_files.rs#L103](https://github.com/cot-rs/cot/blob/7e10cd83124b57e30f16b3d6aa1c005aae76bcb1/cot/src/static_files.rs#L103)). This is not documented as an override feature.
  - Templates are Askama, compiled into the defining crate, so they cannot be overridden at runtime.
- **Ecosystem:** 3 reverse dependencies. 0.8.0 (2026-11-09) added migration rollback, ORM transactions and a radix-trie router ([CHANGELOG](https://github.com/cot-rs/cot/blob/master/CHANGELOG.md)).

## Topcoat

- **Status:** a Tokio project announced 2026-07-22 ([announcement](https://tokio.rs/blog/2026-07-22-announcing-topcoat)). The README says "Early-stage and experimental. Expect breaking changes." It renders on the server; `$(...)` expressions are compiled both to server code and to JavaScript, with no wasm.
- **Unit:** Rust modules and annotated items (`#[page]`, `#[layout]`, `#[layer]`, `#[route]`, `#[component]`, `#[shard]`), plus first-party integration crates (session, cookie, mail, l10n, metadata, openapi, htmx, alpine-ajax, datastar, tailwind, font, icon, ui).
- **Registration:**
  - `module_router!()` derives paths from the module tree.
  - `Router::builder().discover()` (behind the `discover` feature) collects explicit-path pages, layouts, layers and routes "across your crate and dependencies" via `inventory` ([router docs](https://github.com/tokio-rs/topcoat/blob/main/docs/router.md), [builder.rs](https://github.com/tokio-rs/topcoat/blob/3c709400bb5403cc14a27663dde256fdb05279e9/crates/topcoat-router/src/builder.rs#L91)).
  - Discovery "does not replace" integrations' setup steps.
  - Two discovered layouts, or two discovered layers, on the same path panic. For layouts the builder says two on one path "would have an undefined nesting order"; for layers the docs say "link-time collection order is not stable", and layers that share a path must be registered explicitly with `.layer(..)`.
- **DI:** a typed context `Cx` passed as the first argument (`cx: &Cx`) ([context docs](https://github.com/tokio-rs/topcoat/blob/main/docs/context.md)):
  - `context::<T>(cx)` borrows the closest value and **panics if missing**; `try_context` returns an `Option`.
  - `Cx::with(v)` creates a child context that *shadows* older values. `iter_context::<T>` walks all shadowed values (closest first), so several scopes can contribute values of one type.
  - `Router::builder().with(value)` shares a value across requests by borrow (`Send + Sync + 'static`, no `Clone`). Attributes such as `#[page("/x", with(..))]` add route context. `#[memoize]` caches per request.
- **Config:** no framework config layer (`Topcoat.toml` is a formatter marker).
- **Assets:**
  - `asset!("./x.png")` returns a handle. The macro embeds an encoded record, marked with a `TOPCOAT_ASSET` prefix, in a plain `static`; after the build the CLI scans the compiled binary for that marker ([asset.rs](https://github.com/tokio-rs/topcoat/blob/3c709400bb5403cc14a27663dde256fdb05279e9/crates/topcoat-asset/src/asset.rs)). No linker section or `inventory` is involved. Files are served under `/_topcoat/assets` with content hashes, and "only declarations that remain in the binary are bundled", so dependencies can ship assets ([asset docs](https://github.com/tokio-rs/topcoat/blob/main/docs/asset.md)).
  - There is no override mechanism.
- **UI registry (vendoring):** `topcoat ui add` copies component sources into the app ([ui docs](https://github.com/tokio-rs/topcoat/blob/main/docs/ui.md)).
  - `topcoat ui update` replaces files the app has not edited and **3-way merges edited ones**, leaving conflict markers when both sides changed. It refuses to merge with uncommitted changes or outside git unless `--allow-dirty` / `--allow-no-vcs` is passed.
  - Custom registries are Cargo crates with a `registry.toml`.
- **Ecosystem:** 22 crates.io reverse dependencies, including third-party `topcoat-ant-design`, `topcoat-cloudflare` and `topcoat-docs-kit`, each with under 200 downloads.

## autumn-web

- **Status:** "Spring Boot-style web framework for Rust, built on Axum", with Diesel/diesel-async, Maud templates, htmx and Tailwind ([README](https://github.com/autumn-foundation/autumn/blob/v0.11.0/README.md)). 0.1.0 shipped 2026-03-26 and 0.11.0 on 2026-11-19, with 8 to 40 days between minor releases; "Autumn is pre-`1.0`" ([STABILITY.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/STABILITY.md)). The repository's default branch, `trunk-dev`, was last pushed 2026-11-25. Edition 2024, `rust-version` 1.97.0. The crate has 77 Cargo features, 36 of them in `default` (including `db`, `postgres`, `maud`, `cluster` and `jwt`) ([Cargo.toml](https://docs.rs/crate/autumn-web/0.11.0/source/Cargo.toml.orig)).
- **Unit:** the `Plugin` trait ([plugin.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/plugin.rs)):

  ```rust
  pub trait Plugin: Sized + Send + 'static {
      fn name(&self) -> Cow<'static, str> { Cow::Borrowed(std::any::type_name::<Self>()) }
      fn route_group(&self) -> Cow<'static, str> { self.name() }
      fn build(self, app: AppBuilder) -> AppBuilder;
      fn contract(&self) -> Option<PluginContract> { None }
  }
  ```

  - `build` consumes `self` and gets the whole `AppBuilder`, so the trait "is **not** object-safe" ([plugins.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/plugins.md#object-safety)). Plugins chain ordinary builder calls: `routes`, `nest`/`merge` with `declare_plugin_routes`, `on_startup`/`on_shutdown`, `state_initializer`, `background_task`, `plugin_migrations`, `plugin_assets`, `config_section`, tier-1 `with_<subsystem>` replacements, and `plugin` to mount plugins they depend on.
  - The extensibility guide names three tiers: `with_<subsystem>(impl Trait)` replacements, `#[intercept(Layer)]` per-route tower layers, and `Plugin` as the "Distribution wrapper around tier 1 + 2" ([extensibility.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/guide/extensibility.md)).
  - `contract()` declares the supported `autumn-web` range; `AppBuilder::plugin` panics on a mismatch unless `AUTUMN_PLUGIN_CONTRACT=warn` is set. The stable and experimental plugin APIs are listed in `plugin_contract::PLUGIN_SURFACES`, and the `autumn-plugin-reference` crate calls every stable entry in CI ([plugins.md, "The plugin API contract"](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/plugins.md#the-plugin-api-contract)).
- **Registration:**
  - Explicit: `autumn_web::app().routes(routes![..]).plugin(AdminPlugin::new()).run().await`; `.plugins((a, b))` takes tuples of up to eight. Jobs, tasks and listeners are also passed as lists.
  - `build` runs inside the `.plugin(..)` call, in call order. A plugin whose `name()` (default: `type_name`) is already registered is skipped with a `tracing::warn!` ([app.rs#L3573](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/app.rs#L3573)).
  - `autumn plugin add <crate>` and `autumn new --with <crate>` write the dependency and splice a mount, under an `// added by ...` marker comment, into the `autumn_web::app()` chain, then print the config keys and steps still needed. Mount snippets, migrations, owned tables and config keys come from a table compiled into the CLI ([catalog.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-cli/src/plugin/catalog.rs)). A community `autumn-plugin-<name>` crate gets the dependency only, and its mount is printed. `autumn plugin remove` deletes both lines and leaves the database alone unless `--drop-data` is passed; `autumn doctor` reports orphaned wiring ([plugins.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/plugins.md#installing-a-plugin)).
  - `inventory` (a non-optional dependency) carries model-level declarations from attribute macros: retention-sweep tasks merged into the scheduler "automatically at boot" ([retention.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/retention.rs#L81)), derivation backfills, repository commit-hook runners, and the architecture-graph, cache-coherence and data-classification manifests. Plugin, route and service registration does not go through it.
- **DI:** "Dependency injection | Axum extractors (auto-wired from handler params)"; "No startup scanning, no bean lifecycle" ([coming-from-other-frameworks.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/guide/coming-from-other-frameworks.md)).
  - Framework services are fields of `AppState` (a newtype over one `Arc`), read through built-in extractors (`Db`, `Mailer`, `Flags`, `Clock`, `Tenant`, ...).
  - Plugin and app services go into a type map on `AppState`: `Arc<RwLock<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>>`. `insert_extension::<T>` replaces without a warning; `extension::<T>()` returns `Option<Arc<T>>` ([state.rs#L388](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/state.rs#L388)). autumn-search and autumn-media-plugin insert from `on_startup` or `state_initializer`. There is no extractor for the map: handlers call `state.extension::<T>()` and decide what `None` means (autumn-media-plugin returns 500 "RoomService extension is not installed", [rooms.rs#L1437](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-media-plugin/src/rooms.rs#L1437)).
  - `AppBuilder::with_extension` and `update_extension` fill a different, builder-only map (`Box<dyn Any + Send>`) in which crates accumulate configuration "across fluent extension-trait calls". Only code that runs before `run()` can read it: by the 0.11.0 code, `run()` drops the map (`extensions: _`, [app.rs#L4444](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/app.rs#L4444)), although the plugin API table describes `with_extension` as "Publish a typed value into application state for handlers to extract".
  - `#[service] trait OrderService { fn deps(order_repo: PgOrderRepository, ..); }` generates a concrete `OrderServiceImpl` whose `FromRequestParts<AppState>` impl runs each dependency's extractor on every request. A dependency type with no extractor does not compile; a failed extraction is a 503 "Failed to extract dependency: <name>" ([service.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-macros-model/src/service.rs)).
- **Cross-plugin wiring and extension points:**
  - Bridges: `AppBuilder::has_plugin(name)` (the "Cooperative plugins" pattern in [plugins.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/plugins.md#cooperative-plugins)) sees only plugins registered before the call. A startup hook can probe another plugin's extension: autumn-admin-plugin logs an error at boot when impersonation is enabled and no `AuditLogger` extension exists ([lib.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-admin-plugin/src/lib.rs)).
  - Collections are framework-defined: named `metrics_source` and `health_indicator` entries (a duplicate name is skipped), `seo_source`, `with_error_reporter`, `widget_pack` and `with_story_gallery` (each adds), `jobs`, `listeners`, `background_task`, `plugin_migrations`. A plugin's own collections are methods on its struct, filled in `main`: `AdminPlugin::new().register(ProjectAdmin)`, `SearchPlugin::new().index::<Article>()`.
  - Override: each tier-1 `with_<subsystem>` (config loader, pool provider, telemetry, session store, ...) holds one implementation and warns when a second replaces it; `error_pages` replaces silently. Interceptors are "around" hooks for mail delivery, job enqueue and execution, DB checkouts, channel publishes and OAuth HTTP calls, but "installs, not a stack: a second `with_job_interceptor` replaces the first" ([interceptor.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/interceptor.rs)). Inbound HTTP layers stack.
- **Config** ([config.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/config.rs)):
  - Layers in rising priority: framework defaults, profile smart defaults (`dev`/`prod`), `autumn.toml`, `[profile.<name>]` inside it, `autumn-{profile}.toml`, then `AUTUMN_SECTION__FIELD` env vars, which `.env` files feed in `dev` and `test`. The profile comes from `AUTUMN_ENV`, `AUTUMN_PROFILE` or `--profile`, else from the build mode.
  - The core schema (`AutumnConfig`) is closed. `server.strict_config`, set by the `prod` profile, fails the boot on an unknown top-level table; unknown keys fail inside `server`, `database` and `deploy` and only warn elsewhere unless `strict_config_enforce_all` is set. `config_section("media")` marks a plugin's root "known, opaque", and core does not validate its contents ([app.rs#L3744](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/app.rs#L3744)).
  - Config loads inside `run()`, after every `build` has run, and the base/profile merge helpers are private. autumn-media-plugin ("the plugin cannot read `[media]` from inside `build`") and autumn-search therefore re-implement the layering for their own subtree, and the media plugin expects the app to load `MediaConfig` and pass it in ([media config.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-media-plugin/src/config.rs), [search config.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-search/src/config.rs)).
- **Resources:**
  - Templates are Maud, compiled into Rust. `PluginAssets` bundles (`plugin_assets!("motion")` embeds a directory with `include_dir!` under the `embed-assets` feature) are served from the binary under `/static/_plugins/<namespace>/`, with content-hashed `immutable` URLs and SRI hashes ([plugin-assets.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/guide/plugin-assets.md)). A second, different bundle with the same namespace panics; no documented way exists for the app to replace a plugin's file.
  - The framework's own htmx "steps aside" when the app vendors its own copy into `static/`. i18n is one bundle slot: `i18n(bundle)`, or `i18n_auto()` from the app's `i18n/` directory.
- **Environments and roles:** profiles select config only. A `[roles.<name>]` preset with `mount = [..]` serves only the listed route groups; a plugin's routes form the group `Plugin::route_group()` (default: its name), and `[roles.<name>] capabilities` switch a plugin's background tasks per role ([route-groups.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/guide/route-groups.md), [extensibility.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/guide/extensibility.md)).
- **Checks before serving:** a contract mismatch, a blank route group or a clashing asset namespace panics at registration; strict config, role `mount` names and the i18n default locale are checked at boot, and an `Err` from a startup hook stops the boot. Extension lookups happen per request. `autumn plugin-check` builds a host app and checks route attribution, prefix, (method, path) collisions, sensitive paths without declared auth, duplicate registration and the contract ([plugins.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/plugins.md#plugin-conformance-and-publishing-checklist)).
- **Ecosystem:** 48 crates.io reverse dependencies, all published by the account that publishes `autumn-web`. 42 name repositories in the `autumn-foundation` GitHub organization and 6 a personal account; they include 35 `autumn-plugin-<name>` crates, the naming the docs give third-party plugins. 40 of the 48 had under 400 downloads in 90 days; the largest are `autumn-admin-plugin` (11.0k), `autumn-cache-redis` (10.6k) and `autumn-harvest-plugin` (8.5k). The plugin index embedded in the CLI lists six first-party plugins and no community ones ([index.toml](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-cli/plugin-index/index.toml)).

## Leptos

- **DI is reactive context:**
  - `provide_context(T)` attaches a value to the current reactive `Owner`; one value per type, with newtypes for more.
  - `use_context::<T>() -> Option<T>` walks the owner's parents and **clones**. `expect_context` panics. A lower `provide_context` shadows a higher one ([provide_context](https://docs.rs/leptos/0.8.23/leptos/context/fn.provide_context.html), [use_context](https://docs.rs/leptos/0.8.23/leptos/context/fn.use_context.html)).
- **Server functions:**
  - `#[server]` functions register themselves through `inventory` in `server_fn`, with `register_explicit` for targets where inventory does not work ([server_fn 0.8.13 source](https://docs.rs/crate/server_fn/0.8.13/source/src/lib.rs); Leptos 0.8.23 requires `server_fn ^0.8.13`).
  - Server-side context is provided per request by a closure passed to `leptos_axum::handle_server_fns_with_context` / `leptos_routes_with_context`. Axum extractors are reachable via `leptos_axum::extract()` ([leptos_axum](https://docs.rs/leptos_axum/latest/leptos_axum/)).
- **Config:** `LeptosOptions` come from `[package.metadata.leptos]` in `Cargo.toml` and `LEPTOS_*` env vars. They cover framework settings only ([get_configuration](https://docs.rs/leptos_config/0.8.10/leptos_config/fn.get_configuration.html)).
- **Reusable crates** are component libraries. 0.9.0-rc0 added embedded files for axum via RustEmbed; lazy loading sits behind a `lazy` feature ([releases](https://github.com/leptos-rs/leptos/releases)).

## Dioxus fullstack

- **Scope:** "Currently, Dioxus Fullstack does not provide built-in utilities for things like Databases, Caches, Sessions, and Mailers" ([fullstack docs](https://dioxuslabs.com/learn/0.7/essentials/fullstack/)). Desktop and mobile targets are covered in [desktop-and-non-web.md](desktop-and-non-web.md).
- **UI DI:** `use_context_provider(|| T)` provides an immutable value (mutation goes through interior mutability, e.g. a `Signal`). `use_context::<T>()` clones and **panics if not found** ([use_context](https://docs.rs/dioxus-hooks/0.7.10/dioxus_hooks/fn.use_context.html)).
- **Server functions:**
  - `#[get("/api/users/{id}", db: SqlDb)]`, `#[post(..)]` and `#[server]` declare them. Server-only axum extractors are listed in the macro arguments.
  - They are registered automatically: `dioxus-server` depends on `inventory`.
  - Shared state goes through axum `Extension` layers on a router returned from `dioxus::serve(|| async { .. })`, or through the `Lazy<T>` global, which initializes asynchronously and blocks on first access ([Router and State](https://dioxuslabs.com/learn/0.7/essentials/fullstack/axum), [`serve`](https://docs.rs/dioxus/0.7.10/dioxus/fn.serve.html), [`Lazy`](https://docs.rs/dioxus-fullstack/0.7.10/dioxus_fullstack/lazy/struct.Lazy.html)).
- **Assets:**
  - manganis `asset!("/assets/style.css")` serializes asset metadata into `#[used]` statics exported under `__ASSETS__<hash>` symbol names; the docs call this the link section, but no `#[link_section]` is emitted ([manganis-macro linker.rs](https://docs.rs/crate/manganis-macro/0.7.10/source/src/linker.rs)). The `dx` CLI finds those symbols in the binary, then copies, optimizes and hashes the files. The stated purpose is to "self-host assets and native plugins that are distributed throughout your libraries"; `option_asset!` makes an asset optional ([manganis](https://docs.rs/manganis/0.7.10/manganis/)).
  - There is no override mechanism.
- **Components:** `dx components add` copies a component's Rust source and stylesheet into the project. "Once it's in your tree, the code is yours"; no update or merge mechanism is documented ([dioxus-components](https://dioxuslabs.github.io/dioxus-components/docs)).

## Shuttle

- **Mechanism (infrastructure from code):** resources are requested as annotated parameters of `main`:

  ```rust
  #[shuttle_runtime::main]
  async fn main(#[shuttle_shared_db::Postgres] pool: sqlx::PgPool) -> shuttle_axum::ShuttleAxum { .. }
  ```

  - Resource plugins implement `ResourceInputBuilder`. `build(&ResourceFactory)` yields a serializable `Input`; if that is a provisioning request, the platform provisions the resource and returns `Output`, which `IntoResource` converts to the parameter type ([ResourceInputBuilder](https://docs.rs/shuttle-service/0.57.0/shuttle_service/trait.ResourceInputBuilder.html)).
  - Locally, `shuttle run` starts Docker containers unless `local_uri` is given ([shared DB](https://docs.shuttle.dev/resources/shuttle-shared-db)). Secrets come from `Secrets.toml`, or `Secrets.dev.toml` for local runs ([secrets](https://docs.shuttle.dev/resources/shuttle-secrets)).
- **Status:**
  - The docs state "Shuttle is ceasing operations". Pro projects ran until 2026-01-16, and community users had until the beginning of 2026 to migrate ([shutdown page](https://docs.shuttle.dev/docs/shuttle-shutdown.md)).
  - The GitHub repo is archived (last push 2026-01-09).
  - The company raised a $6M seed in October 2025 for a language-agnostic deployment product for AI-generated code ([TechCrunch, 2025-10-22](https://techcrunch.com/2025/10/22/shuttle-raises-6-million-to-fix-vibe-codings-deployment-problem/)).

## Other frameworks checked

| Framework | Mechanism relevant here |
|---|---|
| Rwf | MVC with ORM, templates, jobs, and WSGI/Rack servers for migrating Django and Rails apps. `Server::new(vec![route!("/" => index)])` (explicit); `rwf.toml` config; no DI ([README](https://github.com/levkk/rwf)) |
| Tuono | React SSR. The CLI generates the server from the `src/routes/*.rs` file tree. A single user `ApplicationState` comes from `src/app.rs`; handler parameters after `req` are **destructured from it by field name** (`let ApplicationState { fetch, .. } = state;`), which is checked by rustc ([handler macro](https://github.com/tuono-labs/tuono/blob/main/crates/tuono_lib_macros/src/utils.rs)) |
| Reinhardt | Django/DRF/FastAPI-inspired. `installed_apps!` is explicit; built-in features are Cargo features. DI uses `inventory`-registered async providers with `singleton`/`request`/`transient` scopes and keyed `Depends<K, T>`. Resolution errors (`NotFound`, `CircularDependency`, `NotRegistered`, ...) are runtime `DiError`s. `reinhardt-di` also ships a `RegistryValidator` that checks for missing dependencies, singletons depending on request-scoped values, cycles and overrides of framework-owned types "before the application starts serving requests"; no call to it was found in the 0.3.25 sources of `reinhardt-web`, `-commands`, `-server`, `-apps` or `-urls`, so it appears to be opt-in ([README](https://github.com/kent8192/reinhardt-web), [DiError](https://docs.rs/reinhardt-di/latest/reinhardt_di/enum.DiError.html), [validation.rs](https://docs.rs/crate/reinhardt-di/0.3.25/source/src/validation.rs)) |
| Roadster | axum/tonic with `#![forbid(unsafe_code)]`, per-env config, and services and health checks registered in an `App` builder ([README](https://github.com/roadster-rs/roadster)) |

---

## Cross-cutting comparison

### DI mechanics

| | Resolved | Key | Scopes | Async / fallible construction | Missing dependency detected | Per-request DI cost |
|---|---|---|---|---|---|---|
| Pavex | Build time (codegen) | Concrete type (rustdoc) | Singleton, request, transient, prebuilt, config | Yes / yes, with a handler or `ApplicationStateError` | Build | None beyond the generated calls; clone only if allowed |
| summer-rs | Startup | `TypeId` in a DashMap; plugin names as strings | App components; prototype services | `#[component]` async; Service `build` sync / `Err` → panic or `AppError` | Startup (services), request (extractors) | DashMap lookup + `T::clone`; `Config<T>` deserializes again |
| Rocket | Runtime | `TypeId` (managed state) | App (managed), request (guards, `local_cache`) | Guards async, `Outcome` | Launch (sentinels), except for sentinel limitations | Type-map borrow; boxed future per guard |
| Loco | Runtime | Fixed `AppContext` fields plus `TypeId` (`SharedStore`) | App | Hooks async → `Result` | Request (500) | DashMap lookup + clone |
| Cot | Runtime, fixed set | Built-in services only | App, request | — | Not applicable (typestate) | Extractor access |
| Topcoat | Runtime | Type, along the `Cx` chain | Router-wide, route context, `Cx::with` scopes, `#[memoize]` | — | Request (panic) | Context-chain lookup, borrow |
| autumn-web | Runtime: extractors per request | `TypeId` (`AppState` extensions) plus fixed `AppState` fields | App (extensions), request (extractors; `#[service]` structs built per request) | `on_startup` async → `Result` (an `Err` stops the boot); `state_initializer` sync | Request: `Option` from `extension::<T>()`, 503 from a `#[service]` dependency; extractor types at compile time | Read lock + hash lookup + `Arc` clone per extension; one extraction per `#[service]` dependency |
| Leptos | Runtime | Type, along the owner tree | Owner subtree | — | Render/call (`Option` or panic) | Tree walk + clone |
| Dioxus | Runtime | Type, along the scope tree; axum extensions; `Lazy` statics | Component subtree, process | `Lazy` async init | Render (panic), request (missing axum `Extension` → 500, see [research/axum-composition](../research/axum-composition)) | Clone |

### Configuration

| | Format and layering | Environment selection | Per-feature section | Validation |
|---|---|---|---|---|
| Pavex | YAML: `base.yml` < `{profile}.yml` < `PX_*` | `PX_PROFILE` | `#[config(key)]` on a type in any crate | serde; key uniqueness at build time |
| summer-rs | TOML: `app.toml` < `app-{env}.toml` (+ remote merge) | `SUMMER_ENV` (dev/test/prod) | `#[config_prefix]` | serde; JSON Schema for IDEs |
| Rocket | Figment: defaults < `Rocket.toml` < `ROCKET_*`; `default`/`global` profiles | `ROCKET_PROFILE`, debug/release | Any key (`extract_inner`) | serde at ignite |
| Loco | Tera-templated YAML: `{env}.yaml` < `{env}.local.yaml` | `LOCO_ENV` / `RAILS_ENV` / `NODE_ENV` | `initializers.<name>`, `settings` (free JSON) | serde at boot; `doctor` |
| Cot | One TOML per environment | `--config` | `extra` table | serde; `cot check` |
| autumn-web | TOML: defaults < profile defaults < `autumn.toml` < `[profile.<name>]` < `autumn-{profile}.toml` < `AUTUMN_*` (`.env` in dev/test) | `AUTUMN_ENV` / `AUTUMN_PROFILE` / `--profile`, else build mode | `config_section(root)`: known but opaque; each plugin loads and layers its own subtree | serde; `strict_config` (on in `prod`) fails boot on unknown roots; `autumn doctor` |
| Leptos / Dioxus / Topcoat | Framework options only, or none | — | — | — |

### Resources

| | Shipping mechanism | Dependency crates can ship resources | App override of dependency resources |
|---|---|---|---|
| Rocket | `template_dir`, `FileServer`, string templates in `Templating` callbacks | Only as code (strings) | No |
| Loco | `assets/views`, `assets/static`, `embedded_assets` | No | Generator templates only (`.loco-templates/`) |
| Cot | `static_files!` (embedded), Askama | Static files | Static: last-registered app wins (implicit); templates: no |
| Dioxus | manganis: exported symbols collected from the binary by `dx` | Yes | No; components are vendored |
| Topcoat | `asset!`: marker records the CLI finds by scanning the binary; UI registry crates | Yes | UI: edit the vendored copy, 3-way merge on update |
| autumn-web | `PluginAssets` (`include_dir!`/`include_bytes!`) served from the binary under `/static/_plugins/<namespace>/`; app `static/`; Maud compiled in | Static files | No for plugin files; the bundled htmx yields to an app-vendored copy |
| Pavex, summer-rs, Leptos | None, or plain static middleware | — | — |

---

## Gap table

Columns are frameworks; cells say whether the Symfony concept is present. Rwf, Tuono, Reinhardt and Roadster are covered in [Other frameworks checked](#other-frameworks-checked).

| Symfony concept | Rocket | Loco | Pavex | Cot | summer-rs | Leptos | Dioxus | Topcoat | autumn-web | Shuttle |
|---|---|---|---|---|---|---|---|---|---|---|
| Registry / auto-registration on install | No: explicit `mount`/`attach`/`manage` | No: explicit `Hooks` lists; generators edit `app.rs` | Partial: `from![*]` imports deps' services; routes and middleware explicit | No: `register_apps` | Partial: app items via `inventory`; library plugins via `add_plugin` | Partial: server fns via `inventory` | Partial: server fns via `inventory`; assets collected from the binary by `dx` | Partial: `discover()` collects deps' pages and routes; integrations need setup | Partial: `autumn plugin add` writes the dependency and `.plugin(..)` mount (first-party catalog); otherwise explicit; `inventory` only for model-level declarations | No |
| Conditional bridges | Partial: ignite fairing can inspect `rocket.state::<T>()`; order-dependent | No: Cargo features, config | No declarative form; constructors run only when needed (not when both sides exist) | No | Partial: `has_component` in `build`, `Option<T>` injection, feature-dependent deps | No: `ssr`/`hydrate` features | No: `server`/`web` features | No | Partial: `has_plugin(name)` in `build` (order-dependent); `extension::<T>()` probes at startup | No |
| Contracts (interface → implementation) | No container binding; driver traits (`Pool`) | Partial: driver traits picked by config | No: concrete types; trait bounds ignored | Partial: `AuthBackend`, stores by config | No: concrete `TypeId`; feature-switched aliases | No | No | No | Partial: tier-1 traits (config loader, pool, telemetry, session store), one implementation each; `#[service]` structs concrete | Partial: resource plugins (`ResourceInputBuilder`) |
| Tag-style extension points | No: fixed kinds (fairings, catchers) | No: fixed hook lists | No: fixed kinds (routes, middleware, observers) | Partial: fixed `App` hooks aggregated across apps | Partial: `inventory` collections, `EventBus` | No | No | Partial: `iter_context`, `inventory` collections | Partial: fixed kinds (metrics sources, health indicators, jobs, listeners, background tasks, widget packs); plugin-defined lists on plugin structs | No |
| Decoration / override | Partial: singleton fairing last wins; `manage` duplicate panics; route `rank` | Partial: `after_context` replaces parts; `SharedStore` overwrite | Partial: latest or nested registration wins; singletons once; no decorators | Partial: `Project` hooks; static path last wins | No: duplicates panic | Partial: subtree shadowing | Partial: subtree shadowing | Partial: `Cx::with` shadowing; vendored UI | Partial: `with_<subsystem>` last wins with a warning; one interceptor per pipeline; duplicate plugin name: first wins | No |
| Layered config with validation | Partial: Figment layers and profiles; serde | Partial: env + local deep merge; templated; serde; `doctor` | Partial: base/profile/env; per-crate keys checked at build; serde | No layering; serde | Partial: base + env overlay; prefixes; serde; JSON Schema | Framework options only | No | No | Partial: defaults, profile, file and env layers; closed core schema, `strict_config`; plugins layer their own sections | Secrets files only |
| Resource override | No: single `template_dir` | Partial: generator templates only | No resources | Partial: implicit static last-wins; compiled templates | No | No | No: vendored components | Partial: vendored UI + 3-way merge | No: namespaced plugin assets; Maud compiled in; only the bundled htmx yields to the app | — |
| Environment-specific features | Config profiles only | Per-env YAML toggles middleware and backends; Cargo features | Config profiles only; blueprint is code | Config file per env | Config overlays only | Cargo features | Cargo features per platform | Cargo features | Config profiles; `[roles.<name>]` mounts route groups and switches plugin capabilities; Cargo features | Local Docker vs platform resources |
| Container validated before serving | Partial: sentinels, route collisions at ignite | Partial: config at boot; `doctor`; store at request time | Yes: full graph at codegen; singleton errors at startup | Partial: typestate bootstrap; `cot check` | Partial: plugins and services at startup; extractors at request time | No | No | No: panics at request time | Partial: contract and asset-namespace panics at registration; strict config at boot; extensions at request time; `autumn plugin-check` offline | Partial: resources provisioned before app start |

## Systematic gaps

The synthesis across all reference docs is in [gap-analysis.md](gap-analysis.md).

1. **Feature-as-a-unit is missing.** Symfony bundles bring services, routes, listeners, config schema and overridable resources at once.
   - Rust frameworks split these. Pavex imports services but not middleware or routes. summer-rs plugins add components and routers but no resources. Topcoat discovers routes but "does not replace" integration setup. Loco initializers add routes and layers but are listed by hand. autumn-web plugins add routes, migrations, background tasks and static assets from one `build`, but are listed in `main` (by hand or by `autumn plugin add`), declare a config root that core does not validate, and ship nothing the app can override.
   - What Flex recipes do has four partial analogues, all acting on app source: Loco generators injecting lines into `app.rs`, Topcoat/Dioxus UI registries copying sources, Loco `.loco-templates/`, and `autumn plugin add`/`remove`, which writes and deletes a first-party plugin's dependency and mount from a catalog compiled into the CLI.
2. **Validation is either complete at build time (Pavex) or late.**
   - Pavex alone turns missing services, cycles, scope errors and borrow conflicts into build errors.
   - Rocket's sentinels are a targeted partial check. Everyone else detects problems at startup, often as panics (summer-rs), or per request (Loco `SharedStore<T>` → 500, summer-rs `Component<T>`, Leptos/Dioxus/Topcoat context panics). summer-rs's editor plugins add DI and route-conflict checks in the editor, outside the build.
   - autumn-web checks plugin version contracts at registration and config at boot, leaves extension lookups to request time (`Option`, or a 503 from a `#[service]` dependency), and runs route conformance (`autumn plugin-check`) as a separate CLI step.
   - Pavex pays for its validation with nightly rustdoc JSON, `cargo-px`, a generated crate, and (as of 2026-11) an activation service that no longer resolves.
3. **No user-defined collections or ordering.**
   - Extension points are framework-defined kinds: fairings, initializers, `App` hooks, error observers, autumn-web metrics sources and health indicators. A plugin's own collection is a method on its struct that the app calls (`AdminPlugin::new().register(..)`).
   - `inventory` gives global, unordered collections. Topcoat panics on two discovered layouts or layers at one path because "link-time collection order is not stable". [research/registration](../research/registration) measured that raw `inventory` and `linkme` order changes with the order of `use` lines and with fat LTO, and that `inventory` order is the reverse of `linkme`'s. There is nothing equivalent to tags with priorities, or to compiler passes that rewrite definitions before freezing.
4. **No decoration; override is ad hoc.**
   - Where override exists, it is "last registration wins": Pavex constructors, Rocket singleton fairings, Loco `SharedStore::insert`, Cot static files, autumn-web `with_<subsystem>` slots and interceptors.
   - Otherwise it is forbidden: Rocket `manage`, summer-rs duplicates. autumn-web keeps the *first* plugin with a given `name()` and skips later ones with a warning.
   - autumn-web's interceptors come closest to decorating a service: each wraps one framework subsystem's operation (mail delivery, job enqueue and execution, DB checkout, channel publish, OAuth HTTP call), but a pipeline holds one, and a second interceptor replaces the first instead of wrapping it.
   - Scoped shadowing is the recurring Rust-native form: Pavex nested blueprints, and Leptos, Dioxus and Topcoat context. It overrides inside a subtree and never wraps the previous value.
5. **Bridges exist only as Cargo features or hand-written runtime checks.**
   - Cargo features: optional deps, `ssr`/`server`, `summer-apalis` selecting its dependency plugin by feature. Runtime checks: `has_component`, `rocket.state::<T>()`, autumn-web `has_plugin(name)` (sees only plugins registered earlier).
   - Pavex is demand-driven: an imported bridge constructor `fn c(a: &A, b: &B) -> C` runs only when something needs `C`, not merely because `A` and `B` exist. di 0.2's `bridge::<P1, P2, C>` is existence-driven.
6. **Contracts are internal to each framework.** Driver traits exist (Loco queue, storage and cache; Cot auth backend and stores; `rocket_db_pools::Pool`) and are selected by config, or installed in code once per app (autumn-web `with_config_loader`, `with_pool_provider`, `with_telemetry_provider`, `with_session_store`). No container binds an interface to an implementation; injection is keyed by concrete type (`TypeId`, or a rustdoc path in Pavex), and swappability is bought with `Arc<dyn Trait>`.
7. **Config is typed but not a validated tree.**
   - Per-feature sections exist: Pavex keys, summer-rs prefixes, Loco `initializers.<name>`, Rocket Figment keys, autumn-web `config_section` roots. autumn-web exempts a declared root from its strict unknown-key check without validating it, and its first-party plugins re-implement the profile layering for their own subtree.
   - Validation is serde everywhere. There is no normalization or merge rules for several contributors to one section, and no `config:dump-reference`-style tooling beyond summer-rs's JSON Schema for editors.
8. **Resources are shipped, not overridden.**
   - Asset metadata embedded in the compiled binary and recovered by a CLI after the build (manganis exported symbols, Topcoat's marker scan) solves *shipping* assets from dependencies. autumn-web embeds the files themselves (`include_dir!`) and serves them from the binary under a per-plugin namespace.
   - Templates are compiled in (Askama, `view!`) or read from one app directory (Rocket, Loco), so the Symfony `templates/bundles/<Bundle>/` chain has no equivalent. Vendoring with merge (Topcoat) is the substitute.
   - [research/asset-overrides](../research/asset-overrides) confirmed the split: askama resolves `extends`/`include` inside the proc macro of the deriving crate, so a feature's compiled template never sees app overrides, while a runtime minijinja loader can layer app > theme > feature templates without forking the engine.
9. **Runtime cost model.**
   - Runtime registries pay a hash lookup plus a clone per injected value per request (summer-rs, Loco, Leptos; autumn-web adds a read lock and clones an `Arc`), plus a TOML deserialization per `Config<T>` in summer-rs. Rocket pays a boxed future per request guard.
   - Pavex's generated code passes values and borrows directly.
   - Borrowing varies:
     - Pavex lets a *constructed* component borrow another constructed component (a transient `Generic<'a>(&'a A)` built from a singleton `A`).
     - Rocket guards may borrow from the request and from managed state (`&'r State<T>`). Through request-local state a guard can also return a value that borrows another guard's per-request result: the [`FromRequest` docs](https://api.rocket.rs/v0.6-rc/rocket/request/trait.FromRequest.html) build `Admin<'r> { user: &'r User }` from a `&'r User` guard cached with `local_cache_async`. Such borrows are bounded by the request lifetime and point into the request's type-keyed cache or into managed state.
     - Topcoat lends `&T` from the context.
     - `TypeId` registries (summer-rs, Loco `SharedStore`, Leptos and Dioxus context, autumn-web extensions) store `'static` values and hand out clones, or `Arc`s (via newtypes; autumn-web's map stores `Arc`s directly).
10. **Lifecycle and error coverage is thin outside Pavex.**
    - Request-scoped construction with per-request caching exists in Pavex, in Rocket (`local_cache`) and in Topcoat (`#[memoize]`).
    - Construction errors are routed differently. Pavex sends them by type to an error handler and then to observers, and reports fallible singletons as `ApplicationStateError`. Rocket maps a failing guard to a status code and the matching catcher; 0.6.0-rc.1 has no typed catchers. summer-rs turns constructor errors into panics.
    - Loco, Cot and Topcoat leave construction to app code in hooks. autumn-web plugins construct services in `state_initializer` and `on_startup` hooks; an `Err` from a startup hook stops the boot.

## Sources

Version and download data: crates.io API (`/api/v1/crates/{name}`, `/reverse_dependencies`) and the GitHub REST API (repository `archived`, `pushed_at`, `created_at` and `stargazers_count` fields), queried 2026-11-25.

- Pavex
  - [README](https://github.com/LukeMathWalker/pavex/blob/main/README.md), [CHANGELOG](https://github.com/LukeMathWalker/pavex/blob/main/CHANGELOG.md), [ARCHITECTURE.md](https://github.com/LukeMathWalker/pavex/blob/main/ARCHITECTURE.md)
  - Guide: [DI](https://github.com/LukeMathWalker/pavex/tree/main/docs/guide/dependency_injection), [errors](https://github.com/LukeMathWalker/pavex/tree/main/docs/guide/errors), [configuration](https://github.com/LukeMathWalker/pavex/tree/main/docs/guide/configuration), [project structure](https://github.com/LukeMathWalker/pavex/tree/main/docs/guide/project_structure)
  - Code: [blueprint.rs](https://github.com/LukeMathWalker/pavex/blob/main/runtime/pavex/src/blueprint/blueprint.rs), [nesting.rs](https://github.com/LukeMathWalker/pavex/blob/main/runtime/pavex/src/blueprint/nesting.rs), [UI tests](https://github.com/LukeMathWalker/pavex/tree/main/compiler/ui_tests), [pavex_cli activation](https://github.com/LukeMathWalker/pavex/tree/main/compiler/pavex_cli/src/activation)
  - rustdoc JSON: [rust-lang/rust#76578](https://github.com/rust-lang/rust/issues/76578), [librustdoc/config.rs at 1.100.0](https://github.com/rust-lang/rust/blob/1.100.0/src/librustdoc/config.rs#L467); local `rustdoc` runs on 2026-11-25 (stable 1.100.0 and 1.102.0-nightly, Windows MSVC, temp directory outside this repository)
- summer-rs
  - [README](https://github.com/summer-rs/summer-rs/blob/master/README.md), [migration post](https://summer-rs.github.io/blog/migrate-spring-rs-to-summer-rs), [summer CHANGELOG](https://github.com/summer-rs/summer-rs/blob/master/summer/CHANGELOG.md)
  - Core: [app.rs](https://github.com/summer-rs/summer-rs/blob/master/summer/src/app.rs), [plugin/](https://github.com/summer-rs/summer-rs/tree/master/summer/src/plugin), [config/](https://github.com/summer-rs/summer-rs/tree/master/summer/src/config), [summer-macros](https://github.com/summer-rs/summer-rs/tree/master/summer-macros/src)
  - Web: [summer-web lib.rs](https://github.com/summer-rs/summer-rs/blob/master/summer-web/src/lib.rs), [extractor.rs](https://github.com/summer-rs/summer-rs/blob/master/summer-web/src/extractor.rs)
- Rocket
  - [CHANGELOG (v0.6-rc)](https://github.com/rwf2/Rocket/blob/v0.6-rc/CHANGELOG.md)
  - Guide: [fairings](https://rocket.rs/guide/v0.6-rc/fairings/), [state](https://rocket.rs/guide/v0.6-rc/state/), [configuration](https://rocket.rs/guide/v0.6-rc/configuration/)
  - API: [Fairing](https://api.rocket.rs/v0.6-rc/rocket/fairing/trait.Fairing.html), [Sentinel](https://api.rocket.rs/v0.6-rc/rocket/trait.Sentinel.html), [Rocket](https://api.rocket.rs/v0.6-rc/rocket/struct.Rocket.html), [FromRequest](https://api.rocket.rs/v0.6-rc/rocket/request/trait.FromRequest.html), [rocket_dyn_templates](https://api.rocket.rs/v0.6-rc/rocket_dyn_templates/)
- Loco
  - [CHANGELOG](https://github.com/loco-rs/loco/blob/master/CHANGELOG.md), [src/app.rs](https://github.com/loco-rs/loco/blob/master/src/app.rs)
  - Docs: [AppContext and DI](https://github.com/loco-rs/loco/blob/master/website/src/content/docs/docs/explanation/appcontext-and-di.md), [configuration model](https://github.com/loco-rs/loco/blob/master/website/src/content/docs/docs/explanation/configuration-model.md), [views and assets](https://github.com/loco-rs/loco/blob/master/website/src/content/docs/docs/explanation/views-and-assets.md), [override templates](https://github.com/loco-rs/loco/blob/master/website/src/content/docs/docs/how-to/override-templates.md)
  - Ecosystem: [loco-openapi](https://github.com/loco-rs/loco-openapi-Initializer)
- Cot: [project.rs](https://github.com/cot-rs/cot/blob/master/cot/src/project.rs), [static_files.rs](https://github.com/cot-rs/cot/blob/master/cot/src/static_files.rs), [cli.rs](https://github.com/cot-rs/cot/blob/master/cot/src/cli.rs), [configuration docs](https://github.com/cot-rs/cot/blob/master/docs/configuration.md), [CHANGELOG](https://github.com/cot-rs/cot/blob/master/CHANGELOG.md)
- Topcoat: [announcement](https://tokio.rs/blog/2026-07-22-announcing-topcoat), [README](https://github.com/tokio-rs/topcoat/blob/main/README.md), [router](https://github.com/tokio-rs/topcoat/blob/main/docs/router.md), [context](https://github.com/tokio-rs/topcoat/blob/main/docs/context.md), [asset](https://github.com/tokio-rs/topcoat/blob/main/docs/asset.md), [ui](https://github.com/tokio-rs/topcoat/blob/main/docs/ui.md), [router builder.rs](https://github.com/tokio-rs/topcoat/blob/3c709400bb5403cc14a27663dde256fdb05279e9/crates/topcoat-router/src/builder.rs), [asset.rs](https://github.com/tokio-rs/topcoat/blob/3c709400bb5403cc14a27663dde256fdb05279e9/crates/topcoat-asset/src/asset.rs)
- autumn-web (all at tag `v0.11.0`; the `autumn/src` files read match the crates.io 0.11.0 package)
  - [README](https://github.com/autumn-foundation/autumn/blob/v0.11.0/README.md), [STABILITY.md](https://github.com/autumn-foundation/autumn/blob/v0.11.0/STABILITY.md), [docs.rs 0.11.0](https://docs.rs/autumn-web/0.11.0/autumn_web/), [Cargo.toml](https://docs.rs/crate/autumn-web/0.11.0/source/Cargo.toml.orig)
  - Docs: [plugins](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/plugins.md), [extensibility](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/guide/extensibility.md), [plugin assets](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/guide/plugin-assets.md), [route groups](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/guide/route-groups.md), [coming from other frameworks](https://github.com/autumn-foundation/autumn/blob/v0.11.0/docs/guide/coming-from-other-frameworks.md)
  - Core: [plugin.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/plugin.rs), [app.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/app.rs), [state.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/state.rs), [config.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/config.rs), [interceptor.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/interceptor.rs), [retention.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn/src/retention.rs), [`#[service]` service.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-macros-model/src/service.rs)
  - CLI: [plugin catalog.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-cli/src/plugin/catalog.rs), [plugin index](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-cli/plugin-index/index.toml)
  - First-party plugins: [autumn-search config.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-search/src/config.rs), [autumn-media-plugin config.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-media-plugin/src/config.rs), [rooms.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-media-plugin/src/rooms.rs), [autumn-admin-plugin lib.rs](https://github.com/autumn-foundation/autumn/blob/v0.11.0/autumn-admin-plugin/src/lib.rs)
- Leptos: [context API](https://docs.rs/leptos/0.8.23/leptos/context/index.html), [server_fn](https://docs.rs/crate/server_fn/0.8.13/source/src/lib.rs), [leptos_axum](https://docs.rs/leptos_axum/latest/leptos_axum/), [leptos_config](https://docs.rs/leptos_config/0.8.10/leptos_config/fn.get_configuration.html), [releases](https://github.com/leptos-rs/leptos/releases)
- Dioxus
  - Docs: [fullstack](https://dioxuslabs.com/learn/0.7/essentials/fullstack/), [server functions](https://dioxuslabs.com/learn/0.7/essentials/fullstack/server_functions/), [Router and State](https://dioxuslabs.com/learn/0.7/essentials/fullstack/axum)
  - API: [dioxus-server](https://docs.rs/dioxus-server/0.7.10/dioxus_server/), [manganis](https://docs.rs/manganis/0.7.10/manganis/), [manganis-macro linker.rs](https://docs.rs/crate/manganis-macro/0.7.10/source/src/linker.rs)
  - [dioxus-components](https://dioxuslabs.github.io/dioxus-components/docs)
- Shuttle: [shutdown page](https://docs.shuttle.dev/docs/shuttle-shutdown.md), [README (archived repo)](https://github.com/shuttle-hq/shuttle), [ResourceInputBuilder](https://docs.rs/shuttle-service/0.57.0/shuttle_service/trait.ResourceInputBuilder.html), [shared DB](https://docs.shuttle.dev/resources/shuttle-shared-db), [secrets](https://docs.shuttle.dev/resources/shuttle-secrets), [TechCrunch 2025-10-22](https://techcrunch.com/2025/10/22/shuttle-raises-6-million-to-fix-vibe-codings-deployment-problem/)
- Others: [Rwf](https://github.com/levkk/rwf), [Tuono](https://github.com/tuono-labs/tuono), [Reinhardt](https://github.com/kent8192/reinhardt-web) ([reinhardt-di validation.rs](https://docs.rs/crate/reinhardt-di/0.3.25/source/src/validation.rs)), [Roadster](https://github.com/roadster-rs/roadster)
- Research builds on this machine (stable 1.100.0, Windows MSVC): [research/registration](../research/registration) (link-time registration), [research/axum-composition](../research/axum-composition) (axum state and `Extension` failure modes), [research/asset-overrides](../research/asset-overrides) (template and asset layering)
