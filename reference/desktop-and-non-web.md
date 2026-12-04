# Desktop, games, CLI and embedded: plugin composition and DI

Scope: how games, desktop GUI apps, CLI tools and embedded firmware written in Rust compose functionality from plugins and manage dependencies, the prior art from IDE and desktop platforms outside Rust, and how di's ownership-driven model (attached dependents, bridges, collections) maps onto them.

As of: 2026-11-25. Rust stable 1.100. Bevy 0.20.1 · Tauri 2.12.7 (tauri-plugin 2.7.4) · Zed 1.29.3 stable, `main` at 1.31.0, gpui 0.2.2, zed_extension_api 0.7.0 · Dioxus 0.7.10 · Freya 0.5.4 · egui/eframe 0.37.0 · iced 0.14.0 · Slint 1.19.1 · Xilem/Masonry 0.4.0 · Vizia `main` (crates.io 0.4.0) · Floem `main` (crates.io 0.2.0) · Makepad `master` (crates.io 1.0.0) · Relm4 0.11.0 · clap 4.6.10 · nu-plugin 0.117.0 · embassy-executor 0.10.0, embassy-sync 0.8.0, static_cell 2.1.1, RTIC 2.4.0 · IntelliJ Platform SDK docs (build 263, the 2026.3 line) · VS Code 1.148 · OSGi Compendium R8.1 (Declarative Services 1.5) · .NET 10 LTS and .NET 11 (Microsoft.Extensions.DependencyInjection, MAUI) · Angular v22.3.

Related documents: [symfony-composition.md](symfony-composition.md) (bundles, bridges, contracts), [symfony-assets-and-performance.md](symfony-assets-and-performance.md) (resource overrides), [rust-ecosystem.md](rust-ecosystem.md) (DI crates, `inventory`/`linkme`), [rust-language-features.md](rust-language-features.md) (Send/Sync, async, errors), [rust-web-integrated-frameworks.md](rust-web-integrated-frameworks.md) (Dioxus and Leptos on the web, Pavex), [rust-web-minimal-frameworks.md](rust-web-minimal-frameworks.md) (async state factories), [gap-analysis.md](gap-analysis.md). Builds that check claims made here (compiled and run with Rust 1.100.0 on Windows MSVC): [../research/bevy-plugins/](../research/bevy-plugins/), [../research/registration/](../research/registration/), [../research/poc-2015/](../research/poc-2015/), [../research/legacy-0.2-defects/](../research/legacy-0.2-defects/), [../research/asset-overrides/](../research/asset-overrides/), [../research/axum-composition/](../research/axum-composition/).

## Key findings

- **Bevy is the closest Rust analog to Symfony bundles.** Every engine feature is a `Plugin` registered on `App`, plugins are bundled into `PluginGroup`s, and they are configured through struct fields. What Bevy lacks: declared plugin dependencies, services that the framework creates on first request, plugin configuration loaded from config files (0.19's settings system persists user settings as resources, not plugin configuration), and a documented layer for overriding shipped resources. Order and presence are checked by hand, with `is_plugin_added` followed by a panic.
- **Frameworks tie a dependent's lifetime to its parent in four ways:**
  - data relationships whose despawn cascades (Bevy `ChildOf`/`Children`, `DespawnOnExit<S>`);
  - RAII handles whose drop unsubscribes or cancels (GPUI `Subscription`/`Task`, Relm4 `Controller`, VS Code `context.subscriptions`);
  - explicit disposal trees (IntelliJ `Disposer`);
  - side tables keyed by UI node (Vizia models; Dioxus, Freya, Floem and Xilem contexts; Angular element injectors).
- **"Bridge when A and B coexist" exists at three levels:**
  - compile time: a Cargo feature plus `#[cfg]`. Something must enable the feature; the other crate merely being in the dependency graph enables nothing ([../research/registration/](../research/registration/));
  - registration time: Bevy `is_plugin_added::<A>() && is_plugin_added::<B>()`, an IntelliJ content module that loads only if all its dependencies are available, an OSGi DS component that activates only when all mandatory references are satisfied;
  - instance level: GPUI `cx.observe(&a, …)` called from B, which stays active "for as long as both" exist; in Bevy, a bridge entity related to both sides through two `linked_spawn` relationships, which is despawned when either side is ([../research/bevy-plugins/](../research/bevy-plugins/)).

  Among the runtime mechanisms, only OSGi DS and IntelliJ declare bridges as data. IntelliJ does it with optional `<depends config-file>` descriptors and with v2 content modules. Cargo can declare one only inside a single facade package that owns both optional dependencies (`b = ["dep:b", "a?/b-integration"]`), and features unify across every package built in one `cargo` invocation ([../research/registration/](../research/registration/)).
- **Extension-point collections are everywhere, and most are ordered by registration.** Examples: .NET `IEnumerable<T>`, Angular `multi: true`, IntelliJ extension points, the actions and settings Zed collects through `inventory`, per-`Workspace` action lists, and Bevy picking backends that all feed one `PointerHits` message stream.
- **Zed, the largest Rust desktop app surveyed, wires its crates by hand.** Its `main.rs` makes 98 `::init(…)` calls across a workspace of 255 crates. Actions and settings are collected through `inventory` (static constructors that run before `main`). Per-object features attach through `cx.observe_new::<Editor | Workspace>`.
- **Desktop programs have no natural request scope.** The .NET MAUI docs say `AddScoped` "has no natural scope boundary". Scopes are defined by the app: app, window, workspace or project, document or editor, entity or view, CLI invocation.
- **A missing dependency is a runtime panic by default**: Bevy `Res<T>`, Tauri `state()`, GPUI `global()`, egui `plugin()`, Dioxus `use_context`. Each has an `Option` or `try_` variant. Bevy 0.20 sends the failure through an error handler that honors severities, and offers a wrapper (`If<T>`) that skips the system instead. Without the `debug` feature, which is off by default, the message shows `<Enable the debug feature to see the name>` where the missing type's name would be.
- **Threads split along the same line.** UI object graphs in the GUI toolkits are single-threaded: GPUI's `App` lives in an `Rc`, and Dioxus contexts have no `Send` bound. Bevy is the exception: components and resources must be `Send + Sync`, and systems run in parallel. In Bevy, Tauri and egui, app-level registries and plugin objects are `Send + Sync` (Bevy `Plugin`, Tauri managed state, egui `Plugin`); GPUI's globals need only `'static`. Bevy's render world is a separate sub-app; with `PipelinedRenderingPlugin` (in `DefaultPlugins` on native `multi_threaded` builds) it runs on another thread and receives data by copy ("extract"), not by sharing.
- **Embedded DI is static:**
  - embassy tasks are statically allocated, cannot be generic, and their futures are `'static`;
  - `static_cell` turns a value initialized at runtime into a `&'static mut T`;
  - embassy-sync picks the cost of synchronization through a `RawMutex` type parameter;
  - RTIC declares resources and which tasks access them, and checks that at compile time.
- **Plugins in separate processes or sandboxes trade in-process DI for isolation and version negotiation**: cargo, git and kubectl (found on `PATH`), Nushell, mdBook, Zed's WASM extensions, the VS Code extension host.

## 0. di 0.2 terms used below

| di 0.2 mechanism | Semantics (from [`src/deps.rs`](../research/legacy-0.2-defects/di-0.2/src/deps.rs), [`src/inceptor.rs`](../research/legacy-0.2-defects/di-0.2/src/inceptor.rs), [`src/scope.rs`](../research/legacy-0.2-defects/di-0.2/src/scope.rs)) |
|---|---|
| `attach::<P, C>(f)` | Each `deps.create(p)` also builds `C = f(&deps, &mut p)` and stores it in `Scope<P>`; children get their own children recursively. `Scope` has no `Drop` impl and declares the parent field before the children, so dropping a scope drops the parent first, then the children. For a type that takes part in a bridge the parent is freed last, when its `Destructor` child drops; `explode()` drops the children first ([../research/legacy-0.2-defects/](../research/legacy-0.2-defects/), check 6). |
| `bridge::<P1, P2, C>(f)` | Creating a `P1` calls `f` against every live `P2`, and the reverse. The products are stored in the scope of the instance whose creation triggered them, the later of the pair, so a product outlives the earlier parent if that one is dropped first (research check 3). Bridged types are kept as `Arc<Mutex<_>>` in a per-pair `Inceptor`. A `Destructor` child removes an instance from the `Inceptor` when its scope drops. |
| `collectable::<C>` / `collect::<C>()` | Registered constructors for `C`; `collect` builds a `Collection<C>` of all of them (an extension-point collection). |
| `when_ready::<T>` | Runs after `T` and all its children were created; for a bridged type it runs while di holds that instance's mutex. |

Defects of the bridge mechanism that [../research/legacy-0.2-defects/](../research/legacy-0.2-defects/) reproduces: registering the same pair twice makes the first closure run k² times and the later ones never; `bridge::<A, A, _>` deadlocks on the first create; a failed `create` leaves its instance in the `Inceptor`, where it keeps pairing with new partners; a bridge registered after an instance exists never pairs with it; holding a bridged scope's lock while creating a partner deadlocks; and one panic while a lock is held poisons the pair, after which every create and drop of either type panics.

## 1. Bevy 0.20.1

Bevy describes itself in the `App::add_plugins` docs this way: "**All** engine features are implemented as plugins, even the complex ones like rendering" ([app.rs][bevy-app]).

### 1.1 Plugin lifecycle

The trait is `Plugin: Downcast + Any + Send + Sync`. Any `Fn(&mut App) + Send + Sync + 'static` is also a plugin ([plugin.rs][bevy-plugin]).

| Step | Method | Behavior |
|---|---|---|
| build | `fn build(&self, app: &mut App)` | Runs inside `add_plugins` right away. Plugins added during `build` keep insertion order, because a placeholder slot is reserved first. A panic in `build` is caught with `catch_unwind`; bookkeeping finishes, then the panic resumes. |
| ready | `fn ready(&self, app: &App) -> bool` | The runner polls it until every plugin returns `true`; every `add_plugins` call also polls it for the plugins registered so far, stopping at the first `false` (`plugins_state`). `RenderPlugin` uses it to wait for asynchronous GPU device creation (`FutureRenderResources`) ([bevy_render][bevy-render]). On bare `bevy_app` without `TaskPoolPlugin`, a `false` makes `App::run` panic in `bevy_tasks`; with it, a `ready` that never returns `true` loops forever without a log line ([../research/bevy-plugins/](../research/bevy-plugins/)). |
| finish | `fn finish(&self, app: &mut App)` | Runs after all plugins are ready, so it sees what other plugins registered. 0.17 moved the initialization of many renderer resources from `finish` into systems in the new `RenderStartup` schedule ([0.17 notes][bevy-017]). |
| cleanup | `fn cleanup(&self, app: &mut App)` | Runs after all `finish` calls, before schedules start. |
| identity | `name()` (default: type name), `is_unique()` (default: `true`) | Adding a unique plugin twice panics with "plugin was already added in application". Uniqueness and `is_plugin_added::<T>()` go through a set of names (`type_name::<T>()`), while `get_added_plugins::<T>()` downcasts by `TypeId` ([sub_app.rs][bevy-subapp]), so a `name()` override makes them disagree, and two types with the same name collide ([../research/bevy-plugins/](../research/bevy-plugins/)). |

- `PluginsState` moves through `Adding → Ready → Finished → Cleaned`. Calling `add_plugins` after `Finished` panics with "Plugins cannot be added after App::cleanup() or App::finish() has been called." ([app.rs][bevy-app]).
- A plugin added from another plugin's `finish()` is built and gets `cleanup()`, but never `ready()` or `finish()`. During its own `finish`/`cleanup` a plugin is swapped out of the registry, so `get_added_plugins::<Self>()` is empty there. `App::update()` alone runs none of `ready`/`finish`/`cleanup`; code that drives an `App` with `update()` calls `finish()` and `cleanup()` itself ([app.rs][bevy-app], [../research/bevy-plugins/](../research/bevy-plugins/)).
- No lifecycle method returns `Result`. None is async, though `ready` can poll something asynchronous. None declares dependencies.

### 1.2 Plugin groups

- The `plugin_group!` macro generates `PluginGroup` implementations. `DefaultPlugins` in 0.20.1 lists 48 plugins and sub-groups, plus one hidden internal plugin. 39 of the entries are gated by `#[cfg(feature = …)]` and a few more by `#[custom(cfg(…))]`, so Cargo features pick the plugin set at compile time ([default_plugins.rs][bevy-defaults]).
- Order matters, and comments record it: "Load this before AssetPlugin to properly register http asset sources"; "WinitPlugin needs to be after AssetPlugin because of custom cursors".
- `PluginGroupBuilder` methods ([plugin_group.rs][bevy-group]):
  - `set` replaces the config of a plugin already in the group and panics if it is absent; `try_set` does not panic.
  - `add` moves a plugin to the end. Replacing an enabled plugin logs "You are replacing plugin '…' that was not disabled."
  - `add_before::<T>` and `add_after::<T>` panic if `T` is absent.
  - Also: `try_add`, `enable::<T>`, `disable::<T>`, `add_group`.

```rust
App::new().add_plugins(DefaultPlugins.set(ImagePlugin::default_nearest()).disable::<LogPlugin>());
```

### 1.3 Dependencies between plugins

Bevy has no declaration of plugin dependencies. Insertion order is the only order. Patterns seen in the ecosystem:

| Pattern | Example | Failure mode |
|---|---|---|
| Presence check plus panic with instructions | bevy-inspector-egui 0.38 `check_plugins` panics unless `MainSchedulePlugin` and `EguiPlugin` were added first ([quick.rs][inspector-quick]) | Panic at startup; the message tells the user the order to fix |
| Add the dependency if it is missing | `if !app.is_plugin_added::<DefaultInspectorConfigPlugin>() { app.add_plugins(…) }` (same file) | Works only for unique plugins with default config; an explicit, configured add of the same plugin later panics as a duplicate ([../research/bevy-plugins/](../research/bevy-plugins/)) |
| Depend only through a resource | a system takes `Res<CoreConfig>` that another plugin should insert | Nothing fails while plugins are added or finished; the panic comes at the system's first run, after `Startup` ([../research/bevy-plugins/](../research/bevy-plugins/)) |
| Silent no-op | `PipelinedRenderingPlugin` depends on the `RenderApp` added by `RenderPlugin` "and so must be added after that plugin. If it is not added after, the plugin will do nothing" ([pipelined_rendering.rs][bevy-pipelined]) | Nothing happens and nothing reports it |
| Read another plugin's config | `app.get_added_plugins::<ImagePlugin>()[0].default_sampler` ([app.rs][bevy-app]) | Empty `Vec` if that plugin is absent |

- The official plugin guide covers Cargo features ("Features are additive"), `default-features = false`, and version tables. It says nothing about depending on other third-party plugins ([plugin guide][bevy-plugin-guide]).
- A community proposal from 2026-04, not adopted by Bevy, wants registration to produce data instead of mutating `&mut App`, with the dependency graph sorted topologically. It names dependencies, "two plugins add the same sub-plugin", and re-registering plugins during hot-patching as open problems ([proposal][bevy-declarative]).
- Dynamic loading: `bevy_dynamic_plugin` was deprecated in 0.14 ("The current dynamic plugin system is unsound and will be removed in 0.15") and is gone from the 0.15 tree ([0.14 source][bevy-dynplugin]). Since 0.17 Bevy has shipped hot patching of systems instead: `HotPatchPlugin` (Cargo feature `hotpatching`) connects to the Dioxus CLI (subsecond) ([0.17 notes][bevy-017], [hotpatch.rs][bevy-hotpatch]). It patches system code in a running app; plugin registration is not re-run, which the proposal above lists as an open problem.

### 1.4 Resources and system parameters: DI by signature

- A resource is one value per type per `World`.
  - `insert_resource` adds or replaces one.
  - `init_resource::<R: FromWorld>()` builds the value immediately and skips if one exists.
  - `insert_non_send` stores main-thread-only data ([app.rs][bevy-app]).
  - Since 0.19, resources are stored as components on singleton entities, so hooks, observers and relationships work on them ([0.19 notes][bevy-019]). Inside an `Add<R>` observer, `Res<R>` is not visible yet; inside `Insert<R>` it is ([../research/bevy-plugins/](../research/bevy-plugins/)).
  - Nothing builds a missing resource when a system asks for it; a caller can opt in with `World::get_resource_or_init` ([world/mod.rs][bevy-world]).
- Systems are functions whose parameters implement `SystemParam`. The scheduler resolves each parameter by type and derives read/write access sets from them, which drive parallel execution. `#[derive(SystemParam)]` bundles parameters into a reusable unit.

What happens when what a parameter needs is absent ([system_param.rs][bevy-sysparam]):

| Parameter | When absent | Result |
|---|---|---|
| `Res<T>`, `ResMut<T>` | invalid: "Resource does not exist" | goes to the fallback error handler |
| `NonSend<T>` | invalid: "Non-send data not found" | goes to the fallback error handler |
| `Option<Res<T>>` | — | `None` |
| `If<Res<T>>` (any param) | error marked as skipped | the system silently does not run |
| `Single<D, F>` | skipped on 0 or more than 1 match | the system does not run |
| `Populated<D, F>` | skipped when empty | the system does not run |

- The default fallback handler is `match_severity`. A `BevyError` without an assigned severity has `Severity::Panic`, so a missing `Res<T>` panics by default ([handler.rs][bevy-handler], [bevy_error.rs][bevy-error]).
  - Override per world with the `FallbackErrorHandler` resource, or per app with `App::set_error_handler`. There is one policy per app: a second `set_error_handler` call panics ([app.rs][bevy-app]).
  - The error text adds: "wrap the parameter in `Option<T>` … or … `If<T>`".
- Since 0.20, panics in systems, commands and observers are turned into errors and passed to that handler, which re-panics by default. 0.20 also added anyhow-style `.context()`/`.with_context()` (trait `ContextExt`) for results and options that turn into a `BevyError` ([0.20 notes][bevy-020], [bevy_error.rs][bevy-error]).
- Names in error messages: without the `debug` Cargo feature, `DebugName` prints `<Enable the debug feature to see the name>` ([debug_info.rs][bevy-debugname]). `debug` is in the `dev` feature collection, not in Bevy's defaults ([Cargo.toml][bevy-cargo]).
- Reflection types register automatically through `inventory` by default (`auto_register_inventory`, enabled by Bevy's `default_app` collection). `auto_register_static` registers without `inventory`, for platforms `inventory` does not support ([bevy_reflect Cargo.toml][bevy-reflect-toml]).

### 1.5 Composing at the entity level

- **Required components** ([component/mod.rs][bevy-component]):
  - `#[require(B, C = init_c())]`: inserting `A` also inserts `B` unless the caller supplied one.
  - When constructors conflict, a direct `#[require]` wins; otherwise the first match in a depth-first search wins.
  - Requirements registered at runtime must come before the first insertion, or Bevy panics.
  - Required components share construction time, not lifetime: `remove::<A>()` leaves `B` in place, and `remove_with_requires::<A>()` removes both ([commands][bevy-commands]).
- **Hooks**: `#[component(on_add | on_insert | on_discard | on_remove | on_despawn = f)]`. The lifecycle events are `Add`, `Insert`, `Discard` (called `Replace` up to 0.18), `Remove` and `Despawn`. On despawn, Despawn hooks run first, then Discard, then Remove ([lifecycle.rs][bevy-lifecycle]). Measured in [../research/bevy-plugins/](../research/bevy-plugins/): for the teardown events observers run before hooks, the reverse of `Add`/`Insert`; hooks of required components follow no parent-before-child order; dropping a `World` runs component `Drop` impls but no hooks or observers.
- **Observers**:
  - `app.add_observer(|add: On<Add, Player>| …)` observes globally; `entity.observe(…)` observes one entity.
  - Propagation of an `EntityEvent` along `ChildOf` is opt-in, with `#[entity_event(propagate)]` ([event/mod.rs][bevy-event]).
  - Since 0.19, observers accept run conditions ([0.19 notes][bevy-019]).
  - An observer of `Insert<(A, B)>` fires when either component is inserted, not when both are present ([../research/bevy-plugins/](../research/bevy-plugins/)).
- **Relationships**:
  - `ChildOf(Entity)` is paired with `#[relationship_target(relationship = ChildOf, linked_spawn)] Children`.
  - `LINKED_SPAWN` means that despawning the target despawns every entity that points to it, so "children targeting that parent are also despawned" ([relationship/mod.rs][bevy-relationship], [hierarchy.rs][bevy-hierarchy]).
  - The cascade is parent first: the target's `on_despawn` hook queues `try_despawn` commands for its sources, so each entity is fully despawned before its children, in pre-order ([relationship/mod.rs][bevy-relationship]; observed in [../research/bevy-plugins/](../research/bevy-plugins/)). Without `linked_spawn`, despawning the target only removes the sources' relationship component.
  - One-to-one variants exist.
  - Relationships pointing at their own entity are removed with a warning unless the relationship has `allow_self_referential` (since 0.19; [0.19 notes][bevy-019]).
- **`Propagate<C>`** with `HierarchyPropagatePlugin<C, F, R>` copies `C` to all descendants along a relationship and keeps the copies in sync as the hierarchy changes. A nearer `Propagate<C>` overrides an outer one; `PropagateOver` and `PropagateStop` limit the reach ([propagate.rs][bevy-propagate]). This is Bevy's form of tree-scoped "context". Feathers theming builds on it: `FeathersCorePlugin` adds `HierarchyPropagatePlugin` for `TextColor`, `TextFont` and `ThemeContext` ([bevy_feathers][bevy-feathers]).
- **Scenes (BSN, 0.19+)**:
  - A template is "a fancy constructor" with access to the `World`, and scenes are composable patches ([0.19 notes][bevy-019]).
  - 0.20 adds the `Ready` entity event, "triggered for each entity in a scene after it (and all of its children) have been fully spawned" ([bevy_scene][bevy-scene], [0.20 notes][bevy-020]). It is the bottom-up counterpart of `Add` and is close to di's `when_ready`.
- **Assets shipped in a crate**: `embedded_asset!(app, "rock.wgsl")` makes `embedded://bevy_rock/render/rock.wgsl` loadable, and hot reload works with `embedded_watcher`. The docs describe no way for an app to shadow an `embedded://` path with its own file ([embedded/mod.rs][bevy-embedded]). From the source: `EmbeddedAssetRegistry::insert_asset` is public (documented as something that "generally should not be interacted with directly"), and the in-memory directory replaces an entry inserted again at the same path, so the later registration silently wins ([memory.rs][bevy-memory]). For comparison, see [symfony-assets-and-performance.md](symfony-assets-and-performance.md).

### 1.6 Run conditions and states

- Run conditions include `resource_exists::<T>`, `resource_added`, `resource_changed`, `resource_removed`, `any_with_component::<T>`, `on_message::<M>`, `run_once`, `not(…)`, and `in_state(S)` from `bevy_state` ([condition.rs][bevy-condition]).
  - 0.18 added `remove_systems_in_set` as an alternative that rebuilds the schedule. The 0.18 notes say run conditions "remain a better tool for most cases" ([0.18 notes][bevy-018]).
- States come in three kinds: `States`, `ComputedStates` and `SubStates`, with `OnEnter` and `OnExit` schedules. Entities can be scoped to a state with ([state_scoped.rs][bevy-statescoped]):
  - `DespawnOnExit<S>` and `DespawnOnEnter<S>`;
  - `DespawnWhen<S>`, which takes a predicate over the `StateTransitionEvent`;
  - the `DisableOn…`/`DisableWhen` equivalents, which disable instead of despawning.

  0.20 speeds up the bulk despawns these trigger ([0.20 notes][bevy-020]).

### 1.7 How third-party plugins integrate

| Integration | Mechanism | Level |
|---|---|---|
| sprite × picking | With feature `bevy_picking`, `SpritePlugin::build` adds `SpritePickingPlugin` ([bevy_sprite][bevy-sprite]); `bevy_ui` does the same with `UiPickingPlugin` | compile time, inside one of the two crates |
| ui_widgets × sprite system ambiguity | A hidden plugin in `DefaultPlugins`, `IgnoreAmbiguitiesPlugin`, requires `#[cfg(all(feature = "bevy_ui_widgets", feature = "bevy_sprite"))]` and also checks at runtime that `TextInputPlugin` and `SpritePlugin` were both added ([default_plugins.rs][bevy-defaults]) | compile time and runtime |
| physics × picking | avian3d 0.8 has feature `bevy_picking` (on by default); bevy_rapier3d 0.37 has feature `picking-backend` ([avian3d features][avian-features], [rapier features][rapier-features]) | compile time, in the physics crate |
| asset loading × progress tracking | bevy_asset_loader 0.28: `progress_tracking = ["dep:iyes_progress"]` ([features][bal-features]) | compile time, optional dependency |
| egui × picking / bevy_ui | bevy_egui 0.43 features `picking`, `bevy_ui` ([features][egui-bevy-features]) | compile time |
| inspector × egui | bevy-inspector-egui 0.38 depends on bevy_egui unconditionally and checks plugin order at runtime (§1.3) | runtime |

- Shared contract crate: `bevy_picking` defines what a backend does ("read `PointerLocation` … and produce `PointerHits` events"). Hits from any number of backends are "combined, sorted, and used as a homogeneous input" ([backend.rs][bevy-picking-backend]). Picking is the contracts-layer crate, and each backend is a bridge between it and one hit source.
- In the third-party crates surveyed, bridge code lives inside one of the two integrated crates behind a Cargo feature: an optional dependency (bevy_asset_loader) or a feature of the shared `bevy` dependency (avian3d's `bevy_picking = ["bevy/bevy_picking"]`). None of them uses a third crate that switches on when both are present. The one third-component case found is Bevy's own `IgnoreAmbiguitiesPlugin` in `bevy_internal`.
- Having both crates in the dependency graph does not turn such a feature on; something has to enable that feature of the declaring package. Features unify across all packages built in one `cargo` invocation, so one app's integration can switch on in another app's binary ([../research/registration/](../research/registration/), [../research/axum-composition/](../research/axum-composition/)). A hand-written bridge plugin that checks `is_plugin_added` for both sides in `finish()` activates in any add order ([../research/bevy-plugins/](../research/bevy-plugins/)).

### 1.8 Threads, async and errors

- The multi-threaded executor runs systems in parallel based on their declared access. `NonSend` data pins a system to the main thread.
- Rendering runs in the `RenderApp` sub-app, which has its own `World`. With `PipelinedRenderingPlugin` (part of `DefaultPlugins` when the `multi_threaded` feature is on and the target is not wasm32), "the Nth frame's rendering can be run at the same time as the N + 1 frame's simulation". Data crosses in a sync step and an extract step that run on the main app's thread and copy from the main world to the render world ([pipelined_rendering.rs][bevy-pipelined], [default_plugins.rs][bevy-defaults]).
- Async: task pools handle background work, and plugin `ready()` handles asynchronous setup. Since 0.19, dropping a `Task` cancels it on WASM as well as on native platforms ([0.19 notes][bevy-019]).
- Errors: plugin `build` returns `()`. Systems, observers and commands can return `Result<(), BevyError>`, with a severity (§1.4).
- Compile cost, measured in [../research/bevy-plugins/](../research/bevy-plugins/) (cold debug builds on the research machine): `bevy_ecs` alone with default features off pulls 57 crates and takes about 19 s; `bevy_app` adds 4 crates and about 1 s; turning on the default features of those two crates (reflection, serde, an async executor) adds 12 crates and about 37% debug CPU time.

### 1.9 Bevy against the Symfony bundle model

Symfony terms are defined in [symfony-composition.md](symfony-composition.md).

| Symfony | Bevy 0.20 | Gap |
|---|---|---|
| Bundle registered in the kernel | `app.add_plugins(P)`; `PluginGroup` acts as a curated pack | Rust code only; nothing like Flex recipes edits the app on install |
| Bundle config tree (schema, merging, validation, env files) | Struct fields on the plugin, `DefaultPlugins.set(…)`; 0.19 added a `SettingsPlugin` for user settings stored as resources ([0.19 notes][bevy-019]) | No config schema per plugin, no merge layers from files |
| Container: services wired by type, created lazily | Resources (usually inserted in `build`, or later by any system or command) and `SystemParam` resolved by type before each run | Nothing constructs a missing resource on request, no service graph, one instance per type per `World` |
| Compiler passes, tagged services | `finish()`/`cleanup()`, `get_added_plugins`, observers and messages as collection points | No tags; collections are hand-built resources or message streams |
| Bundle depends on bundle | Cargo dependency plus runtime `is_plugin_added` | No declared plugin graph; insertion order only (§1.3) |
| Bridge packages | Cargo feature on one side plus `#[cfg]`, or runtime presence checks (§1.7) | No general mechanism for a third component that activates when both sides are present; the one instance found is the engine-internal `IgnoreAmbiguitiesPlugin` |
| Contracts packages | Shared crates such as `bevy_picking` | Same idea |
| Resources a bundle ships and apps override | `embedded_asset!`, asset sources | No documented override layer (§1.5) |
| Lifetime of service instances | World lifetime; per-entity lifetimes through relationships and state scoping | Bevy is richer per entity, poorer per service |

## 2. Tauri 2.12

### 2.1 Plugin shape

- Layout: a Rust crate `tauri-plugin-{name}`, an optional npm package for JavaScript "guest" bindings (the docs recommend a scoped name like `@scope/plugin-{name}`), an Android library, an iOS Swift package, and a `permissions/` folder ([plugin guide][tauri-plugins]).
- `tauri::plugin::Builder::new("name")` hooks ([plugin.rs][tauri-plugin-rs]):
  - commands and scripts: `invoke_handler`, `js_init_script`;
  - lifecycle: `setup(|app, api| …)`, `on_drop`;
  - window and page events: `on_navigation` (returning `false` cancels the navigation), `on_page_load`, `on_window_ready`, `on_webview_ready`, `on_event` (event-loop events such as `RunEvent::ExitRequested`);
  - custom protocols: `register_uri_scheme_protocol` and its async variant, which can serve shipped resources.
- The lower-level `Plugin<R>: Send` trait has `name`, `initialize(app, config: JsonValue) -> Result<(), Box<dyn Error>>`, `initialization_script`, `window_created`, `webview_created`, `on_navigation`, `on_page_load`, `on_event` and `extend_api`.
  - Plugin config comes from `tauri.conf.json` under `plugins.<name>`.
  - The store is a `Vec` keyed by name. Registering a second plugin with the same name removes the first and appends the new one at the end ([plugin.rs][tauri-plugin-rs]).
  - Plugins can be added after startup with `AppHandle::plugin` and removed with `AppHandle::remove_plugin` ([app.rs][tauri-app]).

### 2.2 State

- `manage<T: Send + Sync + 'static>(state) -> bool` stores global state; it returns `false` if `T` is already managed, and the first value wins ([lib.rs][tauri-lib]).
- `state::<T>()` panics with "state() called before manage()". `try_state::<T>()` returns an `Option`.
- `unmanage` has been deprecated since 2.3.0 because it "can cause dangling references" (tauri#12721). Managed state is effectively app-lifetime and is changed only through interior mutability.
- Plugins expose their API through an extension trait over `Manager`. `FsExt` gives `app.fs_scope()`, which panics if the plugin is not registered, and `app.try_fs_scope()`, which returns `None` ([fs lib.rs][tauri-fs]).
- Scoped handles: each `Window` and `Webview` has its own `ResourceTable` of `Arc<dyn Resource>` keyed by a numeric rid that JavaScript refers to. `ResourceTable::close(rid)` removes a resource and calls `Resource::close`; `take` removes it without calling `close`; otherwise the resource drops with its last `Arc`. `AppHandle::cleanup_before_exit` clears the app, window and webview tables, which drops the resources without calling `close` ([resources][tauri-resources], [app.rs][tauri-app]).

### 2.3 Commands, threads and errors

- Synchronous commands run on the main thread. Async commands, and functions marked `#[tauri::command(async)]`, run "on a separate async task" ([calling Rust][tauri-calling]).
- Parameters are injected by type: `State<'_, T>`, `AppHandle`, the calling `WebviewWindow`.
- Async commands cannot take borrowed arguments such as `&str` or `State<'_, T>` unless they return a `Result`.
- A command error is `Result<T, E: Serialize>`, and on the JavaScript side "the promise will reject".

### 2.4 Permissions and capabilities

- The plugin's `build.rs` passes its command names to `tauri_plugin::Builder::new(COMMANDS).build()`. That generates `allow-<cmd>`/`deny-<cmd>` permissions; `[[set]]` groups permissions and `[default]` defines the default set ([plugin guide][tauri-plugins]).
- Capability files in `src-tauri/capabilities` bind permissions such as `"fs:default"` or `"core:window:allow-set-title"` to windows by label. They can be restricted with `platforms` (including iOS and Android) and opened to remote origins with `remote.urls`. A window that appears in several capabilities gets the union of their permissions ([capabilities][tauri-capabilities]).

### 2.5 Shipping resources across crates

- A plugin crate must set `links` in `Cargo.toml`; `tauri-plugin`'s build step fails with `LinksMissing` if it is absent. The crate docs also require the value to match the crate name, but the build step checks only that `links` is set ([build/mod.rs][tauri-plugin-build]).
- The plugin's build script prints Cargo metadata (`cargo:…PERMISSION_FILES_PATH=…`, `GLOBAL_SCOPE_SCHEMA_PATH`, the global API script path). The app's build script reads those back from `DEP_*` environment variables ([acl/build.rs][tauri-acl-build]).
- Cargo's rules for this channel, verified in [../research/asset-overrides/](../research/asset-overrides/): `DEP_*` variables reach only direct dependents, and Cargo refuses a dependency graph with two packages that declare the same `links` value, so two versions of the same plugin cannot coexist in one build.
- `generate_context!` embeds the plugins' global API scripts only when `app.withGlobalTauri` is set ([context.rs][tauri-codegen]).
- This is Cargo's `links` metadata channel used as a build-time registry of plugin resources. See [rust-ecosystem.md](rust-ecosystem.md) and [../research/asset-overrides/](../research/asset-overrides/).

### 2.6 One plugin integrating with another

- `tauri-plugin-persisted-scope` depends on `tauri-plugin-fs` in `Cargo.toml` but tolerates fs being absent at runtime. Its `setup` calls `app.try_fs_scope()` and only restores and saves the fs scope `if let Some(fs_scope)`; the asset-protocol scope is restored regardless ([persisted-scope][tauri-persisted]). So its compile-time dependency is hard and its runtime dependency is optional.

### 2.7 Mobile

- Plugin setup can call `api.register_android_plugin(pkg, class)` (Kotlin or Java) or `api.register_ios_plugin(init_fn)` (Swift, with `ios_plugin_binding!`). `run_mobile_plugin` calls into native code ([mobile.rs][tauri-mobile]).

## 3. Zed and GPUI

### 3.1 GPUI ownership model

- "Every model or view in the application is actually owned by a single top-level object called the `App`" ([ownership docs][gpui-ownership]).
  - `Entity<T>` is a reference-counted handle that "only provides access to the model's state when a reference to an `App` is available".
  - `Context<T>` wraps `App` and adds services specific to that entity.
  - `Application` holds `Rc<AppCell>`, so the `App` is single-threaded ([app.rs][gpui-app]).
- Globals are stored in a map keyed by `TypeId`, for `G: Global + 'static` ([global.rs][gpui-global], [app.rs][gpui-app]):
  - `set_global`;
  - `global::<G>()`, which panics with "no state of type … exists";
  - `try_global`;
  - `default_global`, which inserts `Default` if missing;
  - `observe_global`.
- Wiring is RAII:
  - A `Subscription` "when dropped … is cancelled".
  - `detach()` keeps the callback alive "until the entities it has been subscribed to are dropped" ([subscription.rs][gpui-subscription]).
  - `cx.observe(&first, …)` called from the second entity holds both sides weakly, and the callback is removed once either side cannot be upgraded ([context.rs][gpui-context]). The docs describe a detached observation as preserving the behavior "for as long as both counters exist".
- Creation and release hooks:
  - `cx.observe_new::<T>(…)` runs "whenever a view of the specified type is created".
  - `observe_release` runs "after the entity has no more strong references but before it has been dropped" ([app.rs][gpui-app]).
- Async:
  - `cx.spawn(async move |cx: &mut AsyncApp| …)` runs on the main thread, and `background_spawn` takes `Send` futures.
  - "If you drop a task it will be cancelled immediately"; `detach()` lets it keep running ([scheduler executor][zed-scheduler]).
  - `Task<Result<…>>` has `detach_and_log_err(cx)` ([gpui executor.rs][gpui-executor]).

### 3.2 How Zed wires 255 crates

- The workspace has 263 members, 255 of them under `crates/` ([Cargo.toml][zed-cargo]). `crates/zed/src/main.rs` calls 98 `::init(…)` functions in a fixed order, most of them inside the `app.run(move |cx| …)` closure, for example `settings::init`, `extension::init`, `languages::init`, `editor::init`, `workspace::init`, `vim::init` and `git_ui::init` ([main.rs][zed-main]).
- A typical `init(cx)` does one of three things.

| Pattern | Example | di analog |
|---|---|---|
| Attach to every instance of a type | `go_to_line::init` calls `cx.observe_new(GoToLine::register).detach()`; `register` runs for each new `Editor`, adds a per-editor action handler, and captures `cx.entity().downgrade()` ([go_to_line.rs][zed-gotoline]) | `attach::<Editor, _>` |
| Contribute to a collection owned by an instance | `file_finder::init` observes new `Workspace`s and calls `workspace.register_action(…)`, which pushes into `workspace_actions: Vec<…>`; the workspace attaches those listeners to its root element on each render ([workspace.rs][zed-workspace]) | `attach` plus `collectable` per scope |
| Contribute to an app-wide registry | `image_viewer::init` calls `workspace::register_project_item::<ImageView>(cx)`, which goes into a `ProjectItemRegistry` global through `default_global` ([image_viewer.rs][zed-imageviewer]) | `collectable` |

- Per-editor action handlers live in `editor_actions`, a map owned by the `Editor`. `Editor::register_action` returns a `Subscription` that removes the entry ([editor.rs][zed-editor]).
- **Bridge crates**:
  - `extension` defines `ExtensionHostProxy`, a global with one `RwLock<Option<Arc<dyn …Proxy>>>` slot each for themes, grammars, languages, language servers, snippets, context servers, debug adapters and language-model providers ([extension_host_proxy.rs][zed-proxy]).
  - Crates named `<subsystem>_extension` depend on both sides and fill a slot. `theme_extension::init` calls `register_theme_proxy(ThemeRegistryProxy { theme_registry, … })` ([theme_extension.rs][zed-themeext]).
  - These are Symfony-style bridge packages, wired explicitly in `main`.

### 3.3 Actions, settings and assets

- **Actions** are collected through `inventory`, without explicit calls:
  - `actions!(editor, [MoveUp, …])` expands to `#[derive(Action)]`, which emits an `inventory::submit!`, and `ActionRegistry` builds itself from `inventory::iter::<MacroActionBuilder>`.
  - "Registering the actions with the same name will result in a panic during `App` creation" ([action.rs][gpui-action]).
- **Settings**:
  - `#[derive(RegisterSetting)]` emits `inventory::submit!` of a `RegisteredSetting`, and `SettingsStore` iterates `inventory::iter::<RegisteredSetting>()` at load time ([settings_macros.rs][zed-settings-macro]).
  - `Settings::get(Some(SettingsLocation { worktree_id, path }), cx)` returns the value from the deepest settings directory in that worktree that contains the path (local values are kept sorted by worktree and directory and searched from the end), and falls back to the global value. `SettingsStore::get` panics for an unregistered setting type; `try_get` returns an `Option`.
  - The trait's own comment says `from_settings` "*should* panic if default values are missing" ([settings_store.rs][zed-settings]).
- **Assets**: one central `assets` crate embeds `assets/` (fonts, icons, images, themes, sounds, prompts) through `util::fs_embed!`. Release builds embed them; dev builds read them from the checkout at runtime ([assets.rs][zed-assets]). A few crates embed their own directory with the same macro: `grammars` embeds its language configs and tree-sitter queries from its `src/` ([grammars.rs][zed-grammars]). `fs_embed!` wraps `rust-embed` (dev builds call `read_file_from_fs` under the checkout root) and has no override layer ([util.rs][zed-util]).

### 3.4 Extensions as WASM components

- Extensions are Git repositories containing an `extension.toml`. Rust code compiles to `wasm32-wasip2` using the `zed_extension_api` crate (0.7.0). Extensions provide languages and grammars, themes, icon themes, snippets, MCP context servers and debuggers ([docs][zed-ext-docs], [crates.io][zed-ext-crate]).
- The host loads extensions with wasmtime's `Component::from_binary`. It gives each one a WASI context in which only that extension's work directory (`<work_dir>/<extension id>`) is preopened, read-write, and uses epoch interruption so that long-running guest code yields ([wasm_host.rs][zed-wasmhost]).
- The host keeps ten binding modules, from `since_v0_0_1` to `since_v0_8_0`; there is no `since_v0_7_0`, because `since_v0_6_0` serves 0.6.0 through 0.7.0. Stable and preview builds accept API versions 0.0.1 through 0.7.0; dev and nightly builds accept up to 0.8.0, which is still unreleased ([wit.rs][zed-wit]).
- The WIT world (`since_v0.6.0`, the newest one stable builds load; `since_v0.8.0` has the same items cited here) imports host capabilities (`process`, `http-client`, `github`, `nodejs`, `dap`, `context-server`, `platform`) and exports functions such as `language-server-command`, `run-slash-command` and `get-dap-binary`. One export bridges two contributions: `language-server-additional-initialization-options(language-server-id, target-language-server-id, worktree)` lets one extension's server supply options to another server ([extension.wit][zed-wit-file]).

## 4. Other GUI toolkits

| Toolkit | DI / context mechanism | Scope and lookup | Lifetime | Bound on stored values |
|---|---|---|---|---|
| Dioxus 0.7.10 | `use_context_provider`/`provide_context`, `use_context`/`try_use_context`, `provide_root_context`; `LaunchBuilder::with_context(T)` / `with_context_provider(Fn() -> Box<dyn Any>)` ([launch.rs][dx-launch], [use_context.rs][dx-usecontext]) | Current scope, then each parent scope in turn ([scope_context.rs][dx-scope]) | Owned by the scope that provides it | `T: Clone + 'static`; LaunchBuilder values are `Send + Sync` |
| Freya 0.5.4 (own reactive core in `freya-core`, not Dioxus; `dioxus-devtools` only as an optional hot-reload dependency) | `provide_context`, `provide_root_context` (root of the window), `GlobalContexts` across windows; `FreyaPlugin` (deduplicated by `plugin_id`) gets window and render events and can wrap the root element (`root_component`, chained by `wrap_root`) ([context.rs][freya-context], [plugins.rs][freya-plugins]) | Component → window root → global | Component or window | `T: Clone + 'static` |
| egui 0.37 | `Context::add_plugin(P)`: one per type, in insertion order; hooks `setup`, `on_exit`, `on_begin_pass`, `on_end_pass`, `input_hook`, `output_hook`; `plugin::<T>()` panics, `plugin_opt` does not ([plugin.rs][egui-plugin], [context.rs][egui-context]); `ctx.data_mut` holds values keyed by `Id` | App-wide | App | `Plugin: Send + Sync + Any + 'static` |
| iced 0.14 | `application(boot, update, view)`; the state is a value owned by the app and threaded through `update`/`view` ([application.rs][iced-app]) | Fields of the app state | Owned by the state | — |
| Slint 1.19 | `global` singletons declared in `.slint`, accessed from Rust as `app.global::<Logic>()`; "Global singletons aren't shared between separate windows" ([globals][slint-globals]) | Instance of the root component (window) | Window | Generated code |
| Xilem 0.4 | `provides(initial_context, child)` and `with_context`, for `Resource` types ("analogous to `Context.Provider` in React") ([environment.rs][xilem-env]) | View subtree | Lifetime of the providing view | `Resource: AnyDebug` |
| Vizia (`main`) | A `Model` built inside a view with `build(cx)`; `cx.data::<T>()` panics, `try_data` does not ([model.rs][vizia-model]) | Walks up the ancestors (`parent_iter`) ([context][vizia-context]) | Removed with its entity (`models.remove(entity)`) | `'static` |
| Floem (`main`) | `Context::provide` / `Context::get` on a reactive `Scope`; child scopes shadow parent values ([context.rs][floem-context]) | Hierarchy of scopes | "automatically cleaned up when the scope is disposed" | `Clone + 'static` |
| Makepad (`master`) | `Cx` globals in a `Vec<(TypeId, Box<dyn Any>)>`: `set_global` (ignored if that type is already set), `get_global` (panics), `get_global_ref` (Option), `global` (default-inserted) ([cx_api.rs][makepad-cx]); widget crates register through `script_mod(vm)`, which "every app's `script_mod` calls first" ([widgets lib.rs][makepad-widgets]) | App | App | `'static + Any` |
| Relm4 0.11 | A parent model owns its children's `Controller<C>`; "Dropping this type will usually stop the runtime of the component", and `detach_runtime()` makes it live until the app exits ([controller.rs][relm4-controller]) | Component tree | Owned by the parent | GTK main thread |

The context mechanisms in Dioxus, Freya, egui, Xilem, Vizia, Floem and Makepad look values up by type at runtime, so a missing value shows up at runtime: a panic, or `None` from the `try_`/`_opt` variants. Xilem's `with_context` "will panic when it is built (or rebuilt)" if no ancestor `provides` the type ([environment.rs][xilem-env]). Slint globals are generated from `.slint` declarations, so their presence is fixed at compile time.

## 5. CLI tools and embedded firmware

### 5.1 Composing commands in one process

- clap 4.6.10 ([derive reference][clap-derive], [command.rs][clap-command]):
  - `#[command(flatten)]` on a struct field pulls in another crate's `Args`.
  - On an enum variant, `flatten` "delegates to the variant for more subcommands", so one top-level enum can merge subcommand enums from several crates.
  - `#[command(external_subcommand)]` captures unknown subcommands.
  - `Command::defer(fn(Command) -> Command)` delays building a subcommand's definition "until [it is] being invoked".
- Cargo's built-in commands form a hand-maintained registry. `commands::builtin() -> Vec<Command>` lists each module's `cli()`, about 40 entries, and `builtin_exec(name) -> Option<Exec>` maps names to `fn(&mut GlobalContext, &ArgMatches) -> CliResult` ([commands/mod.rs][cargo-commands]).

### 5.2 Plugins found on `PATH`, and plugins as processes

| Host | Discovery | Interface | Notes |
|---|---|---|---|
| cargo | `cargo foo` runs `cargo-foo` from `$PATH`; executables in `$CARGO_HOME/bin` take precedence ([external tools][cargo-ext]) | argv: the first argument is the binary name, the second is `foo`; `CARGO` env var to call back into Cargo | `cargo help foo` runs `cargo-foo foo --help`; linking the `cargo` crate "is unstable" |
| git | A command that is not a core Git program runs `git-<command>` from `$PATH`, "before trying `foo` as an alias" ([git docs][git-path], [git.c][git-c]) | argv passed through | — |
| kubectl | Any executable `kubectl-*` on `PATH`; dashes map to nested subcommands (`kubectl-foo-bar` handles `kubectl foo bar`) ([kubectl plugins][kubectl-plugins]) | argv | Cannot override built-in commands or add subcommands to them, except `kubectl create <something>`; "no plugin installation or pre-loading required" |
| mdBook | `[preprocessor.foo]` in `book.toml` runs `mdbook-foo`, or whatever `command` names ([preprocessors][mdbook-pre]) | First `supports <renderer>` (exit code 0 means yes), then `[context, book]` as JSON on stdin and the edited book on stdout | Child process run after the book loads and before rendering |
| Nushell 0.117 | Executable `nu_plugin_*`; `plugin add` writes its signatures to a registry file; `plugin use` loads it ([plugins][nu-plugins]) | stdio or a local socket; JSON or MessagePack; `Hello` handshake | Before 1.0 the minor version must match, and an incompatible plugin "exits without answering any calls"; idle plugins are garbage-collected with `Goodbye`; plugins can call the engine through `find_decl`/`call_decl` |

### 5.3 Embedded firmware: static DI

- embassy-executor 0.10:
  - "No `alloc`, no heap needed. Tasks are statically allocated … calculated automatically at compile time" ([README][embassy-readme]).
  - A `#[task]` "must not use generics" ([macros][embassy-macros]), and its future is `'static`.
  - In 0.10 a task function returns `Result<SpawnToken<_>, SpawnError>`, because errors moved from spawning to creating the token ([CHANGELOG][embassy-changelog]). "Dropping a SpawnToken instance panics" ([SpawnToken][embassy-spawntoken]).
- static_cell 2.1:
  - `StaticCell<T>::init(&'static self, v) -> &'static mut T` panics if the cell is already full.
  - `ConstStaticCell` holds const-initialized values, such as DMA buffers placed in `.bss` ([static_cell][static-cell]).
  - These cells are the usual way to hand `'static` dependencies to tasks.
- embassy-sync 0.8 chooses synchronization by type parameter ([raw.rs][embassy-raw]):
  - `CriticalSectionRawMutex` is "safe to share between different executors and interrupts";
  - `NoopRawMutex` is "only safe within a single executor";
  - `ThreadModeRawMutex` "only allows borrowing from thread mode" and is "only safe on single-core systems".

  Thread safety is paid for only when the type asks for it.
- RTIC 2.4: `#[shared]` and `#[local]` structs are returned from `#[init]`. Each task lists `shared = […]` and `local = […]` ([resources][rtic-resources]).
  - Shared access goes through `lock`, which raises priority to a ceiling (an immediate ceiling protocol compatible with SRP).
  - `#[lock_free]` is allowed only when the sharing tasks run at the same priority; anything else is a compile error.
  - A local resource assigned to two tasks is a compile error.

## 6. Prior art outside Rust

### 6.1 IntelliJ Platform

- **Services** ([services][ij-services]):
  - Application-level services are one per IDE and project-level services one per project. Module-level services are discouraged.
  - Services are "loaded on demand when a plugin calls the `getService()` method", exactly once; when several threads ask at the same time, the first one initializes it and the others wait.
  - Constructor injection is limited to `Project`/`Module` and an injected `CoroutineScope`. Injecting other services is deprecated: "Do not retrieve services in constructors to store them in class fields".
  - The coroutine scope is cancelled on project close, app close or plugin unload.
- **Disposer**: "a tree of `Disposable` instances". `Disposer.register(parent, child)` links them; children are disposed before parents, so that "a child `Disposable` never outlives its parent" ([disposers][ij-disposer]).
  - Services that implement `Disposable` are disposed on IDE or project close and on plugin unload. Extensions are not disposed automatically.
  - Plugins must not use `Application` or `Project` as parent disposables, because resources under them leak on unload.
  - Registrations that were never disposed are reported at exit in test, internal or debug mode.
- **Extension points** ([extension points][ij-ep]):
  - An interface EP collects code and a bean EP collects data. Contributions are declared in `plugin.xml` under `<extensions defaultExtensionNs="…">` and read with `EP_NAME.getExtensionList()`.
  - An EP marked `dynamic="true"` requires that "extensions are enumerated on every use, and extension instances are not stored anywhere", or that an `ExtensionPointListener` updates derived data.
- **Dynamic plugins** load and unload without a restart. That requires no components, only dynamic EPs, and no service `overrides`. Unloading runs on the EDT under a write action, and an unload failure asks the user to restart ([dynamic plugins][ij-dynamic]).
- **Bridges**:
  - Classic form: `<depends optional="true" config-file="myPluginId-optionalPluginName.xml">dependency.plugin.id</depends>`. "The plugin will load even if the plugin it depends on is not installed or enabled"; the extra descriptor carries the integration ([dependencies][ij-deps]).
  - Plugin Model v2 (experimental, required for split-mode remote development): a plugin is made of content modules, and "a module can be loaded if and only if all its dependencies are available". Each module gets its own class loader. The stated reason: classes of plugin A that depend on plugin B "should be loaded by a separate class loader to allow unloading the plugin B without restarting the IDE" ([modular plugins][ij-modular]).

### 6.2 VS Code

- **Contribution points**: declarative JSON in `package.json` under `contributes`.
- **Activation events** make activation lazy: `onLanguage`, `onCommand`, `workspaceContains`, `onView`, `onUri`, `onStartupFinished`, `*` and more. Since 1.74, contributed commands, views, languages, custom editors and auth providers no longer need explicit events. `activate()` runs once ([activation events][vsc-activation]).
- **Lifetime**: `ExtensionContext.subscriptions` — "When this extension is deactivated the disposables will be disposed. *Note* that asynchronous dispose-functions aren't awaited" ([vscode.d.ts][vsc-dts]).
- **Cross-extension API**: `activate`'s return value becomes `exports`. A consumer declares `extensionDependencies` and calls `extensions.getExtension(id).exports` ([API][vsc-api]). None of the documented activation events depends on whether another extension is present.
- **Isolation**: extensions run in an extension host, which can be local Node.js, a web worker, or remote; `extensionKind` picks the location ([extension host][vsc-host]).

### 6.3 OSGi Declarative Services and Eclipse 4

- DS 1.5 ([spec][osgi-ds]):
  - "A component configuration becomes satisfied when each specified reference is satisfied." "An activated component configuration that becomes unsatisfied must be deactivated."
  - Cardinality: `0..1`, `1..1` (the default), `0..n`, `1..n`.
  - With the static policy, configurations "are deactivated before any bound service … becomes unavailable". With the dynamic policy, rebinding happens without deactivation.
  - Delayed components activate only when their service is requested.
  - A component with two mandatory references is a declarative bridge. Given that it is enabled and any required configuration is present, it is satisfied exactly while both services are available, and a delayed component is activated on the first request. If a bound service goes away with no replacement, the reference becomes unsatisfied and the component is deactivated under either policy; with the static policy it is deactivated (and reactivated) even when a replacement exists.
- Eclipse 4 `IEclipseContext`: a key not found locally is looked up in the parent; "the context tree matches the UI hierarchy" (application → window → part); the root resolves keys from OSGi services ([E4 contexts][e4-contexts]).

### 6.4 .NET Generic Host with Microsoft.Extensions.DI (WPF, MAUI)

- **Lifetimes** are transient, scoped and singleton. The container disposes what it created, and scoped services "are disposed by the container that created them" ([DI overview][ms-di]).
  - In development, scope validation checks that scoped services are not resolved from the root provider and not injected into singletons.
  - WPF and Windows Forms apps "must integrate the host lifetime with the application's lifetime events" ([DI overview][ms-di]); the [WPF host][ms-wpf-host] guide does it by starting the host in `Application.Startup` and stopping it in `Exit`.
- **Collections and overrides** ([registration][ms-di-reg]):
  - Resolving `IEnumerable<T>` returns all registrations "in the order they were registered"; resolving a single `T` returns the last one.
  - `TryAdd*` registers only if nothing is registered yet; library authors use `TryAddEnumerable` to avoid duplicates.
  - Libraries follow the convention of one `Add{GROUP_NAME}` extension method per feature.
  - Keyed services (`AddKeyedSingleton`, `[FromKeyedServices]`, `KeyedService.AnyKey`) ([DI overview][ms-di]).
- **Options**: `IOptions<T>` is a singleton that does not re-read config after startup; `IOptionsSnapshot<T>` is scoped and recomputed per scope; `IOptionsMonitor<T>` is a singleton with change notifications. `IPostConfigureOptions` runs after every `Configure` ([options][ms-options]).
- **MAUI**: registration goes through `MauiApp.CreateBuilder().Services`, and Shell navigation injects pages. The docs warn that `AddScoped` "has **no natural scope boundary**": MAUI "does not automatically create or dispose scopes during navigation" ([MAUI DI][ms-maui]). .NET 11, an STS release, shipped at .NET Conf 2026 (November 10–13) ([InfoQ][dotnet11]).

### 6.5 Angular hierarchical injectors (v22)

- There are two trees ([hierarchical DI][ng-hier]):
  - the `EnvironmentInjector` tree, configured app-wide through `ApplicationConfig` providers or `@Service()`;
  - the `ElementInjector` tree, "created implicitly at each DOM element" from a component's `providers`/`viewProviders`.
- Resolution walks the element ancestors first, then the environment injectors, and throws if the token is not found. The `optional`, `self`, `skipSelf` and `host` modifiers change the walk.
- A provider at component level dies with its component: "When the component instance is destroyed, so is that service instance."
- `multi: true` collects every provider for a token into an array ([providers][ng-providers]).

### 6.6 Platform comparison

| | Scope levels | Lazy activation | Collections | Bridge loading | Unload |
|---|---|---|---|---|---|
| IntelliJ | app / project / (module) + Disposer tree | services on first `getService` | extension points | optional `<depends>`, v2 modules with all deps | dynamic plugins |
| VS Code | extension host process, extension | activation events | contribution points | none (manual `exports`) | deactivate + subscriptions |
| OSGi DS | bundle, component configuration | delayed components | `0..n` references | satisfied ⇔ references bound | bundle stop |
| .NET MEDI | root / scope (app-defined on desktop) | per resolve | `IEnumerable<T>` | none built in | dispose scope |
| Angular | environment tree, element tree | not covered here | `multi: true` | none built in | component destroy |
| Bevy | World, entity, relationship tree, state | none (eager `build`) | messages, observers, resources | `is_plugin_added` checks, cfg | none |
| GPUI/Zed | App, Entity (window/workspace/editor) | `observe_new` per instance | `inventory`, global registries, per-entity vecs | bridge crates wired in `main` | entity release |
| Tauri | App, window/webview resource tables | none | plugin store, ACL sets | `try_state`-style runtime checks | `remove_plugin` (removes the plugin object; managed state stays) |

## 7. Applicability analysis: di concepts in non-web programs

### 7.1 Natural scopes

| Domain | Scope levels seen in practice | Existing carriers |
|---|---|---|
| Game (Bevy) | App → World (resources) → state (`DespawnOnExit<S>`) → entity → relationship subtree; separate render World | `Resource`, `States`, components, `ChildOf`/`Children` |
| Editor/IDE | App → window/workspace → project/worktree → document/buffer → editor/view | GPUI globals and entities; IntelliJ app/project services; Zed per-worktree settings |
| Webview desktop (Tauri) | App → window → webview | Managed state, per-window/per-webview `ResourceTable`, capabilities by window label |
| Retained UI tree | App → window → component subtree | Dioxus/Freya/Floem/Xilem contexts, Vizia models, Slint globals per window, Angular element injectors |
| CLI | Process = invocation → subcommand | clap `ArgMatches`; external plugins get one process per invocation (cargo/git/kubectl/mdBook) or a long-lived process (Nushell) |
| Embedded | Program image (`'static`) → executor/priority level → task | `StaticCell`, task pools, RTIC resources |

Desktop programs have no built-in unit of work like an HTTP request (§6.4). Every scope below "app" is defined by the domain: a window, a project, an entity, a state.

### 7.2 "Child lives as long as parent"

| di `attach` semantics | Closest existing expression | Match | Difference |
|---|---|---|---|
| Child built when the parent is created | GPUI `observe_new::<T>` (§3.2); Bevy required components; Bevy `On<Add, T>` observers | close | GPUI and Bevy key on runtime type or event, not on a registration graph |
| Child dropped with the parent (children first is the intent; di 0.2 drops the parent first unless the type is bridged, §0) | Bevy `linked_spawn` despawn; IntelliJ Disposer (children first); Vizia models removed with their entity; Floem scope disposal; Relm4 `Controller` drop; Angular component providers | close | Bevy and GPUI hold children by ID or refcount, not by Rust ownership; Bevy despawns the parent before its children (§1.5); Relm4's drop stops the runtime only "usually" |
| Dependent wiring removed with its owner | GPUI `Subscription`/`Task` fields (`_subscriptions: Vec<Subscription>`); VS Code `context.subscriptions`; IntelliJ listeners registered with a `parentDisposable` | close | — |
| Not coupled by lifetime | Bevy required components (`remove::<A>()` keeps `B`) | contrast | Shares construction time only |

Two families appear. In ECS and GPUI, the framework owns all objects in arenas (World, App) and expresses lifetime by relationships or refcounts. In retained-tree toolkits, contexts are side tables keyed by node and dropped with the node. di 0.2's `Scope<P>` holds children by Rust ownership, which is closest to the Relm4 and IntelliJ Disposer model. Neither arena model stores children inside the parent value.

### 7.3 "Bridge when A and B coexist"

| Level | Mechanism | Activation | Deactivation |
|---|---|---|---|
| Compile time | Cargo feature + `#[cfg]`: `#[cfg(all(feature = "a", feature = "b"))]` in Bevy's `IgnoreAmbiguitiesPlugin`, `#[cfg(feature = "bevy_picking")]` in `bevy_sprite` | when a feature of the declaring package is enabled; the other crate being compiled in enables nothing, and features unify across one `cargo` invocation ([../research/registration/](../research/registration/)) | never (static) |
| Registration time | `app.is_plugin_added::<A>() && app.is_plugin_added::<B>()`; Tauri `try_fs_scope()`; Zed `<x>_extension` crates wired in `main` | when the check runs (order-sensitive) | none |
| Declarative module | IntelliJ v2 content module whose `<dependencies>` lists both plugins; OSGi DS component with two `1..1` references | platform resolves "if and only if all its dependencies are available" | unload or deactivate when either goes (OSGi: under either policy when no replacement service exists) |
| Instance level | GPUI `cx.observe(&a, …)` inside `b` with both held weakly; Bevy `Query<(&A, &B)>` over entities that have both (lags up to one update); Bevy `Add` observers that spawn one bridge entity per pair, related to both sides by two `linked_spawn` relationships ([../research/bevy-plugins/](../research/bevy-plugins/)) | per instance pair | as soon as either side is gone |
| Resource level (Bevy) | run condition `resource_exists::<A>.and_then(resource_exists::<B>)` or `If<(Res<A>, Res<B>)>`, evaluated before every run; `Insert`/`Remove` observers on `(A, B)` that maintain a bridge resource ([../research/bevy-plugins/](../research/bevy-plugins/)) | every update, or immediately on insert | when either resource is removed |

What the bridge product's lifetime depends on:
- di 0.2: the later-created of the pair (§0).
- GPUI: either side going away ends it. OSGi DS: losing either service with no replacement deactivates the component; under the static policy so does a replacement.
- Bevy's two-relationship bridge entity: despawning either side despawns it.
- IntelliJ v2: the module unloads with either plugin.
- Bevy registration checks: nothing; whatever was registered stays for the app's lifetime.

Registration-time checks depend on where they run:
- A check in Bevy's `build` sees only plugins added before it.
- A check in `finish()` sees every plugin, because `finish` runs after all `build` calls (§1.1).
- Tauri runs plugin initialization in registration order: `initialize_all` iterates the plugin `Vec` ([plugin.rs][tauri-plugin-rs]).

In the surveyed Rust code, nothing re-evaluates a plugin-presence check after startup, even in Tauri, where plugins can be added and removed at runtime. Bevy's resource-level conditions are re-evaluated, but they test resources, not plugins.

### 7.4 Extension-point collections

| Kind | Examples | Order | Dynamic? |
|---|---|---|---|
| Typed collection resolved by the container | .NET `IEnumerable<T>`, Angular `multi`, OSGi `0..n` | registration order (.NET documented) | OSGi dynamic policy only |
| Declared in a manifest | IntelliJ EPs, VS Code contribution points, Tauri permission sets | descriptor order | IntelliJ dynamic EPs: never cache instances |
| Link-time catalog | Zed actions and settings (`inventory`), Bevy reflect auto-registration | unspecified ("There is no guarantee about the order", [inventory][inventory-docs]); the raw order changes with the order of `use` lines and with fat LTO ([../research/registration/](../research/registration/)) | static |
| Owned by a scope instance | Zed `Workspace.workspace_actions`, `Editor.editor_actions` | push order | dies with its owner |
| Message or event stream | Bevy `PointerHits` from several backends, observers | per frame | yes |

A collection can hold registrations (static: what can exist) or instances (what exists now). IntelliJ's dynamic EP rule ("extension instances are not stored anywhere") and Zed's per-instance lists hold instances, so they stay correct when contributors come and go. Link-time catalogs can hold only registrations, and only from crates that are linked: rustc does not pass a dependency to the linker unless the code names it, so a crate listed only in `Cargo.toml` contributes nothing ([../research/registration/](../research/registration/)). Zed names its feature crates in code anyway, through the explicit `init` calls in `main.rs` (§3.2).

### 7.5 What crosses threads

- **Plugin and registry objects are `Send + Sync` in Bevy, egui and Tauri:** Bevy `Plugin`, egui `Plugin`, Tauri managed state; Tauri `Plugin` is `Send`.
- **UI object graphs in the GUI toolkits are not:** GPUI's `App` is `Rc` and its `Global` has no `Send` bound; Dioxus, Freya and Floem contexts are `Clone + 'static` only; Relm4 runs on the GTK main thread. Bevy's ECS is the exception: `Component` (and therefore `Resource`) requires `Send + Sync + 'static`, systems run in parallel, and main-thread-only data goes into separate `NonSend` storage ([component/mod.rs][bevy-component]).
- **Work goes to other threads in three ways:**
  - Bevy copies main-world data into the render world on the main thread, then renders on another thread (§1.8).
  - GPUI sends only `Send` futures to `background_spawn`; entity state is touched on the main thread through `AsyncApp`.
  - Tauri runs sync commands on the main thread and async commands on a runtime task; its managed state must be `Send + Sync`.
- **Embedded picks synchronization by type** (`NoopRawMutex` vs `CriticalSectionRawMutex`) and fixes data placement at compile time (RTIC).
- **Fit:** in the surveyed frameworks, whether a stored value must be `Send + Sync` follows the host's storage, not the scope level (§7.9). Bevy (outside its `NonSend` storage), Tauri and egui require it of app-level and narrower values alike: Bevy of each resource and component, Tauri of managed state and of window and webview resources, egui of the plugins and `Id`-keyed data its `Context` holds. GPUI's globals and entities, eframe's `App`, iced's `State`, Relm4 components and the scope contexts of Dioxus, Freya and Floem require neither `Send` nor `Sync`. di 0.2 requires `Send + Sync` on every constructor closure and on both bridged types, and stores bridged types as `Arc<Mutex<_>>`, a cost that single-threaded UI scopes do not pay in their own frameworks. Its `di::Result` error is `Box<dyn Error>`, which is not `Send`, so a creation error cannot leave a spawned thread.
- **di 0.2's `unsafe impl Send/Sync`** ([../research/legacy-0.2-defects/](../research/legacy-0.2-defects/), check 1): the blanket impls on `Scope<T>` are unsound. `Scope<Rc<i32>>` is `Send + Sync`, and because children are stored as `Box<Any>` without a `Send` bound, even a `Send + Sync` parent can carry a `!Send` child to another thread. The impls on `Deps` are unnecessary but not exploitable: every registration method requires `Send + Sync` closures, and `bridge` requires `Send + Sync` parents. The 2015 proof of concept had neither impl and was neither `Send` nor `Sync`; marker bounds on its two type-erased parts make it thread-safe with no `unsafe` ([../research/poc-2015/](../research/poc-2015/)).

### 7.6 Where async appears

- Construction is synchronous in the surveyed desktop frameworks (Bevy `build`, Tauri `setup`, GPUI `init`, eframe's `AppCreator` closure, iced's `boot`; [epi.rs][eframe-epi], [application.rs][iced-app]) and in IntelliJ service constructors, with one exception found: Relm4's `AsyncComponent`, whose `init` returns a future that builds the model and widgets and cannot fail (its output is `AsyncComponentParts<Self>`, not a `Result`). Relm4 runs that future on the GTK main context, and `init_loading_widgets` can show placeholder widgets "until the `init()` future completes" ([async traits.rs][relm4-async], [async builder.rs][relm4-async-builder]). VS Code activation is asynchronous as seen by a consumer: `Extension.activate()` returns "a promise that will resolve when this extension has been activated", and `exports` is the "return value of `activate`" ([vscode.d.ts][vsc-dts]).
- Async enters through one of four doors:
  - a readiness gate: Bevy `ready()` waiting on GPU init;
  - an injected scope for later work: an IntelliJ `CoroutineScope`, cancelled on dispose;
  - tasks owned by an object: GPUI `Task` fields, cancelled on drop;
  - async entry points: Tauri async commands, VS Code `deactivate()`, which "must return a Promise" when its cleanup is asynchronous ([activation events][vsc-activation]).
- Embedded async is static: embassy tasks are `'static` futures in pools sized at compile time.
- **Fit:** among the surveyed desktop frameworks, Relm4's `AsyncComponent::init` is the only async constructor found; VS Code's promise-based activation is the nearest precedent outside Rust. Outside desktop, Rust web frameworks and DI crates have them: Pavex constructors and summer-rs `#[component]` functions ([rust-web-integrated-frameworks.md, DI mechanics](rust-web-integrated-frameworks.md#di-mechanics)), Reinhardt providers ([same, other frameworks checked](rust-web-integrated-frameworks.md#other-frameworks-checked)), actix-web `data_factory` and ntex `server_with_config` ([rust-web-minimal-frameworks.md §4](rust-web-minimal-frameworks.md#4-dependency-injection-two-families)), xitca-web `with_async_state` ([same, §2](rust-web-minimal-frameworks.md#2-frameworks-covered-and-their-status)), and async factories in froodi, ferrunix, rudi and syrette ([rust-ecosystem.md §1.5](rust-ecosystem.md#15-patterns-across-the-crates)). Tying a task's lifetime to an owner (GPUI, IntelliJ, embassy pools) is common, and lines up with `attach`: a task that lives exactly as long as its parent.

### 7.7 What errors look like

| Situation | Behavior |
|---|---|
| Missing dependency at use | Panic by default with an opt-out variant: Bevy `Res<T>` (handler, `Option`, `If`), Tauri `state`/`try_state`, GPUI `global`/`try_global`, egui `plugin`/`plugin_opt`, Dioxus `use_context`/`try_use_context`, Vizia `data`/`try_data`, Makepad `get_global`/`get_global_ref`; Xilem `with_context` panics with no variant |
| Duplicate registration | Bevy unique plugin: panic (keyed by name, §1.1); GPUI duplicate action name: panic at `App` creation; Tauri duplicate plugin name: replaced; egui duplicate plugin type: ignored; Tauri `manage` twice: `false`, first wins; Makepad `set_global` twice: first wins; .NET: last wins for `T`, all kept in `IEnumerable<T>`; di 0.2 bridge registered twice: the first closure runs k² times (§0) |
| Wrong order | Bevy: panic with instructions (inspector), a silent no-op (`PipelinedRenderingPlugin`), or a plugin added during another plugin's `finish()` that silently never gets `ready`/`finish` (§1.1) |
| Fallible construction | Tauri `initialize`/`setup` return `Result<(), Box<dyn Error>>`; Bevy `build` cannot fail; .NET options validation (`ValidateOnStart`) and scope validation at build |
| Error attribution | IntelliJ `PluginException` represents "an internal error caused by a plugin", and reported ones "may be automatically attributed to corresponding plugins" ([PluginException.java][ij-pluginexception]); Bevy `ErrorContext` names the system (only with `debug`, §1.4); Zed `detach_and_log_err` |
| Version mismatch (out of process) | Nushell: the plugin "exits without answering any calls"; Zed: extension API version range per release channel |

### 7.8 Points of conflict

- **Arena versus ownership.** Bevy and GPUI own all state centrally and hand out IDs or refcounted handles. A dependent stored inside its parent value, as in di's `Scope<P>`, does not match ECS storage or GPUI entity storage. In those hosts the matching forms are relationships with `linked_spawn`, and subscriptions held in fields.
- **Registration needs mutable access to the app.** Bevy plugins mutate `&mut App` once. That blocks re-running registration for hot patching and leaves a sub-plugin added by two plugins with no single owner (§1.3). IntelliJ supports unloading only under restrictions, among them the "do not cache extension instances" rule.
- **Presence versus instances.** Most Rust bridges at plugin level (§7.3) check whether a type is registered, not whether instances coexist. di 0.2's bridge works per instance pair. In Rust, GPUI observations, Bevy queries over entities that hold both components, and Bevy's two-relationship bridge entities also work per live instance; outside Rust, OSGi DS does.
- **Scopes defined by the domain.** No surveyed Rust desktop framework names generic scope levels. Each defines its own: World/state/entity, App/Window/Entity, App/window/webview. Mapping di scopes onto a host means mapping onto that host's own scope objects.
- **Type-keyed lookup.** Every surveyed Rust UI context system except Slint's generated globals looks values up by `TypeId` at runtime; outside Rust, Angular and .NET look up by token or `Type`, also at runtime. Absence is found at use, not at registration or compile time. Bevy's validation step before a system runs, and .NET `ValidateOnBuild`, check earlier but still at runtime.

### 7.9 Where a scoped value sits in each host

Each host fixes where a value of a given scope (§7.1) can be stored, what that storage requires of the value, and which teardown signal reaches it.

| Host | Where values of each scope sit | Required of stored values | Teardown signals |
|---|---|---|---|
| Bevy 0.20.1 | App: resources, each a component on a singleton entity since 0.19 (§1.4). Entity, subtree, state: components, relationships, `DespawnOnExit<S>` (§1.5, §1.6). `!Send` values: only `NonSends`, "singleton storage for non send data in the world", so one value per type per `World` and none per entity ([storage/mod.rs][bevy-storage]) | `Component: Send + Sync + 'static`, and `Resource: Component` ([component/mod.rs][bevy-component], [resource.rs][bevy-resource]). `NonSend` data: `'static` only; systems that use it run on the main thread, and access from another thread panics ([world/mod.rs][bevy-world], [non_send.rs][bevy-nonsend]) | Hooks and lifecycle observers on remove and despawn (§1.5); `insert_non_send` and `remove_non_send` trigger neither ([world/mod.rs][bevy-world]). Dropping the `World` runs `Drop` impls only, no hooks or observers ([../research/bevy-plugins/](../research/bevy-plugins/), check 4.2b); a `NonSend` value dropped with the `World` on another thread is forgotten with a warning ([non_send.rs][bevy-nonsend]) |
| GPUI (Zed `main`) | App: globals, a `TypeId` map of `Box<dyn Any>` on `App`, declared after the entity map and the windows so that it drops after them (source comment: "Drop globals last") ([app.rs][gpui-app]). Window: a `Window` in the `App`'s window map ([app.rs][gpui-app]). Workspace, editor, view: entities, kept as `Box<dyn Any>` in the `App`'s entity map behind refcounted `Entity<T>` handles ([entity_map.rs][gpui-entitymap], §3.1) | `Global: 'static`; `cx.new` takes `T: 'static`; no `Send` ([global.rs][gpui-global], [gpui.rs][gpui-lib]). The `App` lives in an `Rc` on the main thread; only `Send` futures leave it (§3.1) | `on_release`/`observe_release` callbacks once the last strong handle is gone, run while effects are flushed ([context.rs][gpui-context], [app.rs][gpui-app]); `on_app_quit` futures, which native apps await for at most `SHUTDOWN_TIMEOUT` (200 ms) ([app.rs][gpui-app]) |
| Tauri 2.12.7 | App: managed state in a `Mutex<HashMap<TypeId, Box<dyn Any + Send + Sync>>>` ([state.rs][tauri-state]), plus an app-level `ResourceTable`. Window, webview: each has its own `ResourceTable` (an `Arc<Mutex<…>>` shared by its handles) of `Arc<dyn Resource>` keyed by rid ([window/mod.rs][tauri-window], [webview/mod.rs][tauri-webview]) | `manage<T: Send + Sync + 'static>` ([lib.rs][tauri-lib]); `Resource: Any + 'static + Send + Sync` ([resources][tauri-resources]); `Plugin<R>: Send` (§2.1) | `close(rid)` calls `Resource::close`; `cleanup_before_exit` clears every table, and clearing does not call `close()` ([resources][tauri-resources]); managed state stays until exit (§2.2) |
| eframe/egui 0.37.0 | App: fields of the user's `App` value, built once by the `AppCreator` closure and owned by the runner ([epi.rs][eframe-epi]); egui plugins, one per type (§4). Widget: values keyed by `Id` in the `Context`'s `IdTypeMap` (`ctx.data_mut`) ([id_type_map.rs][egui-idtypemap]) | `App`: no bound ([epi.rs][eframe-epi]). `insert_temp` takes `T: 'static + Any + Clone + Send + Sync`; with the `persistence` feature, persisted values must also be serde types ([id_type_map.rs][egui-idtypemap]). `Plugin: Send + Sync` (§4) | `App::on_exit`, "Called once on shutdown, after `Self::save`" ([epi.rs][eframe-epi]); plugin `on_exit` (§4) |
| iced 0.14.0 | App and below: fields of the `State` value that `boot` returns (with an initial `Task`) and that `update` and `view` receive ([application.rs][iced-app]) | `State: 'static`; `Message: Send + 'static` ([application.rs][iced-app]) | not covered here |
| Retained-tree toolkits | Root: root contexts (Dioxus `provide_root_context` and `LaunchBuilder::with_context`; Freya window root and `GlobalContexts`). Subtree: a side table of the providing scope, view or entity (Dioxus, Freya, Floem, Xilem, Vizia). Relm4: the parent's `Controller<C>` (§4) | `Clone + 'static` (Dioxus, Freya, Floem) or `'static` (Vizia), no `Send`, except Dioxus `LaunchBuilder` values (`Send + Sync`) (§4). Relm4: `Component: Sized + 'static`, GTK main thread ([traits.rs][relm4-component], §4) | Dropped with the providing scope, view or entity; dropping a Relm4 `Controller` "usually" stops the component (§4) |
| CLI (cargo) | Invocation: locals of `main`, or one context passed down by reference. cargo creates a `GlobalContext` in `main` and passes `&mut GlobalContext` to the command it runs (`Exec = fn(&mut GlobalContext, &ArgMatches) -> CliResult`) ([main.rs][cargo-main], [commands/mod.rs][cargo-commands]). External plugins: another process (§5.2) | None from the framework | `Drop` when `main` returns. `std::process::exit` runs no destructors on any thread's stack ([process::exit][std-exit]), and cargo's error path ends in it (`exit_with_error`, [lib.rs][cargo-lib]) |
| Embedded (embassy, RTIC) | Program image: `static` items; `StaticCell::init` turns a value built at runtime into `&'static mut T` and panics on a second call ([static_cell][static-cell]). Task: the `#[task]` macro "allocates an array of TaskStorages in a static", sized by `pool_size` (default 1) ([TaskStorage][embassy-taskstorage], [macros][embassy-macros]). RTIC: the `#[shared]`/`#[local]` resources returned from `#[init]` (§5.3) | Task futures: `'static` (`TaskStorage<F: Future + 'static>`) ([TaskStorage][embassy-taskstorage]); synchronization picked per value by the `RawMutex` type parameter; RTIC checks resource access at compile time (§5.3) | None: a `TaskStorage` "may not be deallocated even after the task has finished running" ([TaskStorage][embassy-taskstorage]), and static items "do not call `drop` at the end of the program" ([Reference][rust-ref-static]) |

What the table shows:
- **`!Send` values have few places to go.** Bevy accepts them only in `NonSends`, one value per type per `World`, with no hooks or observers. eframe's `App` struct can hold them; egui's `Id`-keyed data cannot. None of the Tauri stores in the table (managed state, resource tables, plugins) accepts one. GPUI's globals and entities and iced's `State` have no `Send` bound.
- **In Bevy, GPUI and Tauri the outermost scope gets the weakest teardown.** A dropped Bevy `World` runs `Drop` impls but no hooks or observers, and forgets `NonSend` values dropped on a foreign thread. Native GPUI apps wait at most 200 ms for `on_app_quit` futures. Tauri's `cleanup_before_exit` skips the `Resource::close` that `close(rid)` runs. eframe, by contrast, calls `App::on_exit` once on shutdown. A CLI that leaves through `std::process::exit`, and embedded statics, run no destructors at all.
- **Framework stores versus program types.** Bevy, GPUI, Tauri, egui's `Context` and the retained-tree context systems keep scoped values in framework-owned stores reached at runtime by type, ID or handle (§7.8). eframe's `App`, iced's `State`, CLI locals such as cargo's `GlobalContext`, and embedded statics are fields, locals or items of the program's own types.

## Sources

The bracketed citations in the text are reference links. Their targets are defined below this list, which renders invisibly but can be read in the raw file. Source roots:

- Bevy 0.20.1: source at <https://github.com/bevyengine/bevy/tree/v0.20.1>; release notes 0.17–0.20 at <https://bevy.org/news/>; plugin guide at <https://bevy.org/learn/quick-start/plugin-development/>; community proposal (not adopted) at <https://hackmd.io/@fallible/BJ_oByDcbl>.
- Bevy ecosystem: bevy-inspector-egui source on GitHub; feature lists of avian3d 0.8.0, bevy_rapier3d 0.37.0, bevy_asset_loader 0.28.1 and bevy_egui 0.43.1 on docs.rs.
- Tauri: <https://github.com/tauri-apps/tauri/tree/tauri-v2.12.7>, <https://github.com/tauri-apps/plugins-workspace/tree/v2>, <https://v2.tauri.app/>.
- Zed and GPUI: <https://github.com/zed-industries/zed/tree/main> as of 2026-11-25; <https://zed.dev/docs/extensions/developing-extensions>; the stable version from <https://zed.dev/releases/stable>.
- GUI toolkits: tags Dioxus `v0.7.10`, egui `0.37.0`, iced `0.14.0`, Xilem `v0.4.0`; Freya, Vizia, Floem and Relm4 at `main`; Makepad at `master`; Slint docs (`latest`).
- CLI and embedded: clap `v4.6.10`; cargo `master` and the Cargo Book; the git docs and `git.c`; the kubectl docs; the mdBook guide; the Nushell contributor book; the embassy repository and docs.rs (embassy-executor 0.10.0, embassy-executor-macros 0.8.0, embassy-sync 0.8.0, static_cell 2.1.1); the RTIC v2 book; the Rust standard library docs (`std::process::exit`) and the Rust Reference (static items).
- Outside Rust: IntelliJ Platform SDK docs and `PluginException.java` in intellij-community `master`; VS Code API docs and `vscode.d.ts`; OSGi Compendium 8.1, chapter 112; the Eclipse wiki; Microsoft Learn (.NET DI, options, MAUI, the WPF host); angular.dev; InfoQ for the .NET 11 release.
- Research builds in this repository (Rust 1.100.0, Windows MSVC): [../research/bevy-plugins/](../research/bevy-plugins/) (bevy_app/bevy_ecs 0.20.1), [../research/legacy-0.2-defects/](../research/legacy-0.2-defects/), [../research/poc-2015/](../research/poc-2015/), [../research/registration/](../research/registration/) (linkme 0.3.38, inventory 0.3.25, Cargo features), [../research/asset-overrides/](../research/asset-overrides/) (`links` metadata), [../research/axum-composition/](../research/axum-composition/) (Cargo feature unification).
- Version data: crates.io API (`max_stable_version`), queried 2026-11-25; Bevy GitHub releases (v0.20.1, 2026-10-28); VS Code release notes at <https://code.visualstudio.com/updates> (1.148, 2026-11-25).

<!-- Bevy 0.20.1 source (tag `v0.20.1`) and release notes -->
[bevy-plugin]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_app/src/plugin.rs
[bevy-group]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_app/src/plugin_group.rs
[bevy-app]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_app/src/app.rs
[bevy-subapp]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_app/src/sub_app.rs
[bevy-world]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/world/mod.rs
[bevy-event]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/event/mod.rs
[bevy-feathers]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_feathers/src/lib.rs
[bevy-memory]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_asset/src/io/memory.rs
[bevy-defaults]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_internal/src/default_plugins.rs
[bevy-sysparam]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/system/system_param.rs
[bevy-handler]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/error/handler.rs
[bevy-error]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/error/bevy_error.rs
[bevy-debugname]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_utils/src/debug_info.rs
[bevy-cargo]: https://github.com/bevyengine/bevy/blob/v0.20.1/Cargo.toml
[bevy-reflect-toml]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_reflect/Cargo.toml
[bevy-component]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/component/mod.rs
[bevy-resource]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/resource.rs
[bevy-storage]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/storage/mod.rs
[bevy-nonsend]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/storage/non_send.rs
[bevy-commands]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/system/commands/mod.rs
[bevy-lifecycle]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/lifecycle.rs
[bevy-relationship]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/relationship/mod.rs
[bevy-hierarchy]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/hierarchy.rs
[bevy-propagate]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_app/src/propagate.rs
[bevy-scene]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_scene/src/lib.rs
[bevy-embedded]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_asset/src/io/embedded/mod.rs
[bevy-condition]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/schedule/condition.rs
[bevy-statescoped]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_state/src/state_scoped.rs
[bevy-pipelined]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_render/src/pipelined_rendering.rs
[bevy-render]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_render/src/lib.rs
[bevy-sprite]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_sprite/src/lib.rs
[bevy-picking-backend]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_picking/src/backend.rs
[bevy-hotpatch]: https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_app/src/hotpatch.rs
[bevy-dynplugin]: https://github.com/bevyengine/bevy/blob/v0.14.0/crates/bevy_dynamic_plugin/src/loader.rs
[bevy-017]: https://bevy.org/news/bevy-0-17/
[bevy-018]: https://bevy.org/news/bevy-0-18/
[bevy-019]: https://bevy.org/news/bevy-0-19/
[bevy-020]: https://bevy.org/news/bevy-0-20/
[bevy-plugin-guide]: https://bevy.org/learn/quick-start/plugin-development/
[bevy-declarative]: https://hackmd.io/@fallible/BJ_oByDcbl
<!-- Bevy ecosystem crates (latest versions as of 2026-11) -->
[inspector-quick]: https://github.com/jakobhellermann/bevy-inspector-egui/blob/main/crates/bevy-inspector-egui/src/quick.rs
[avian-features]: https://docs.rs/crate/avian3d/0.8.0/features
[rapier-features]: https://docs.rs/crate/bevy_rapier3d/0.37.0/features
[bal-features]: https://docs.rs/crate/bevy_asset_loader/0.28.1/features
[egui-bevy-features]: https://docs.rs/crate/bevy_egui/0.43.1/features
<!-- Tauri 2.12.7 (tag `tauri-v2.12.7`), plugins-workspace `v2`, docs -->
[tauri-plugin-rs]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri/src/plugin.rs
[tauri-lib]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri/src/lib.rs
[tauri-app]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri/src/app.rs
[tauri-resources]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri/src/resources/mod.rs
[tauri-state]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri/src/state.rs
[tauri-window]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri/src/window/mod.rs
[tauri-webview]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri/src/webview/mod.rs
[tauri-mobile]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri/src/plugin/mobile.rs
[tauri-plugin-build]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri-plugin/src/build/mod.rs
[tauri-acl-build]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri-utils/src/acl/build.rs
[tauri-codegen]: https://github.com/tauri-apps/tauri/blob/tauri-v2.12.7/crates/tauri-codegen/src/context.rs
[tauri-fs]: https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/fs/src/lib.rs
[tauri-persisted]: https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/persisted-scope/src/lib.rs
[tauri-plugins]: https://v2.tauri.app/develop/plugins/
[tauri-capabilities]: https://v2.tauri.app/security/capabilities/
[tauri-calling]: https://v2.tauri.app/develop/calling-rust/
<!-- Zed / GPUI (`main` as of 2026-11-25; stable 1.29.3 per [zed.dev/releases](https://zed.dev/releases/stable)) -->
[zed-cargo]: https://github.com/zed-industries/zed/blob/main/Cargo.toml
[zed-main]: https://github.com/zed-industries/zed/blob/main/crates/zed/src/main.rs
[gpui-ownership]: https://github.com/zed-industries/zed/blob/main/crates/gpui/src/_ownership_and_data_flow.rs
[gpui-app]: https://github.com/zed-industries/zed/blob/main/crates/gpui/src/app.rs
[gpui-context]: https://github.com/zed-industries/zed/blob/main/crates/gpui/src/app/context.rs
[gpui-global]: https://github.com/zed-industries/zed/blob/main/crates/gpui/src/global.rs
[gpui-entitymap]: https://github.com/zed-industries/zed/blob/main/crates/gpui/src/app/entity_map.rs
[gpui-lib]: https://github.com/zed-industries/zed/blob/main/crates/gpui/src/gpui.rs
[gpui-subscription]: https://github.com/zed-industries/zed/blob/main/crates/gpui/src/subscription.rs
[gpui-action]: https://github.com/zed-industries/zed/blob/main/crates/gpui/src/action.rs
[gpui-executor]: https://github.com/zed-industries/zed/blob/main/crates/gpui/src/executor.rs
[zed-scheduler]: https://github.com/zed-industries/zed/blob/main/crates/scheduler/src/executor.rs
[zed-gotoline]: https://github.com/zed-industries/zed/blob/main/crates/go_to_line/src/go_to_line.rs
[zed-editor]: https://github.com/zed-industries/zed/blob/main/crates/editor/src/editor.rs
[zed-workspace]: https://github.com/zed-industries/zed/blob/main/crates/workspace/src/workspace.rs
[zed-imageviewer]: https://github.com/zed-industries/zed/blob/main/crates/image_viewer/src/image_viewer.rs
[zed-settings]: https://github.com/zed-industries/zed/blob/main/crates/settings/src/settings_store.rs
[zed-settings-macro]: https://github.com/zed-industries/zed/blob/main/crates/settings_macros/src/settings_macros.rs
[zed-proxy]: https://github.com/zed-industries/zed/blob/main/crates/extension/src/extension_host_proxy.rs
[zed-themeext]: https://github.com/zed-industries/zed/blob/main/crates/theme_extension/src/theme_extension.rs
[zed-assets]: https://github.com/zed-industries/zed/blob/main/crates/assets/src/assets.rs
[zed-grammars]: https://github.com/zed-industries/zed/blob/main/crates/grammars/src/grammars.rs
[zed-util]: https://github.com/zed-industries/zed/blob/main/crates/util/src/util.rs
[zed-wasmhost]: https://github.com/zed-industries/zed/blob/main/crates/extension_host/src/wasm_host.rs
[zed-wit]: https://github.com/zed-industries/zed/blob/main/crates/extension_host/src/wasm_host/wit.rs
[zed-wit-file]: https://github.com/zed-industries/zed/blob/main/crates/extension_api/wit/since_v0.6.0/extension.wit
[zed-ext-docs]: https://zed.dev/docs/extensions/developing-extensions
[zed-ext-crate]: https://crates.io/crates/zed_extension_api
<!-- GUI toolkits -->
[dx-launch]: https://github.com/DioxusLabs/dioxus/blob/v0.7.10/packages/dioxus/src/launch.rs
[dx-usecontext]: https://github.com/DioxusLabs/dioxus/blob/v0.7.10/packages/hooks/src/use_context.rs
[dx-scope]: https://github.com/DioxusLabs/dioxus/blob/v0.7.10/packages/core/src/scope_context.rs
[freya-context]: https://github.com/marc2332/freya/blob/main/crates/freya-core/src/lifecycle/context.rs
[freya-plugins]: https://github.com/marc2332/freya/blob/main/crates/freya-winit/src/plugins.rs
[egui-plugin]: https://github.com/emilk/egui/blob/0.37.0/crates/egui/src/plugin.rs
[egui-context]: https://github.com/emilk/egui/blob/0.37.0/crates/egui/src/context.rs
[egui-idtypemap]: https://github.com/emilk/egui/blob/0.37.0/crates/egui/src/util/id_type_map.rs
[eframe-epi]: https://github.com/emilk/egui/blob/0.37.0/crates/eframe/src/epi.rs
[iced-app]: https://github.com/iced-rs/iced/blob/0.14.0/src/application.rs
[slint-globals]: https://docs.slint.dev/latest/docs/slint/guide/language/coding/globals/
[xilem-env]: https://github.com/linebender/xilem/blob/v0.4.0/xilem_core/src/environment.rs
[vizia-model]: https://github.com/vizia/vizia/blob/main/crates/vizia_core/src/model.rs
[vizia-context]: https://github.com/vizia/vizia/blob/main/crates/vizia_core/src/context/mod.rs
[floem-context]: https://github.com/lapce/floem/blob/main/reactive/src/context.rs
[makepad-cx]: https://github.com/makepad/makepad/blob/master/platform/src/cx_api.rs
[makepad-widgets]: https://github.com/makepad/makepad/blob/master/widgets/src/lib.rs
[relm4-controller]: https://github.com/Relm4/Relm4/blob/main/relm4/src/component/sync/controller.rs
[relm4-component]: https://github.com/Relm4/Relm4/blob/main/relm4/src/component/sync/traits.rs
[relm4-async]: https://github.com/Relm4/Relm4/blob/main/relm4/src/component/async/traits.rs
[relm4-async-builder]: https://github.com/Relm4/Relm4/blob/main/relm4/src/component/async/builder.rs
<!-- CLI and embedded -->
[clap-derive]: https://github.com/clap-rs/clap/blob/v4.6.10/src/_derive/mod.rs
[clap-command]: https://github.com/clap-rs/clap/blob/v4.6.10/clap_builder/src/builder/command.rs
[cargo-commands]: https://github.com/rust-lang/cargo/blob/master/src/bin/cargo/commands/mod.rs
[cargo-main]: https://github.com/rust-lang/cargo/blob/master/src/bin/cargo/main.rs
[cargo-lib]: https://github.com/rust-lang/cargo/blob/master/src/lib.rs
[std-exit]: https://doc.rust-lang.org/std/process/fn.exit.html
[cargo-ext]: https://doc.rust-lang.org/cargo/reference/external-tools.html
[git-path]: https://git-scm.com/docs/git#Documentation/git.txt-codePATHcode
[git-c]: https://github.com/git/git/blob/master/git.c
[kubectl-plugins]: https://kubernetes.io/docs/tasks/extend-kubectl/kubectl-plugins/
[mdbook-pre]: https://rust-lang.github.io/mdBook/for_developers/preprocessors.html
[nu-plugins]: https://www.nushell.sh/contributor-book/plugins.html
[embassy-readme]: https://github.com/embassy-rs/embassy/blob/main/embassy-executor/README.md
[embassy-macros]: https://docs.rs/embassy-executor-macros/0.8.0/embassy_executor_macros/attr.task.html
[embassy-changelog]: https://github.com/embassy-rs/embassy/blob/main/embassy-executor/CHANGELOG.md
[embassy-spawntoken]: https://docs.rs/embassy-executor/0.10.0/embassy_executor/struct.SpawnToken.html
[embassy-taskstorage]: https://docs.rs/embassy-executor/0.10.0/embassy_executor/raw/struct.TaskStorage.html
[embassy-raw]: https://docs.rs/embassy-sync/0.8.0/embassy_sync/blocking_mutex/raw/index.html
[static-cell]: https://docs.rs/static_cell/2.1.1/static_cell/
[rust-ref-static]: https://doc.rust-lang.org/reference/items/static-items.html
[rtic-resources]: https://rtic.rs/2/book/en/by-example/resources.html
[inventory-docs]: https://docs.rs/inventory/0.3.25/inventory/
<!-- Outside Rust -->
[ij-services]: https://plugins.jetbrains.com/docs/intellij/plugin-services.html
[ij-disposer]: https://plugins.jetbrains.com/docs/intellij/disposers.html
[ij-ep]: https://plugins.jetbrains.com/docs/intellij/plugin-extension-points.html
[ij-dynamic]: https://plugins.jetbrains.com/docs/intellij/dynamic-plugins.html
[ij-deps]: https://plugins.jetbrains.com/docs/intellij/plugin-dependencies.html
[ij-modular]: https://plugins.jetbrains.com/docs/intellij/modular-plugins.html
[ij-pluginexception]: https://github.com/JetBrains/intellij-community/blob/master/platform/core-api/src/com/intellij/diagnostic/PluginException.java
[vsc-activation]: https://code.visualstudio.com/api/references/activation-events
[vsc-dts]: https://github.com/microsoft/vscode/blob/main/src/vscode-dts/vscode.d.ts
[vsc-api]: https://code.visualstudio.com/api/references/vscode-api#extensions
[vsc-host]: https://code.visualstudio.com/api/advanced-topics/extension-host
[osgi-ds]: https://docs.osgi.org/specification/osgi.cmpn/8.1.0/service.component.html
[e4-contexts]: https://wiki.eclipse.org/Eclipse4/RCP/Contexts
[ms-di]: https://learn.microsoft.com/en-us/dotnet/core/extensions/dependency-injection/overview
[ms-di-reg]: https://learn.microsoft.com/en-us/dotnet/core/extensions/dependency-injection/service-registration
[ms-options]: https://learn.microsoft.com/en-us/dotnet/core/extensions/options
[ms-maui]: https://learn.microsoft.com/en-us/dotnet/maui/fundamentals/dependency-injection
[ms-wpf-host]: https://learn.microsoft.com/en-us/dotnet/desktop/wpf/app-development/how-to-use-host-builder
[dotnet11]: https://infoq.com/news/2026/11/dotnet-11-release
[ng-hier]: https://angular.dev/guide/di/hierarchical-dependency-injection
[ng-providers]: https://angular.dev/guide/di/defining-dependency-providers
