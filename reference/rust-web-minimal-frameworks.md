# Minimal Rust web frameworks vs. the Symfony composition model

Scope: router-style Rust web frameworks and their hyper/tower base, measured against Symfony's bundle composition model. Integrated frameworks (Rocket, Loco, Pavex, Cot, spring-rs, Leptos, Dioxus, ...) are covered in [rust-web-integrated-frameworks.md](rust-web-integrated-frameworks.md).

**As of:** 2026-11-25. axum 0.8.9, actix-web 4.20.0, poem 3.1.12, salvo 1.2.1, ntex 4.10.1, warp 0.4.4, viz 0.11.0, trillium 1.4.1; hyper 1.13.0, hyper-util 0.1.21, tower 0.5.3, tower-http 0.7.1, http 1.5.0; utoipa 6.0.0, utoipa-axum 0.3.0, utoipa-actix-web 0.2.0, aide 0.15.1, poem-openapi 5.1.16, salvo-oapi 1.2.1. Rust stable 1.100.0. Symfony terms as of Symfony 7.4 LTS / 8.1 (details in [symfony-composition.md](symfony-composition.md)).

Unless another link is given, API facts were read from the released crate sources (crates.io tarballs of the versions above) and match the docs.rs pages listed under [Sources](#sources). "Downloads (90 d)" is the crates.io `recent_downloads` figure on 2026-11-25; it includes transitive use (axum, hyper and tower are pulled in by tonic and others).

## 1. Yardstick

| Concept | Symfony mechanism | What "having it" would mean for a Rust web framework |
|---|---|---|
| Registry, auto-registration | Bundle class listed per environment in `config/bundles.php`; with Flex, "bundles are enabled/disabled automatically for you when installing/removing them" ([bundles](https://symfony.com/doc/current/bundles.html)) | Adding a crate activates its routes, services and middleware without app code |
| Conditional bridge | Bundle configuration enables integrations only when a package is installed (`ContainerBuilder::willBeAvailable()` in FrameworkBundle's `Configuration`); `prependExtension()` configures other bundles ([source](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/Configuration.php), [prepend](https://symfony.com/doc/current/bundles/prepend_extension.html)) | Integration A x B switches on when both are present, without the app writing it |
| Contracts | `symfony/*-contracts` interface packages ([contracts](https://symfony.com/doc/current/components/contracts.html)) | Shared trait crates that features depend on instead of on each other |
| Tag-style extension points | Tagged services collected by compiler passes / `tagged_iterator` ([tags](https://symfony.com/doc/current/service_container/tags.html)) | A feature contributes items to a collection owned by another feature |
| Decoration / override | Service decoration (the decorator receives the inner service); compiler passes for deeper changes ([decoration](https://symfony.com/doc/current/service_container/service_decoration.html), [override](https://symfony.com/doc/current/bundles/override.html)) | App or feature wraps or replaces a dependency another feature uses |
| Layered config with validation | Per-bundle config tree (`TreeBuilder`), merged from `config/packages/*` and `when@env`, validated when the container is built ([definition](https://symfony.com/doc/current/components/config/definition.html), [configuration](https://symfony.com/doc/current/configuration.html)) | Typed per-feature config, merged across layers, rejected before start if invalid |
| Resource override | "Third-party bundle templates can be overridden in the `<your-project>/templates/bundles/<bundle-name>/` directory" ([override](https://symfony.com/doc/current/bundles/override.html)) | App replaces one template/asset of a feature by path; the rest falls back to the feature |
| Environment-specific features | `['dev' => true, 'test' => true]` per bundle; `when@dev:` config blocks | Enable a feature per environment |
| Container validated before serving | Container compiled and dumped once; missing services fail the build ([compiler passes](https://symfony.com/doc/current/service_container/compiler_passes.html)) | Missing dependency fails at compile time or at startup, never per request |
| Per-feature lifecycle | `BundleInterface::boot()`, `shutdown()`, `build(ContainerBuilder)` ("only ever called once when the cache is empty") ([source, 8.1](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/BundleInterface.php)) | A feature runs setup/teardown code without the app calling it |

## 2. Frameworks covered and their status

| Framework | Latest | Released | Current major since | MSRV / edition | Downloads (90 d) | Activity (crates.io releases in last 12 months; repo) |
|---|---|---|---|---|---|---|
| axum | 0.8.9 | 2026-04-14 | 0.8.0, 2025-01-01 | 1.80 / 2021 | 178.1 M | 2; `main` carries unreleased breaking changes ([CHANGELOG](https://github.com/tokio-rs/axum/blob/main/axum/CHANGELOG.md)) |
| actix-web | 4.20.0 | 2026-11-17 | 4.0.0, 2022-02-25 | 1.89 / 2021 | 14.0 M | 12; repo pushed 2026-11-25 |
| poem | 3.1.12 | 2025-07-28 | 3.0.0, 2024-03-30 | 1.85 / 2024 | 0.92 M | 0; `master` has unreleased 4.0.0 (MSRV 1.94), pushed 2026-11-20 ([CHANGELOG](https://github.com/poem-web/poem/blob/master/poem/CHANGELOG.md)) |
| salvo | 1.2.1 | 2026-11-17 | 1.0.0, 2026-09-24 | 1.95 / 2024 | 1.08 M | 26 |
| ntex | 4.10.1 | 2026-11-24 | 4.0.0, 2026-10-08 | 1.97 / 2024 | 0.17 M | 88 (majors 3.0.0 on 2026-02-02 and 4.0.0) |
| warp | 0.4.4 | 2026-11-13 | 0.4.0, 2025-08-05 | none / 2021 | 6.9 M | 2 (0.4.3 small additions, 0.4.4 fixes); 179 open issues and 55 open pull requests |
| viz | 0.11.0 | 2025-11-17 | 0.11.0 | none / 2024 | 8 k | 0; see 5.7 for the repository move |
| trillium | 1.4.1 | 2026-10-22 | 1.0.0, 2026-05-02 | none / 2024 | 22 k | 7 |
| hyper | 1.13.0 | 2026-11-23 | 1.0.0, 2023-11-15 | 1.63 / 2021 | 306 M | 7 |
| tower | 0.5.3 | 2026-01-12 | 0.5.0, 2024-08-13 | 1.64 / 2018 | 261 M | 1 |
| tower-http | 0.7.1 | 2026-08-31 | 0.7.0, 2026-06-15 | 1.65 / 2018 | 240 M | 6 |

Other frameworks checked (smaller, or with one design point relevant to DI):

| Framework | Version (date) | Downloads (90 d) | DI-relevant design |
|---|---|---|---|
| dropshot (Oxide) | 0.18.0 (2026-10-30) | 255 k | One server context `C: Send + Sync + 'static`, read as `rqctx.context() -> &C`. "API traits" (`#[dropshot::api_description]`) put the endpoint signatures in one crate and the implementation in another; an OpenAPI document is generated from the trait alone. No middleware: "There's no mechanism in Dropshot for this." |
| rama | 0.4.0 (2026-08-19) | 97 k | Own `Service<Input>` trait (`serve(&self, input)`, no `poll_ready`); web endpoints use an axum-style `State<S>` with `FromRef`. |
| xitca-web | 0.8.3 (2026-08-29) | 3.8 k | `App::with_async_state(...)`: async, fallible state factory; "The output state is not bound to `Send` and `Sync`". `StateRef<'_, T>` borrows a field through `BorrowState<T>` (`#[derive(State)]` + `#[borrow]`), so no clone and no `Arc`; a missing projection is a compile error with a custom `diagnostic::on_unimplemented` message. |
| gotham | 0.8.1 (2026-07-25) | 36 k | Per-request `State` type map; `StateMiddleware` clones data in on every request; `State::borrow` panics if the type is absent. |
| ohkami | 0.24.10 (2026-11-14) | 2.9 k | `Context::new(v)` clones `v` into a per-request context; `Context<'_, T>` borrows it. |
| tide | 0.16.0 (2021-01-29) | 230 k | No release since 0.17.0-beta.1 (2021-12-06). |

Traction of new entrants: the frameworks first published in 2025-2026 that gained downloads are integrated ones (autumn-web, first release 2026-03-26, 139 k downloads in 90 days; topcoat, first release 2026-04-17, 124 k), outside this document's scope. The other frameworks first published in 2025-2026 (kynos, feather, tako-rs, hotaru, and rustapi-rs, which calls itself batteries-included) each have fewer than 25 k total downloads. Inventory-based auto-route add-ons for axum exist (auto_route, az-axum-route, gearbox-rs-core), each under 500 total downloads.

## 3. Base layer: hyper + tower

- **hyper 1.x**: HTTP/1 and HTTP/2 connections, no routing. hyper-util adds `server::conn::auto` and `server::graceful::GracefulShutdown` (connection-level graceful shutdown).
- **tower**: `Service<Req>` (`poll_ready` + `call(&mut self, req)`) and `Layer<S>` (wraps a service in another service). A layer is the decorator pattern applied to the request pipeline, not to dependencies. `ServiceBuilder::option_layer(Option<L>)` applies a layer conditionally.
- **`http::Extensions`**: a TypeId-keyed map on every request and response. Since http 1.0.0 (2023-11-15) every extension value must be `Clone` (the change "requires that all extensions now implement `Clone`"), besides `Send + Sync + 'static`; `insert` replaces an existing value of the same type. It carries the runtime type-map injection of axum (`Extension`), poem (`Data`), warp (`ext::get`) and viz (`State`); salvo, also on hyper, keeps its own `Depot` map, whose values need only `Send + Sync`. tower-http's `AddExtension` clones its value into each request.
- **tower-http 0.7**: trace, CORS, compression, timeouts, request-id, auth, CSRF (new in 0.7.0), `ServeDir`/`ServeFile`.
- **What it lacks**: nothing here constructs dependencies, runs per-service startup or shutdown hooks, reads configuration, or keeps a registry.
- **Who shares it**: axum, poem, salvo, warp and viz run on hyper; axum is built on tower; poem and salvo accept tower layers through a `tower-compat` feature, xitca-web through `tower-http-compat`. actix-web (`actix-http`, `actix-service`), ntex (`ntex-http`, `ntex-service`) and trillium (`trillium-http`) have their own stacks, so a tower middleware crate does not plug into them without an adapter.

## 4. Dependency injection: two families

- **Typed state**: one app-wide state type known to the router at compile time (axum `Router<S>`, ntex 4 `App<St>`, xitca-web, rama). A missing dependency is a compile error. Every feature's state must be reachable from the one type the app defines (via `FromRef`, `BorrowState` or feature-defined traits), so the app's state struct is a hand-written registry. warp closure captures are compile-checked without a shared type: each feature's filter owns its state.
- **Type map**: values keyed by `TypeId` and inserted at runtime (actix `app_data`, axum `Extension`, poem `data`, salvo `Depot`, viz `State`, trillium conn state). Any scope or middleware can register a value, but nothing checks completeness before serving; a missing value surfaces at request time, as a 500 (actix-web, axum, poem, viz), as an `Err` or `None` the handler must handle (salvo, trillium), or as a panic (gotham's `State::borrow`).
- **Mixed in practice:** a feature constructor that takes its dependencies as arguments (`blog::scope(state)`, `blog::routes(state)`) makes their presence compile-checked at the call site in every framework, but in type-map frameworks the handler side is still a runtime lookup: a type mismatch between insert and extract (for example `Data<Arc<T>>` vs `Data<T>`) is a 500. actix's debug log for that case says "Ensure that types align in both the set and retrieve calls."

| Framework | App-wide mechanism | Missing dependency | Per-request cost | Thread bounds | Async / fallible construction | Scopes expressible |
|---|---|---|---|---|---|---|
| axum | `Router<S>` + `State<T>` (`T: FromRef<S>`); or `Extension<T>` | `State`: compile error. `Extension`: 500 | `State`: the whole `S` is cloned twice per request, plus one `T` clone per extraction, so a derived `FromRef` state clones every feature's substate on every request. `Extension`: each layer's value is cloned on every request whether used or not (measured: 2 clones per request of an unused value, 4 of the extracted one) and, under `axum::serve(listener, router)`, 14 times per connection (two layers over three handlers). All figures from finalized routers ([research/axum-composition](../research/axum-composition/) check 1; method and pitfall in 5.1) | `S: Clone + Send + Sync + 'static`; handler futures `Send` | App code in `main`; per request via custom extractors (async, `Rejection`) | app, request |
| actix-web | `app_data` type map on App / Scope / Resource; `Data<T>` = `Arc<T>`; `ThinData<T>` | 500, type name only in debug log | `Data`: `Arc` clone. `ThinData`: `T::clone`. `HttpRequest::app_data::<T>()`: borrow, no clone | Per-worker values: `'static` only. Shared values: `Send + Sync`. Handler futures need not be `Send` | `App::data_factory`: async, fallible, per worker; failure aborts startup | app, worker, connection (`on_connect`), scope, request |
| poem | `EndpointExt::data(T)` into request extensions; `Data<&T>` | 500 `GetDataError` | `T::clone` per request (borrow at extraction) | `Clone + Send + Sync + 'static`; futures `Send` | App code | subtree, request |
| salvo | `affix_state` hoop into `Depot`; `#[craft]` state in `self` | `get_typed` (formerly `obtain`) returns `Err`; handler decides | `T::clone` + boxed insert per request | `Clone + Send + Sync` | App code | subtree, request |
| ntex 4 | Typed `St: web::State`; handlers get `&St`; `WebAppConfig::set_value` type map | `St`: compile error. `app_value`: `None` | None for `St` (cloned per connection) | `St: Clone`; no `Send`/`Sync` (`set_value` values: `Send + Sync`) | `web::server_with_config`: async, fallible, per worker | app, worker, connection, request (typed) |
| warp | Closure capture; `warp::ext::get::<T>()` | Capture: compile error. `ext`: 500 | `T::clone` per request (`any().map(...)`) | `Clone + Send + Sync` | App code; per request via `and_then` filters | app, request |
| viz | `Router::with(State::new(v))` into extensions | 500 "missing state type" | `T::clone` per request | `Clone + Send + Sync` | App code | app, request |
| trillium | `State::new(v)` handler; `Init` / `Handler::init` writes `Info` shared state | `Option` (`conn.state`, `conn.shared_state`) | `State`: `T::clone` per request. `shared_state`: borrow | `Send + Sync` (`State` also `Clone`) | `Init` closure / `Handler::init` at startup; no `Result`, so the server cannot be told that setup failed (the docs' example panics) | app, request |

Borrows without a per-request clone: ntex 4 (`&St`), actix-web (`HttpRequest::app_data::<T>()` returns `&T` from the worker's app data; the `Data<T>` extractor clones the `Arc` instead), xitca-web (`StateRef`), trillium (`shared_state`) and dropshot (`&C`). poem's `Data<&T>`, salvo's `get_typed` and trillium's `conn.state` borrow a value that middleware cloned into the request. Every other path clones per request, which is why the frameworks' own docs put state behind `Arc` (axum: "Wrapping your state in `Arc` makes those clones cheap"; actix: "`Data` is cheap to clone; internally, it uses an `Arc`").

## 5. Frameworks

### 5.1 axum 0.8.9

- **Modularity unit:** `Router<S>`; any tower `Service` mounts with `route_service` / `nest_service`. `merge` requires the same `S`; `nest` strips the prefix. A feature crate exports a function returning a router; there is no plugin trait.
- **Packaging (generic over the app state):**

```rust
// crate `blog`
#[derive(Clone)]
pub struct BlogState { pub db: Db }                    // Db: the feature's own handle type

pub fn router<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    BlogState: FromRef<S>,                             // "the app must be able to give me a BlogState"
{
    Router::new().route("/posts", get(list_posts))
}

async fn list_posts(State(blog): State<BlogState>) -> String { blog.db.list_posts().await }
```

  Variants: `router(state)` with `with_state` applied inside (the feature owns its state; the app passes constructed dependencies); handlers reading `Extension<T>` set by an app layer (runtime-checked). These styles and bridge options are exercised in [research/axum-composition](../research/axum-composition/).
- **Merging a self-contained router into a stateful app:** a feature router that applies its own state and is typed `Router` (= `Router<()>`) cannot be merged into an app router whose own routes still need `AppState`. `merge` takes `R: Into<Router<S>>` and the only conversion into `Router<S>` is the identity, so merging a `Router<()>` fixes the app router's `S` to `()`. rustc then blames the app's own, correct handler and never mentions the merge: E0277 at `.route("/", get(dashboard))` (unsatisfied bound `Handler<(ViaParts, State<AuditState>), ()>`, a handler for a router without state) and E0308 at `.with_state(state)` ("expected `()`, found `AppState`") ([research/axum-composition](../research/axum-composition/) check 3, probe `c3_bundle_into_stateful_router`; the snapshot matches stable 1.100.0). Two fixes:
  - The app calls `with_state` on its own routes before the merge (the pattern in the [`merge` docs](https://docs.rs/axum/0.8.9/axum/struct.Router.html#method.merge), "Merging routers with state"); app routes added after the merge can then no longer extract `State<AppState>`.
  - The feature returns a generic `Router<S>` with its state applied inside (`fn router<S>(deps) -> Router<S>`), as the [`with_state` docs](https://docs.rs/axum/0.8.9/axum/struct.Router.html#method.with_state) recommend for routers that are merged or nested ("If you are nesting/merging the router it is recommended to use a generic state type on the resulting router"). The research build's `audit::with_state::router(state) -> Router<S>` merges into a `Router<AppState>` this way (check 4 approach C, check 5).
- **State/DI:** `Router<S>` "means a router that is _missing_ a state of type `S`"; only `Router<()>` can be served, so missing state is a compile error. `#[derive(FromRef)]` (feature `macros`) generates one projection per field of the app state. Handlers receive state by value (`Handler::call(self, req, state: S)`); `State<T>` extraction calls `T::from_ref(&S)`, a clone. Before that, each request clones the whole `S` twice (the route clone and `HandlerService::call`), so with a derived `FromRef` state every feature's substate is cloned on every request, including features the route does not use; an `Arc`-wrapped state with hand-written `FromRef` impls avoids this ([research/axum-composition](../research/axum-composition/)). The missing-state error is always a compile error, but its text depends on inference over axum's blanket `impl<T: Clone> FromRef<T> for T`: the research build got errors that name a substate that is present (`UsersState: FromRef<audit::AuditLog>` when the audit log was missing), and the text changed when an unrelated `FromRef` impl appeared elsewhere in the dependency graph. `Extension<T>`: missing → 500 "Missing request extension: Extension of type `T` was not found. Perhaps you forgot to add it?". Closure captures and task-locals are the other documented options. axum constructs nothing: async, fallible setup happens in `main` before `serve`; per-request construction is a custom `FromRequestParts` extractor.
- **Clone counts, how measured:** every axum clone figure in this document is from a finalized router, counted by [research/axum-composition](../research/axum-composition/) check 1 the way a server runs one.
  - Per connection, `axum::serve(listener, router)` calls `self.clone().with_state(())` ("call `Router::with_state` such that everything is turned into `Route` eagerly rather than doing that per request"). `with_state` converts every handler still held as a handler (`MethodEndpoint::BoxedHandler`) into a `Route` and applies the layers `Router::layer` stored with it. Because the clone shares the router's `Arc`, it first deep-copies the router's endpoints, cloning the state and layers each one holds. Measured per connection: 14 clones of each `Extension` layer value (two layers over three method handlers; `MethodRouter::layer` attaches a layer to each method handler, so the count grows with the handlers it wraps) and 3 of each substate of a derived `FromRef` state (one per method handler). `into_make_service()` converts once, up front, and per connection only clones the router's `Arc` (`IntoMakeService::call` returns `self.svc.clone()`).
  - Per request, hyper-util's `TowerToHyperService` clones the finalized router and calls `oneshot` on the clone (`Oneshot::new(self.service.clone(), req)`). Check 1 does the same, so its per-request figures (section 4, State/DI above) are those of a served router.
  - Pitfall: `oneshot` on a router that never went through `with_state` (the `Extension` style, where the app only calls `layer`) converts the matched handler and re-applies its layers on every request (`handler.clone().into_route(state)` in `MethodRouter::call_with_state`), so clone counts measured that way include work a server does once per connection. Routers that end in `with_state(state)` (the `FromRef` styles, self-contained feature routers) are already converted. axum's `with_state` docs recommend `.with_state(())` before serving a stateless router, since it "gives axum a chance to update some internals in the router which may impact performance and reduce allocations".
- **Middleware:** tower `Layer`. `Router::layer` wraps only routes added before the call ("Additional routes added after `layer` is called will not have the middleware added"), so later layers are outer; `route_layer` runs only for matched routes; `ServiceBuilder` runs top to bottom; `middleware::from_fn(_with_state)`, `from_extractor`. Middleware errors must be converted (`HandleErrorLayer`) because "If hyper receives an error the connection will be closed without sending a response".
- **Startup checks:** overlapping routes, merging two routers that both have fallbacks, and empty or wildcard `nest` paths panic while the router is built, before serving. The overlap panic ("Overlapping method route. Handler for `GET /health` already exists") does not name the feature that registered either route, and an app route on a path a merged feature already serves panics the same way, so the app cannot override a feature's route ([research/axum-composition](../research/axum-composition/)).
- **Config / templates / static:** none built in. Static: tower-http `ServeDir` (`.fallback(svc)` chains a second service), memory-serve 2.4.0, rust-embed 8.14.0. Templates: askama 0.16.1 + askama_web 0.16.0 (feature `axum-0.8`), minijinja 3.1.0, tera 2.4.0, axum-template 3.0.0. Config: by convention config 0.15.27 or figment 0.10.19.
- **Lifecycle:** `serve(..).with_graceful_shutdown(signal)`. No startup hook, no per-feature shutdown hook; state drops when the server future ends.
- **Extension points:** integration crates depend on `axum-core` for `FromRequest(Parts)` / `IntoResponse` ("less likely to receive breaking changes"). OpenAPI: see section 6. Feature ecosystems ship trait + layer + extractor: tower-sessions (`SessionStore` in tower-sessions-core 0.15.0, implemented by separate redis / sqlx / moka store crates), axum-login 0.19.0 (`AuthnBackend`, implemented by the app). Errors: `IntoResponse` per error type. Health: nothing built in; axum-health 0.2.1 offers a `HealthIndicator` trait with hand registration (`with_indicator`), 835 downloads in 90 days.
- **Glue for two features:**

```rust
#[derive(Clone, FromRef)]
struct AppState { blog: blog::BlogState, users: users::UsersState }  // hand-written registry

let db = Db::connect(&settings.db_url).await?;                     // async + fallible: app code
let state = AppState {
    blog: blog::BlogState { db: db.clone() },
    users: users::UsersState::new(db).await?,
};
let app = Router::new()
    .nest("/blog", blog::router())
    .nest("/users", users::router())
    .layer(TraceLayer::new_for_http())                             // must follow the routes
    .with_state(state);                                            // Router<AppState> -> Router<()>
axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()).await?;
```

### 5.2 actix-web 4.20.0

- **Modularity unit:** `fn(&mut web::ServiceConfig)` for `App::configure`, or a `Scope` / `Resource` (`HttpServiceFactory`) for `App::service`. `ServiceConfig` has `service`, `route`, `app_data`, `configure`, `default_service`, `external_resource`; it has no `wrap` and no `data_factory`, so feature-owned middleware must sit on a `Scope`.
- **Packaging:**

```rust
// crate `blog`
pub fn scope(state: web::Data<BlogState>) -> impl HttpServiceFactory {
    web::scope("/blog")
        .app_data(state)                         // scope-level; the "closest" Data<T> wins
        .wrap(middleware::Compress::default())   // feature middleware only via a Scope
        .route("/posts", web::get().to(list_posts))
}
async fn list_posts(st: web::Data<BlogState>) -> impl Responder { st.list_posts().await }
```

- **State/DI:** `app_data<U: 'static>` stores any value at App, Scope or Resource level; extraction returns "the 'closest' instance of the type". `Data<T>` wraps `Arc<T>`; `ThinData<T: Clone>` (4.9) clones `T` per extraction for types that are already handles; `Data<dyn Trait>` is built from `Arc<dyn Trait>`. Missing `Data<T>` → 500 "Requested application data is not configured correctly. View/enable debug logs for more details." `HttpServer::new` takes a factory (`Fn() -> I + Send + Clone + 'static`) that "is called on each worker thread independently": values built inside it are per worker and need neither `Send` nor `Sync`; values shared by all workers are built outside and cloned in. `HttpRequest::app_data::<T>()` returns `Option<&T>` without cloning; `HttpServer::on_connect` stores per-connection values that `HttpRequest::conn_data::<T>()` reads. The `Handler` trait puts no `Send` bound on futures.
- **Async init:** `App::data_factory(|| async { Ok::<_, E>(v) })` runs per worker "before the server starts accepting requests"; an `Err` is logged ("Can not construct data instance") and the server future returns `Err` ("Can not start server service N", actix-server 2.10.0).
- **Middleware:** `Transform` + `Service` pairs; `wrap`, `wrap_fn`, `middleware::from_fn` (4.9). "executed in opposite order as registration": the last `wrap` is outermost; App middleware runs before Scope middleware. `middleware::Condition::new(bool, mw)`; `ErrorHandlers` per status code; `Error::add_response_mapper()` (4.15) lets middleware rewrite error responses.
- **Routing checks:** routes match "in the order that the routes were declared"; "the first match is used" ([url-dispatch](https://actix.rs/docs/url-dispatch)); overlaps are accepted silently. The `experimental-introspection` feature (4.13) reports routes and "reachability hints for routes that may be shadowed by registration order", "intended for local/non-production use".
- **Config / templates / static:** none in core. actix-files 0.7.5 (`Files`, with `default_handler` as fallback); actix-settings 0.10.0 (one TOML file holding the server settings plus one app-defined `application` section, with per-field environment overrides; 1.5 k downloads in 90 days); askama_web (`actix-web-4`), tera, minijinja.
- **Lifecycle:** `data_factory` for init; `shutdown_timeout` (default 30 s), `shutdown_signal(fut)` (4.11), `disable_signals`, `on_connect`. No per-feature shutdown hook.
- **Extension points:** utoipa-actix-web 0.2.0 collects paths from `service(...)` / `configure(...)` calls on `App::into_utoipa_app()`; `ResponseError` trait per error type.
- **Glue for two features:**

```rust
let db = Db::connect(&settings.db_url).await?;
let blog = web::Data::new(blog::BlogState::new(db.clone()));   // built outside: shared by workers
let users = web::Data::new(users::UsersState::new(db));
HttpServer::new(move || {                                      // runs once per worker thread
    App::new()
        .wrap(middleware::Logger::default())
        .service(blog::scope(blog.clone()))
        .service(users::scope(users.clone()))
})
.bind(("0.0.0.0", 8080))?
.run()
.await?;
```

### 5.3 poem 3.1.12

- **Modularity unit:** any `Endpoint`; `Route::at`, `nest` (strips the prefix), `nest_no_strip`. With poem-openapi, a struct with an `#[OpenApi]` impl block.
- **Packaging:**

```rust
pub fn routes(state: BlogState) -> impl Endpoint {
    Route::new().at("/posts", get(list_posts)).data(state)   // visible in this subtree only
}
#[handler]
async fn list_posts(Data(st): Data<&BlogState>) -> String { st.list_posts().await }
```

- **State/DI:** `EndpointExt::data(T)` is the `AddData` middleware: on every request it inserts `T::clone()` into the extensions (`T: Clone + Send + Sync + 'static`); `Data<&T>` borrows it. Missing → `GetDataError` → 500 "data of type `T` was not found." No framework-run construction. `Endpoint: Send + Sync`, futures `Send`.
- **Startup checks:** `Route::at` / `nest` panic on duplicate routes; `try_at` / `try_nest` return a `Result`.
- **Middleware:** `Middleware<E>` turns one endpoint into another; `with`, `with_if(bool, mw)`, `before`, `after`, `around`. `ep.with(A).with(B)` makes B outermost. tower layers through `tower-compat`.
- **Built-ins:** `StaticFilesEndpoint`, `EmbeddedFilesEndpoint` (rust-embed), Fluent i18n (`I18NResources::builder().add_path(..).add_ftl(..)`), sessions, CSRF, OpenTelemetry, Prometheus, ACME. i18n sources cannot override each other: `build()` uses fluent's `add_resource`, which reports `FluentError::Overriding` for an existing message id ([fluent-bundle](https://docs.rs/fluent-bundle/latest/fluent_bundle/bundle/struct.FluentBundle.html)), and poem propagates that as an error. No templates, no config.
- **Lifecycle:** `Server::run_with_graceful_shutdown(ep, signal, timeout)`. No startup hook.
- **Extension points:** poem-openapi `OpenApiService::new((UsersApi, BlogApi), title, version)`; `OpenApi` is implemented for tuples of up to 16 API types (a tuple is itself an `OpenApi`, so tuples nest), and the app lists every API type. Errors: `ResponseError`, `catch_error`, `catch_all_error`.
- **Glue for two features:** `Route::new().nest("/blog", blog::routes(b)).nest("/users", users::routes(u)).with(Tracing)`, then `Server::new(TcpListener::bind("0.0.0.0:3000")).run(app).await?`. Each feature's dependencies are still constructed in `main`.

### 5.4 salvo 1.2.1

- **Modularity unit:** a `Router` tree (`push`, `with_path`, `hoop`, `goal`, verb methods) under a root `Service`. Anything implementing `Handler` (`#[handler]` on a fn or impl) is an endpoint or a middleware. salvo-craft's `#[craft]` turns `&self` methods into handlers, so a struct carries its dependencies.
- **Batteries as Cargo features** of the `salvo` umbrella crate (cors, session, jwt-auth, oapi, serve-static, proxy, rate-limiter, cache, acme, otel, craft, affix-state, rfc9457, tower-compat, ...). Enabling a feature makes a sub-crate available; wiring it in is still app code.
- **Packaging:**

```rust
pub fn router(state: BlogState) -> Router {
    Router::with_path("blog")
        .hoop(affix_state::inject(state))             // clones state into the Depot per request
        .push(Router::with_path("posts").get(list_posts))
}
#[handler]
async fn list_posts(depot: &mut Depot) -> Result<String, StatusError> {
    let st = depot.get_typed::<BlogState>().map_err(|_| StatusError::internal_server_error())?;
    Ok(st.list_posts().await)
}
```

- **State/DI:** `Depot` is a per-request map keyed by string or `TypeId` (`Send + Sync` values). `affix_state::inject` / `insert` is a hoop that clones each value into the Depot on every request (`T: Clone + Send + Sync`). `get_typed::<T>()` returns a `Result`, so a missing value is a handler-level runtime branch (`obtain` remains as an alias, deprecated since 0.94.0). `Handler` is an `#[async_trait]` trait (one boxed future per call).
- **Middleware:** hoops are Handlers. For the matched branch, hoops run root to leaf in registration order, then the goal ("Handlers in that list are executed in order"); `FlowCtrl::call_next` for around logic, `skip_rest` to stop; `hoop_when(hoop, predicate)`; `Service::hoop` runs for every request, including unmatched ones. `Catcher` chains render empty 4xx/5xx responses (HTML / JSON / XML by `Accept`).
- **Routing checks:** "Invalid path patterns are logged and converted into a filter that never matches" (`try_with_path` / `try_path` return a `Result`). Matching is depth-first in `push` order; the first branch reaching a goal wins; duplicates are not reported.
- **Static / templates / config:** `StaticDir::new([roots])`: "Roots are searched in configured order ... The first matching resource wins", a filesystem override chain; `static_embed` for rust-embed. No template integration (askama_web has no salvo feature), no config.
- **Lifecycle:** `Server::serve` / `try_serve`; `ServerHandle::stop_graceful(timeout)` / `stop_forcible`. No startup hook.
- **Extension points:** salvo-oapi's `#[endpoint]` expands to `inventory::submit!(EndpointRegistry::save(type_id, creator))`; `OpenApi::new(..).merge_router(&router)` walks the mounted router and looks up each handler's `TypeId` in that registry (linear scan in `EndpointRegistry::find`). Routes mounted from any crate are documented without being listed. This is the only link-time registry in the frameworks covered, and it carries documentation metadata only.
- **Glue for two features:** `Service::new(Router::new().push(blog::router(b)).push(users::router(u))).hoop(Logger::new()).catcher(Catcher::default())`, then `Server::new(TcpListener::new("0.0.0.0:8698").bind().await).serve(service).await`.

### 5.5 ntex 4.10.1

- **Lineage:** actix-style API (App / Scope / Resource / `configure`) on its own HTTP stack and `ntex-service` 5.
- **State/DI (redesigned in 4.0, 2026-10-08, [migration guide](https://github.com/ntex-rs/ntex/blob/main/ntex/migration_3to4.md)):**
  - `App<St: web::State>` has one typed app state; `State::Error` selects the app's error domain.
  - `web::server_with_config(cfg, factory)`: `ServerAppConfig::create(&self) -> io::Result<State>` is async and fallible and runs once per worker; the state needs only `Clone + 'static` (no `Send`/`Sync`); "the server and `HttpService` clone the state for each connection".
  - Handlers registered with `to_with_state` receive `&St` (no per-request clone), then the typed request-local state, then extractors.
  - Filters run after middleware and before routing; `WebRequest::map_state` changes the request-local state type, so an auth filter turning `WebRequest<()>` into `WebRequest<User>` makes `User` a compile-checked handler argument.
  - Removed in 4.0: the `web::types::State` extractor and `App::state()`. Extra typed values go to `WebAppConfig::set_value()` and are read with `HttpRequest::app_value()` (`Option`).

```rust
#[derive(Clone)]
struct AppSt { greeting: &'static str }
impl web::State for AppSt { type Error = web::DefaultError; }

async fn index(st: &AppSt, _req_state: ()) -> web::HttpResponse {
    web::HttpResponse::Ok().body(st.greeting)
}

web::server_with_config(
    async || Ok::<_, io::Error>(AppSt { greeting: "hi" }),    // per worker, async, fallible
    async |_| web::App::<AppSt>::new().route("/", web::get().to_with_state(index)),
)
.bind("127.0.0.1:8080", SharedCfg::default())?
.run()
.await
```

- **Feature packaging:** `App::configure` passes `&mut ServiceConfig<St, Out>`, so a feature's configure function targets the app's concrete `St` or is generic with a trait bound on `St` defined by the feature; ntex 4.10 has no `FromRef`-style projection. `App::configure` exists only before the first route or service: it returns `AppServices`, which has no `configure`. Several features are therefore configured from one closure or mounted as `Scope`s (which do have `configure`).
- **Middleware:** since 4.0 the first registered middleware is outermost (reversed from ntex 3). `Service` has async `ready()` and `shutdown()` methods.
- **Static / templates / config:** ntex-files 4.7.0; nothing else.
- **Glue for two features:** an app state struct with both feature states, one `impl` of each feature's accessor trait for it, one `configure` closure calling both features, and the per-worker async factory above.

### 5.6 warp 0.4.4

- **Modularity unit:** a `Filter` value. A feature returns `impl Filter<Extract = (impl Reply,), Error = Rejection> + Clone`; composition uses `and`, `or`, `map`, `and_then`; `boxed()` erases the type.

```rust
pub fn routes(state: BlogState) -> impl Filter<Extract = (impl Reply,), Error = Rejection> + Clone {
    let with_state = warp::any().map(move || state.clone());      // clone per request
    warp::path!("blog" / "posts").and(warp::get()).and(with_state).and_then(list_posts)
}
// app glue:
// warp::serve(blog::routes(b).or(users::routes(u)).recover(handle_rejection).with(warp::log("app")))
//     .run(([0, 0, 0, 0], 3030)).await;
```

- **State/DI:** closure capture (compile-time); `warp::ext::get::<T>()` reads request extensions, missing → `MissingExtension` → 500.
- **Middleware / errors:** filters plus `with(wrapper)` (log, trace, CORS, compression); errors are `Rejection`s handled by `recover`.
- **Static / lifecycle:** `warp::fs::dir` / `file`; `Server::graceful(signal)`; `run(addr)` panics if binding fails.
- **Status:** 0.4.0 (2025-08-05) moved to hyper 1, put `serve` behind the `server` feature and removed TLS; 0.4.1 to 0.4.4 are fixes and small additions ([CHANGELOG](https://github.com/seanmonstar/warp/blob/master/CHANGELOG.md)).

### 5.7 viz 0.11.0

- **Modularity unit:** `Router` (verb methods, `route`, `resources`, `nest`) and the `Handler` trait (`#[async_trait]`). `Router::with(transform)` maps every handler registered so far, so a later `with` is outer and does not reach routes added afterwards.
- **State/DI:** `Router::with(State::new(v))` wraps each handler, which inserts `v.clone()` into the extensions on every request; read with the `State<T>` extractor or `req.state::<T>()`; missing → 500 "missing state type `T`".
- **Built-ins:** cookies, sessions, CSRF, CORS, limits, OpenTelemetry, `embed` / `fs` handlers; templates only as examples; no config. Lifecycle: `serve(listener, router).signal(fut)`.
- **Glue:** `Router::new().nest("/blog", blog::router(b)).nest("/users", users::router(u))` with each feature's `State` transform inside its own router.
- **Status:** last release 0.11.0 (2025-11-17). `github.com/viz-rs/viz` returns 404 on 2026-11-25 and is absent from the organization's repository list; the code continues as `vidi` ([github.com/viz-rs/vidi](https://github.com/viz-rs/vidi), a repository created 2020-04-06 with 502 commits, consistent with a rename; crate `vidi` 0.1.0 on 2025-12-06 with viz's crates.io description, 348 total downloads).

### 5.8 trillium 1.4.1

- **Modularity unit:** `Handler`. Routers, middleware, endpoints and whole apps are Handlers. A tuple runs its members' `run` in order until one halts, then `before_send` "whether or not the conn was halted", in reverse order. `init(&mut self, &mut Info)` performs "one-time async set up ... before the server starts accepting requests". Routers nest by mounting a handler at a wildcard path; "It should be possible to nest different types of routers (and different versions of router crates) within each other as long as they all depend on the same version of the `trillium` crate." Runtime adapters (tokio, smol, async-std) are separate crates. Since 1.0 the trait uses return-position `impl Future` (no `async_trait`).
- **Packaging:**

```rust
pub fn handler(state: BlogState) -> impl Handler {
    (State::new(state), Router::new().get("/posts", list_posts))   // State clones per request
}
async fn list_posts(conn: Conn) -> Conn {
    let posts = match conn.state::<BlogState>() {
        Some(st) => st.list_posts(),                                // Option: runtime branch
        None => return conn.with_status(500).halt(),
    };
    conn.ok(posts)
}
// app glue:
// trillium_tokio::run(Router::new().all("/blog/*", blog::handler(b)).all("/users/*", users::handler(u)));
```

- **State/DI:** `State<T: Clone + Send + Sync>` inserts a clone into conn state per request; `Init::new(|info| async move { info.with_shared_state(db) })` builds shared state at startup, read by borrow with `conn.shared_state::<T>()`. `Init` returns `Info`, not a `Result`, so setup has no error path to the server; the docs' example panics with `.expect`.
- **Ecosystem:** separate crates for router, api (extractors), static (filesystem), static-compiled (compile-time embedding), sessions, cookies, proxy, websockets, askama / tera / handlebars templates. No config.
- **Lifecycle:** `Handler::init`, `Init`; graceful shutdown through `Swansong` (`conn.swansong()`, `Info::swansong()`).

## 6. Cross-crate extension points and middleware order

| Framework | OpenAPI aggregation across crates | Error to response | Middleware order |
|---|---|---|---|
| axum | utoipa `OpenApi::merge` / `nest`; utoipa-axum `OpenApiRouter` (routes and spec collected together; `nest`, `merge`, `split_for_parts`); aide `ApiRouter` + `finish_api`. Each feature returns its spec; the app merges | `IntoResponse` per error type; `HandleErrorLayer` for middleware errors | `Router::layer`: last added is outermost, applies to routes added before. `ServiceBuilder`: first listed is outermost |
| actix-web | utoipa-actix-web: `into_utoipa_app()` collects from `service` / `configure` | `ResponseError`; `ErrorHandlers` per status; `Error::add_response_mapper` | last `wrap` is outermost; App before Scope |
| poem | poem-openapi: tuple of API types (up to 16 per tuple; tuples nest) | `ResponseError`; `catch_error`, `catch_all_error` | last `with` is outermost |
| salvo | salvo-oapi: `merge_router(&router)` + `inventory` registry, automatic for mounted `#[endpoint]`s | `Scribe` / `Writer`; `Catcher` chain for empty 4xx/5xx | registration order, root to leaf; `Service::hoop` for every request |
| ntex | framework-agnostic utoipa derive only | `WebResponseError<St, St::Error>`, rendered with app state | first registered is outermost (since 4.0) |
| warp | utoipa derive only | `Rejection` + `recover` | order of the filter expression |
| viz | utoipa derive only | `IntoResponse` / `Error` | last `with` is outermost |
| trillium | none found | status and body set on `Conn` | tuple order for `run`; reverse for `before_send` |

- No crates.io integration crate was found for ntex, viz or trillium OpenAPI (2026-11-25); utoipa's derives work without a router integration.
- Health checks: none of the eight frameworks has one built in; each app writes its own route and aggregates checks by hand.
- No framework attaches an ordering key (priority) to middleware: order is positional, and the rule differs per framework (and changed between ntex 3 and 4). A feature crate cannot declare "run after authentication"; the app places it.

## 7. Composing two independent features: what the app writes

The same steps appear in every framework:

1. **Dependencies:** add both crates to `Cargo.toml`. Cargo feature unification can switch on code paths one feature asked for in a crate the other also uses. Features are unified across every package selected in one cargo invocation, so building two apps together (`cargo build --workspace`, CI) can switch a feature-gated integration on, or break the build, in an app that did not ask for it; per-package unification (`resolver.feature-unification`) is still nightly-only in Cargo 1.100 ([research/axum-composition](../research/axum-composition/), [research/registration](../research/registration/)).
2. **Construction:** build each feature's dependencies in `main`, in dependency order, with `.await?` on each fallible step; decide which values are shared (`Arc`, `Data`) and which are per worker. Exceptions that let the framework run async init: actix `data_factory`, ntex `server_with_config`, trillium `Init` / `Handler::init`.
3. **Registration:** typed-state frameworks need an edit to the app state type per feature (field plus `FromRef` or a trait impl); type-map frameworks need one `app_data` / `data` / `inject` / `State` call per value, unchecked.
4. **Mounting:** `nest` / `merge` (axum; a feature router typed `Router<()>` merges only into a router whose own routes need no state, 5.1), `service` / `configure` (actix-web; ntex allows one app-level `configure`), `nest` (poem, viz), `push` (salvo), `or` (warp), wildcard routes (trillium). The app chooses path prefixes; conflicts surface as startup panics (axum, poem), are accepted silently with the first match winning (actix-web, ntex, salvo, warp's `or`), or silently replace the earlier handler for the same path and method (viz).
5. **Cross-cutting order:** place tracing, auth, compression and CORS by each framework's order rule (section 6).
6. **Aggregates:** merge OpenAPI documents, error mappers and health checks.
7. **Bridges:** when `users` must report to `audit` only if both are installed, no framework offers a hook. The options are a Cargo feature on one crate (compile-time; the crate names the other), or a shared trait crate plus an adapter in the app:

```rust
// crate `user-events` (shared trait); `users` depends on it, not on `audit`
pub trait UserEvents: Send + Sync + 'static { fn created(&self, user_id: u64); }

// app crate: the bridge is app code, and so is the decision to install it
struct AuditUserEvents(audit::AuditLog);
impl user_events::UserEvents for AuditUserEvents {
    fn created(&self, id: u64) { self.0.record(format!("user.created {id}")) }
}
let users = users::UsersState::new(db.clone(), Some(Arc::new(AuditUserEvents(audit_log.clone()))));
```

  With `Option<Arc<dyn UserEvents>>` as above, the uninstalled case costs a `None` check and the installed case one `Arc` plus a dynamic call per event. research/axum-composition measured no extra allocation per call for a `dyn` sync hook compared with a direct or generic call, and one extra allocation per call for a `dyn` async hook, because a trait with `async fn` is not dyn compatible and has to return a boxed future. Bridge variants (Cargo feature, optional dependency, `dyn` trait, generic parameter) are compared in [research/axum-composition](../research/axum-composition/); Cargo weak features as bridges in [research/registration](../research/registration/); the general Cargo mechanisms in [rust-ecosystem.md](rust-ecosystem.md).

## 8. Gap table

"none" means no mechanism in the framework or its first-party crates as of the versions above.

| Symfony concept | axum | actix-web | poem | salvo | ntex | warp | viz | trillium |
|---|---|---|---|---|---|---|---|---|
| Registry / auto-registration on install | none; app calls `nest`/`merge` | none; app calls `configure`/`service` | none; app calls `nest` | none for routes; `#[endpoint]` docs auto-collected via `inventory` | none; one app-level `configure` | none; `or` chain | none; `nest` | none; handler tuple |
| Conditional bridges | none (Cargo features, app glue) | none (Cargo features, app glue) | none (Cargo features, app glue) | none (Cargo features, app glue) | none (Cargo features, app glue) | none (Cargo features, app glue) | none (Cargo features, app glue) | none (Cargo features, app glue) |
| Contracts | per-crate traits; `axum-core`; state needs as `FromRef<S>` bounds | per-crate traits; `Data<dyn Trait>` | per-crate traits | per-crate traits | `State` trait; feature-defined traits on `St` | per-crate traits | per-crate traits | `Handler` in the `trillium` core crate |
| Tag-style extension points | none; collections built by hand | none | none (OpenAPI tuple listed by app) | `inventory` for OpenAPI metadata only | none | none | none | none |
| Decoration / override of a dependency | none; app builds the value; inner `Extension` replaces outer (type-map insert) | closest `app_data` shadows outer | none; inner `data` replaces outer (type-map insert) | none; later Depot insert replaces earlier | none; filters can replace request state | none | none; inner `State` replaces outer | none; later `State` replaces earlier |
| Layered config with validation | none | none in core; actix-settings (one TOML file: server settings plus one app-defined section) | none | none | none (`set_value` stores typed values) | none | none | none |
| Resource (template/asset) override | none; `ServeDir::fallback` chain by hand | none; `Files::default_handler` chain by hand | none; i18n rejects duplicate ids | `StaticDir` multi-root, first hit wins (files only) | none | none | none | none |
| Environment-specific features | none; `cfg`, Cargo features, `option_layer` | none; `middleware::Condition` | none; `with_if` | none; `hoop_when` (per request) | none | none | none | none; `Option<H>` is a Handler |
| Container validated before serving | partly: state at compile time, route conflicts at startup; `Extension` unchecked | no: `Data` missing is a 500; `data_factory` errors stop startup | no: `Data` missing is a 500; duplicate routes panic at startup | no: Depot lookups at request time; bad paths logged only | partly: `St` and request state at compile time; `app_value` at runtime | yes for captured state; `ext::get` unchecked | no: 500 at request time | no: `Option` at request time; a failing `init` has no error return (the docs' example panics) |
| Per-feature boot / shutdown | none | per-worker `data_factory` only | none | none | `Service::shutdown()`; per-worker state factory | none | none | `Handler::init` (boot only) |

## 9. Systematic gaps

- **No registry, so the app is the registry.** Every framework needs the app to name each feature in two to five places (dependency, construction, state registration, mount, middleware placement). For axum, research/axum-composition counted 1 to 8 glue lines per feature depending on the style, plus the `Cargo.toml` line; the one-line self-contained `router(deps)` style holds only while features share nothing. Symfony with Flex needs one step (`composer require`). The only link-time collection found (salvo-oapi with `inventory`) gathers documentation, not behaviour; third-party auto-route crates for axum have negligible adoption. Link-time collection alone would not reach one step: rustc does not link a dependency that no code names, so its `linkme`/`inventory` registrations vanish unless the app names the crate once, for example with `use feature as _;` ([research/registration](../research/registration/)).
- **The object graph is built by hand.** Frameworks transport values to handlers; they do not construct them. Construction order, async and fallible setup, sharing decisions and error reporting live in `main`. Framework-run init exists only per worker (actix `data_factory`, ntex 4 state factory) or untyped and without an error return (trillium `Init`). No framework resolves "construct X because Y needs it". Sharing one dependency between two self-contained features means the app builds it and passes it to both; in research/axum-composition a feature that opened its own pool duplicated it, and letting `users` record into `audit`'s log pushed the app's glue for the two features from 2 to 5 lines.
- **Compile-time checking requires a central type or constructor arguments.** Typed state (axum, ntex 4, xitca-web) catches missing dependencies at compile time but makes the app's state type enumerate every feature's state and provide one projection per feature; warp-style captures avoid the central type by making every feature take its dependencies as arguments, which moves the wiring into the app's calls. Type maps (actix-web, poem, salvo, viz, trillium, axum `Extension`) let features register values independently but defer every check to the first request that needs the value. None checks a type map before serving. Both families key by exact type, so by crate version: with two versions of a shared pool crate in the graph, research/axum-composition got `expected db::Pool, found Pool` with "multiple different versions of crate `db`", and a type map would see two unrelated `TypeId`s.
- **Clone-to-share is the default cost.** Most state paths clone per request or per extraction and require `Clone + Send + Sync + 'static` (http 1.x extensions require `Clone`), so `Arc` wrapping is the documented norm whether or not a value is shared. axum clones the whole app state twice per request, including substates the route does not use ([research/axum-composition](../research/axum-composition/)). Borrow-based access without a per-request clone exists in ntex 4 (`&St`, per worker, no `Send`/`Sync`), actix-web (`HttpRequest::app_data::<T>()`), xitca-web (`StateRef`), trillium (`shared_state`) and dropshot (`&C`); poem's `Data<&T>` borrows after a per-request clone by `AddData`. Per-call boxing is also common: salvo's and viz's `Handler` traits use `async_trait`, and axum's blanket `Handler` impl for async functions returns `Pin<Box<dyn Future + Send>>`; ntex 4 stores handler futures of up to 32 machine words inline and boxes only larger ones (CHANGES 4.6.1 and 4.9.3).
- **Dependency scopes are fixed by the framework.** Available lifetimes are app, worker (actix-web, ntex, xitca-web), connection (ntex clones state per connection; actix-web `on_connect` values read with `HttpRequest::conn_data`) and request (extensions, Depot, extractors). Nothing ties one dependency's lifetime to another's (no "lives as long as its parent" relation), and shutdown order of feature state is whatever Rust's drop order gives the values the app built.
- **No conditional integration.** Bridges between features are Cargo features (decided at compile time, often by feature unification across everything built in one cargo invocation rather than by the app) or app-written adapters; nothing activates an integration because two features are both registered.
- **No multi-binding.** There is no way for several crates to contribute to one collection (health indicators, OpenAPI fragments, event listeners, template paths) without the app listing them; contributions are merged by hand (utoipa `merge`, poem-openapi tuples, axum-health `with_indicator`). Both DI families also hold one value per type: two `FromRef` fields of the same type in one axum state are rejected with E0119 ([research/axum-composition](../research/axum-composition/)), and a second type-map insert replaces the first.
- **Overrides are scoping, not decoration.** The closest-scope-wins rules (actix `app_data`, type-map replacement in poem / viz / salvo / trillium / axum `Extension`) replace a value for a subtree; no framework hands a decorator the inner instance of a dependency. Tower layers, actix transforms and salvo hoops decorate the request pipeline, and their order is positional with no priorities.
- **Configuration and resources are outside the frameworks.** No framework defines a per-feature config schema, merge order or validation step (actix-settings reads server settings plus one app-defined section from one TOML file). Static assets are served per directory or from embedded files; the override chains that exist are filesystem-only (salvo `StaticDir` roots) or hand-built fallbacks (`ServeDir::fallback`, `Files::default_handler`). askama resolves `extends` and `include` inside the deriving crate's proc macro, so a downstream crate reaches a feature's templates only through generated absolute paths (build script plus `links` metadata), and the feature's own compiled templates never see an override; a runtime loader (minijinja) supports layered overrides with a hand-written loader ([research/asset-overrides](../research/asset-overrides/), [symfony-assets-and-performance.md](symfony-assets-and-performance.md)).
- **Lifecycle is server-level.** Graceful shutdown exists everywhere, but per-feature boot and shutdown hooks exist only in trillium (`init`, boot only) and ntex (`Service::shutdown()`); elsewhere a feature's cleanup is `Drop` order of whatever the app built.

Cross-document synthesis: [gap-analysis.md](gap-analysis.md). Language features behind several of these limits (async closures, RPITIT, `diagnostic::on_unimplemented`, `Send` inference): [rust-language-features.md](rust-language-features.md).

## Sources

Symfony
- Bundles and `config/bundles.php`, Flex auto-enable: https://symfony.com/doc/current/bundles.html
- Overriding bundle templates, services, configuration: https://symfony.com/doc/current/bundles/override.html
- Tags: https://symfony.com/doc/current/service_container/tags.html; decoration: https://symfony.com/doc/current/service_container/service_decoration.html; compiler passes: https://symfony.com/doc/current/service_container/compiler_passes.html
- Config definition: https://symfony.com/doc/current/components/config/definition.html; configuration environments: https://symfony.com/doc/current/configuration.html; prepend: https://symfony.com/doc/current/bundles/prepend_extension.html; contracts: https://symfony.com/doc/current/components/contracts.html
- `willBeAvailable` use: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/Configuration.php; `BundleInterface` (8.1): https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/BundleInterface.php; releases: https://symfony.com/releases

Versions, dates, downloads
- crates.io API, e.g. https://crates.io/api/v1/crates/axum (same path for every crate named above), category listing https://crates.io/categories/web-programming::http-server; GitHub repository metadata via https://api.github.com/repos/{owner}/{repo}; open issues and open pull requests counted separately via https://api.github.com/search/issues (`repo:{owner}/{repo} is:issue is:open`, `is:pr is:open`), since the repository's `open_issues_count` includes pull requests (2026-11-25)

hyper / tower / http
- https://docs.rs/tower/0.5.3/tower/trait.Service.html, https://docs.rs/tower/0.5.3/tower/builder/struct.ServiceBuilder.html
- https://docs.rs/tower-http/0.7.1/tower_http/services/struct.ServeDir.html, CHANGELOG in the 0.7.1 crate
- https://docs.rs/http/1.5.0/http/struct.Extensions.html; http CHANGELOG 1.0.0 entry (crate source)
- https://docs.rs/hyper-util/0.1.21/hyper_util/server/graceful/struct.GracefulShutdown.html

axum
- State, `FromRef`, `Extension`, closures, task-locals: https://docs.rs/axum/0.8.9/axum/index.html#sharing-state-with-handlers
- `Router` (`with_state`, `merge`, `nest`, `layer`, `route_layer`, panics): https://docs.rs/axum/0.8.9/axum/struct.Router.html; `with_state` sections "Returning routers with states from functions" and "A note about performance": https://docs.rs/axum/0.8.9/axum/struct.Router.html#method.with_state; `merge` section "Merging routers with state": https://docs.rs/axum/0.8.9/axum/struct.Router.html#method.merge
- Router finalization: https://docs.rs/axum/0.8.9/src/axum/routing/mod.rs.html (`Router` holds `Arc<RouterInner>`; `into_inner` deep-copies when `Arc::try_unwrap` fails; `into_make_service`; `Service<IncomingStream> for Router<()>`), https://docs.rs/axum/0.8.9/src/axum/routing/method_routing.rs.html (`MethodRouter::layer`, `MethodRouter::call_with_state`, `MethodEndpoint::with_state`), https://docs.rs/axum/0.8.9/src/axum/routing/into_make_service.rs.html, https://docs.rs/axum/0.8.9/src/axum/serve/mod.rs.html (per-connection `make_service.call`, `TowerToHyperService::new`); hyper-util `TowerToHyperService::call`: https://docs.rs/hyper-util/0.1.21/src/hyper_util/service/glue.rs.html
- Middleware ordering and errors: https://docs.rs/axum/0.8.9/axum/middleware/index.html; `State`: https://docs.rs/axum/0.8.9/axum/extract/struct.State.html; `axum-core`: https://docs.rs/axum-core/0.5.6/axum_core/
- CHANGELOG (unreleased section): https://github.com/tokio-rs/axum/blob/main/axum/CHANGELOG.md
- utoipa-axum: https://docs.rs/utoipa-axum/0.3.0/utoipa_axum/router/struct.OpenApiRouter.html; utoipa: https://docs.rs/utoipa/6.0.0/utoipa/openapi/struct.OpenApi.html; aide: https://docs.rs/aide/0.15.1/aide/axum/struct.ApiRouter.html
- tower-sessions-core: https://docs.rs/tower-sessions-core/0.15.0/tower_sessions_core/session_store/trait.SessionStore.html; axum-login: https://docs.rs/axum-login/0.19.0/axum_login/trait.AuthnBackend.html; axum-health: https://docs.rs/axum-health/0.2.1/axum_health/; askama_web: https://docs.rs/askama_web/0.16.0/askama_web/

actix-web
- `App` (`app_data`, `data_factory`, `configure`, `wrap`): https://docs.rs/actix-web/4.20.0/actix_web/struct.App.html
- `Data`: https://docs.rs/actix-web/4.20.0/actix_web/web/struct.Data.html; `ThinData`: https://docs.rs/actix-web/4.20.0/actix_web/web/struct.ThinData.html; `ServiceConfig`: https://docs.rs/actix-web/4.20.0/actix_web/web/struct.ServiceConfig.html
- Middleware ordering: https://docs.rs/actix-web/4.20.0/actix_web/middleware/index.html; `Condition`: https://docs.rs/actix-web/4.20.0/actix_web/middleware/struct.Condition.html; `HttpServer` (incl. `on_connect`): https://docs.rs/actix-web/4.20.0/actix_web/struct.HttpServer.html; `HttpRequest` (`app_data`, `conn_data`): https://docs.rs/actix-web/4.20.0/actix_web/struct.HttpRequest.html
- URL dispatch order: https://actix.rs/docs/url-dispatch; CHANGES.md and `src/introspection.rs` in the 4.20.0 crate; worker start failure: `src/worker.rs`, `src/server.rs` in actix-server 2.10.0
- utoipa-actix-web: https://docs.rs/utoipa-actix-web/0.2.0/utoipa_actix_web/; actix-settings: https://docs.rs/actix-settings/0.10.0/actix_settings/

poem
- `EndpointExt`: https://docs.rs/poem/3.1.12/poem/endpoint/trait.EndpointExt.html; `Data`: https://docs.rs/poem/3.1.12/poem/web/struct.Data.html; `Route`: https://docs.rs/poem/3.1.12/poem/struct.Route.html; `Server`: https://docs.rs/poem/3.1.12/poem/struct.Server.html
- i18n: https://docs.rs/poem/3.1.12/poem/i18n/struct.I18NResourcesBuilder.html; fluent `add_resource`: https://docs.rs/fluent-bundle/latest/fluent_bundle/bundle/struct.FluentBundle.html
- poem-openapi: https://docs.rs/poem-openapi/5.1.16/poem_openapi/struct.OpenApiService.html (tuple impls in `src/base.rs`); master CHANGELOG: https://github.com/poem-web/poem/blob/master/poem/CHANGELOG.md

salvo
- `Depot` (`get_typed`; `obtain` deprecated since 0.94.0): https://docs.rs/salvo_core/1.2.1/salvo_core/struct.Depot.html; `affix_state`: https://docs.rs/salvo_extra/1.2.1/salvo_extra/affix_state/index.html
- `Router`: https://docs.rs/salvo_core/1.2.1/salvo_core/routing/struct.Router.html; `FlowCtrl`: https://docs.rs/salvo_core/1.2.1/salvo_core/routing/struct.FlowCtrl.html; catcher: https://docs.rs/salvo_core/1.2.1/salvo_core/catcher/index.html
- `StaticDir`: https://docs.rs/salvo-serve-static/1.2.1/salvo_serve_static/dir/struct.StaticDir.html; craft: https://docs.rs/salvo-craft/1.2.1/salvo_craft/
- salvo-oapi `OpenApi::merge_router`: https://docs.rs/salvo-oapi/1.2.1/salvo_oapi/struct.OpenApi.html; `EndpointRegistry` in `src/endpoint.rs` (salvo-oapi 1.2.1) and `inventory::submit!` in `src/endpoint.rs` (salvo-oapi-macros 1.2.1)

ntex
- `State`: https://docs.rs/ntex/4.10.1/ntex/web/trait.State.html; `server_with_config`: https://docs.rs/ntex/4.10.1/ntex/web/fn.server_with_config.html; `WebRequest::map_state`: https://docs.rs/ntex/4.10.1/ntex/web/struct.WebRequest.html
- `ServerAppConfig`: https://docs.rs/ntex-server/4.6.2/ntex_server/trait.ServerAppConfig.html; `WebAppConfig::set_value`: https://docs.rs/ntex/4.10.1/ntex/web/struct.WebAppConfig.html
- Migration 3 to 4 (state, middleware order): https://github.com/ntex-rs/ntex/blob/main/ntex/migration_3to4.md (also `migration_3to4.md` in the 4.10.1 crate); CHANGES.md in the crate

warp, viz, trillium
- warp: https://docs.rs/warp/0.4.4/warp/, `ext::get`: https://docs.rs/warp/0.4.4/warp/filters/ext/fn.get.html, CHANGELOG: https://github.com/seanmonstar/warp/blob/master/CHANGELOG.md
- viz: https://docs.rs/viz-core/0.11.0/viz_core/types/struct.State.html, https://docs.rs/viz-router/0.11.0/viz_router/struct.Router.html (route merging by path and method in `Router::push` / `Route::push`); vidi: https://github.com/viz-rs/vidi, https://api.github.com/repos/viz-rs/vidi (creation date)
- trillium: https://docs.rs/trillium/1.4.1/trillium/trait.Handler.html, https://docs.rs/trillium/1.4.1/trillium/struct.State.html, https://docs.rs/trillium/1.4.1/trillium/struct.Init.html, https://docs.rs/trillium/1.4.1/trillium/struct.Info.html; CHANGELOG in the 1.4.1 crate; trillium-router 0.6.0 crate docs

Other frameworks
- dropshot API traits and middleware note: https://docs.rs/dropshot/0.18.0/dropshot/
- xitca-web: https://docs.rs/xitca-web/0.8.3/xitca_web/struct.App.html, https://docs.rs/xitca-web/0.8.3/xitca_web/handler/state/struct.StateRef.html
- rama: https://docs.rs/rama-http/0.4.0/rama_http/service/web/extract/struct.State.html
- gotham: https://docs.rs/gotham/0.8.1/gotham/state/struct.State.html
