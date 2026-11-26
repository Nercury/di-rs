# Symfony composition: components, bundles, bridges

Scope: how Symfony applications are assembled from components and bundles, how independent bundles integrate through shared bundles, bridge packages and contracts, and the DI container mechanics underneath.

As of: 2026-11-25. Symfony 7.4.24 (LTS), 8.1.12 (current stable), 8.2.0-RC1 (release candidate, release planned for 2026-11) per [symfony.com/releases][releases]; Symfony Flex 2.12.0; symfony/contracts 3.8.1; API Platform 5.0.9; Sylius 2.3.3 (SyliusResourceBundle 1.14.2, Twig Hooks 0.14.3); SonataAdminBundle 4.45.0; Shopware 6.7.16.2; Drupal 11.4.13; Symfony UX 3.8; DoctrineBundle 3.4.2; Spring Boot 4.2.0. Source links point at the `8.1` branch, the `v8.2.0-RC1` tag, or the release tag of each project.

**Terms.** The project vision calls these units "Features". Symfony's word is **bundle**, and this doc uses Symfony's terms:

| Vision term | Symfony term | What it is |
|---|---|---|
| library | component | standalone PHP library, no framework wiring |
| Feature | bundle | package whose class the kernel registers; brings DI wiring, a config schema, resources |
| registry | `config/bundles.php` | list of enabled bundles per environment |
| common Feature acting as bridge | hub bundle (FrameworkBundle, SyliusResourceBundle, SonataAdminBundle, ApiPlatformBundle) or bridge package (`symfony/twig-bridge`, `symfony/amazon-mailer`) | see §4 |
| — | contract | interface-only package (`symfony/*-contracts`, PSR) |
| — | recipe, pack | install-time automation and metapackages (Symfony Flex) |

Shopware and Sylius call their bundles "plugins"; Drupal "modules" are not Symfony bundles but use the Symfony DI component. Resource shipping and overriding (templates, translations, assets) and compilation/caching costs are covered in [symfony-assets-and-performance.md](symfony-assets-and-performance.md); Rust-side counterparts in [rust-ecosystem.md](rust-ecosystem.md) and the synthesis in [gap-analysis.md](gap-analysis.md).

---

## 1. Components vs bundles

### 1.1 Components

- A component is a decoupled library (`symfony/mailer`, `symfony/routing`, ...): plain classes constructed with `new`, no container required. The 8.1 source tree holds 58 components plus 112 per-vendor bridge packages under `Component/*/Bridge/*` (82 notifier, 20 mailer, 5 messenger, 4 translation, 1 lock) ([tree][src-tree]).
- Used without bundles by other projects (Packagist, 2026-11):
  - Laravel 13.44.1 requires 11 components (console, error-handler, finder, http-foundation, http-kernel, mailer, mime, process, routing, uid, var-dumper) at `^7.4 || ^8.0` ([laravel/framework][pkg-laravel]).
  - Drupal 11.4.13 requires 15 components, including dependency-injection, event-dispatcher, http-kernel, routing, serializer, validator, yaml, plus psr-http-message-bridge, at `^7.4` ([drupal/core][pkg-drupal]).
  - Composer 2.11.3 uses console, filesystem, finder, process ([composer/composer][pkg-composer]).

### 1.2 Bundles

A bundle is the integration unit. The kernel instantiates its class and from it obtains ([docs][doc-bundles], [BundleInterface][src-bundleiface]):

- a **DI extension**: `load()` turns the validated config into service definitions;
- a **config tree**: a schema with defaults, validation and merge rules, under an alias derived from the class name (`AcmeBlogBundle` → `acme_blog`) ([AbstractBundle][src-abstractbundle]);
- **compiler passes** registered in `build()` (since 8.1 a bundle class that implements `CompilerPassInterface` is also registered as a pass, [KernelTrait][src-kerneltrait]);
- **resources** resolved relative to `getPath()`: `templates/` (Twig namespace `@AcmeBlog`), `translations/`, `public/` (copied by `assets:install`), `assets/` (Stimulus controllers), `config/` (service files, routes) ([docs][doc-bundles]).

The framework's own features are bundles: FrameworkBundle, SecurityBundle, TwigBundle, DebugBundle, WebProfilerBundle.

### 1.3 Bundle authoring model (7.4, 8.1)

| Method | Called | Purpose |
|---|---|---|
| `build(ContainerBuilder)` | once per container build ("only ever called once when the cache is empty", [BundleInterface][src-bundleiface]) | register compiler passes, extra extensions |
| `configure(DefinitionConfigurator)` | compile time | define the config tree (`AbstractBundle`) |
| `prependExtension(ContainerConfigurator, ContainerBuilder)` | compile time, before any `load()` | push config into *other* bundles |
| `loadExtension(array $config, ContainerConfigurator, ContainerBuilder)` | compile time | define services from the already merged and validated `$config` |
| `boot()` / `shutdown()` | every kernel boot / shutdown, in registration order ([AbstractKernel][src-abstractkernel]) | runtime setup (FrameworkBundle configures the error handler and global `Request` settings here) |
| `getPath()` | always | resource root; `AbstractBundle` assumes `src/` holds the class and returns its parent ([source][src-abstractbundle]) |

```php
// AbstractBundle exists since 6.1 (HttpKernel); 8.1 adds a DI-level base class
// for kernels without HTTP (Symfony\Component\DependencyInjection\Kernel\AbstractBundle).
final class AcmeSocialBundle extends AbstractBundle
{
    public function configure(DefinitionConfigurator $definition): void
    {
        $definition->rootNode()->children()
            ->arrayNode('twitter')->children()
                ->integerNode('client_id')->end()
                ->scalarNode('client_secret')->end()
            ->end()->end()
        ->end();
    }

    public function prependExtension(ContainerConfigurator $c, ContainerBuilder $b): void
    {
        $c->extension('framework', ['cache' => ['prefix_seed' => 'acme/social']], prepend: true);
    }

    public function loadExtension(array $config, ContainerConfigurator $c, ContainerBuilder $b): void
    {
        $c->import('../config/services.php');
        $c->services()->get('acme_social.twitter_client')
            ->arg(0, $config['twitter']['client_id']);
    }
}
```

- The older style, a `DependencyInjection\AcmeHelloExtension` class (`load(array $configs, ...)`) plus a `Configuration` class, still works; the `AbstractBundle` hooks are the recommended form ([docs][doc-bundle-ext], [docs][doc-bundle-config]).
- `load()` receives a **temporary** builder that holds only parameters. It cannot see other bundles' definitions, which is why cross-bundle inspection lives in compiler passes ([docs][doc-bundle-ext]).
- Conventions for reusable bundles ([best practices][doc-bundle-bp]): service ids prefixed with the alias (`acme_blog.*`); services defined explicitly, without autowiring or autoconfiguration, "to not impose an overhead when compiling application services"; private by default; public entry points exposed as autowiring aliases from an interface (MonologBundle: `Psr\Log\LoggerInterface` → `logger`); Composer `type: symfony-bundle`.
- Directory layout ([docs][doc-bundles]): `assets/ config/ public/ src/ templates/ tests/ translations/`. The legacy layout kept everything under `Resources/`.

### 1.4 Why application code stopped being a bundle (4.0+)

- Up to 3.4, `AppKernel::registerBundles()` returned bundle instances from PHP code with `if` branches per environment, and application code lived in `AppBundle` ([symfony-standard 3.4][se-34]).
- April 2017, Fabien Potencier: the first best practices chose a single `AppBundle` "to avoid a too-big disruption, but also because Symfony was not ready to support bundle-less applications as a first class citizens"; "Symfony 4 will recommend and generate bundle-less applications", "just use `App\` as a namespace". Stated reasons: "It reduces the perceived complexity" and makes code feel "more decoupled from Symfony" ([blog][fabpot-2017]).
- Current rule: "Don't create bundles to organize your own internal application logic", only to share features between applications ([best practices][doc-bp-nobundle]).
- What replaced each AppBundle role: `config/services.yaml` loading `src/` with `autowire`/`autoconfigure`; the kernel itself can act as an extension and compiler pass (3.4: "made kernels implementing `CompilerPassInterface` able to process the container", [changelog][cl-httpkernel]); `templates/` and `translations/` at the project root. Bundle inheritance (`getParent()`) was deprecated in 3.4 and removed in 4.0 ([changelog][cl-httpkernel], [UPGRADE-4.0][upgrade-40]); its override use case became `templates/bundles/<Name>/` ([override docs][doc-override]).

### 1.5 2026 restructuring: the bundle system moves into the components

- **8.1**: the DependencyInjection component ships `Kernel\{AbstractKernel, KernelTrait, AbstractBundle, BundleInterface, RequiredBundle, ServicesBundle}`, so console tools and workers get the same bundle and container lifecycle without HttpKernel ([docs][doc-httpless], [changelog][cl-di-82]). `ServicesBundle` provides the core services (parameter bag, event dispatcher, filesystem, clock, env var processors, service resetter) and the base autoconfiguration rules ([source][src-servicesbundle]). The Console component ships `ConsoleBundle`. HttpKernel's `BundleInterface` and `Bundle::registerCommands()` are deprecated.
- **8.2.0-RC1**: each component ships its own bundle (`Symfony\Component\Mailer\MailerBundle`, `CacheBundle`, `RouterBundle`, about 30 in total). FrameworkBundle carries 33 `#[RequiredBundle]` attributes: ServicesBundle, RouterBundle and CacheBundle are mandatory, the rest use `ignoreOnInvalid: true`. Every `framework.<key>` becomes an alias of the component bundle's config (`framework.mailer` ≡ `mailer`; three root keys are spelled differently: `framework.assets` → `asset`, `framework.translator` → `translation`, `framework.workflows` → `workflow`) ([FrameworkBundle][src-fwbundle-82], [changelog][cl-fw-82], [Configuration][src-fwconf-82]). The split becomes "same Composer package, optional bundle class" rather than "separate packages". The `symfony/mailer` recipe for 8.2 writes a top-level `mailer:` key instead of `framework: mailer:` ([recipe][recipe-mailer-config]).

---

## 2. The registry: `config/bundles.php`

```php
// config/bundles.php: maintained by Flex; read by MicroKernelTrait / KernelTrait
return [
    Symfony\Bundle\FrameworkBundle\FrameworkBundle::class => ['all' => true],
    Symfony\Bundle\DebugBundle\DebugBundle::class => ['dev' => true],
    Symfony\Bundle\WebProfilerBundle\WebProfilerBundle::class => ['dev' => true, 'test' => true],
];
```

- A bundle is instantiated when `$envs[$env] ?? $envs['all'] ?? false` is true ([KernelTrait][src-kerneltrait], [MicroKernelTrait][src-microkernel]). Without the file, `MicroKernelTrait` registers only FrameworkBundle, plus the bundles FrameworkBundle requires (below).
- Two bundles with the same short name are a `LogicException` ([KernelTrait][src-kerneltrait]).
- **Required bundles (8.1)** ([docs][doc-bundles], [RequiredBundle][src-requiredbundle], [KernelTrait][src-kerneltrait]):

```php
#[RequiredBundle(AcmeCoreBundle::class)]                              // error if class missing
#[RequiredBundle(AcmeMarkdownBundle::class, ignoreOnInvalid: true)]   // skipped if class missing
class AcmeBlogBundle extends AbstractBundle {}
```

  Dependencies are registered right before the requiring bundle, recursively, each once. Per the docs they inherit the requirer's environments unless `bundles.php` lists them explicitly, in which case the explicit entry wins. In the 8.1 code an explicit entry can add environments or register the dependency earlier, but it cannot switch it off: `registerBundle()` registers every missing required bundle of a registered bundle without checking environments (source reading, not run). The resolved list is cached as `<ContainerClass>.bundles.php`; in debug mode the cache is rebuilt when `bundles.php` changes or the container is stale, because `ignoreOnInvalid` targets can appear or disappear ([KernelTrait][src-kerneltrait]). In 8.2 the cache stores class names, and a kernel booting from it instantiates only the bundles that define a constructor or destructor or override `boot()`, `shutdown()` or `setContainer()`; the others are created on demand ([8.2 KernelTrait][src-kerneltrait-82], [DI changelog][cl-di-82]).
- **Registration activates the bundle.** Every registered bundle's extension is loaded even when the app has no config for it: it gets an empty config, so defaults apply. In 7.4 HttpKernel's `MergeExtensionConfigurationPass` "Ensures certain extensions are always loaded" ([7.4 source][src-merge-74]); 8.1 moved this into the DI pass's `$extensions` argument ([source][src-merge]).
- **Registration also makes a bundle's conventional directories visible to hub bundles**, through the `kernel.bundles` (name → class) and `kernel.bundles_metadata` (name → path) parameters ([KernelTrait][src-kerneltrait]):
  - TwigBundle registers each bundle's `templates/` (or `Resources/views/`) under `@<Name>`, preceded by the app's `templates/bundles/<Name>/` ([TwigExtension][src-twigext]);
  - DoctrineBundle's `auto_mapping` maps every registered bundle's entities ([DoctrineExtension][doctrine-ext]);
  - API Platform scans every bundle for API resources (§5.1).
- The reverse is an error at compile time: config for an unregistered extension fails with "There is no extension able to load the configuration for ...", plus "Did you forget to install or enable the DoctrineBundle?" for well-known aliases ([UndefinedExtensionHandler][src-undef]). 8.2 can name the package to install (`.container.extension_packages`, [changelog][cl-di-82]). Loading stops at the first unknown namespace or the first failing config node. One node's "Unrecognized options" message lists all unknown keys of that node, so a single load reports one problem area (8.1 source reading; see [rust-ecosystem.md §5](rust-ecosystem.md), which contrasts this with research/config-protocol's all-errors report).

### 2.1 Build sequence

1. `Kernel::boot()` → `initializeBundles()` (registry) → `initializeContainer()`: include the cached container if fresh, otherwise build, compile and dump ([KernelTrait][src-kerneltrait]).
2. `prepareContainer()`: for each bundle in order `registerExtension()`; then each bundle's `build()`; then the kernel's `build()`.
3. App config is loaded into the builder in this order: `config/packages/*.{php,yaml}`, `config/packages/<env>/*`, `config/services.yaml`, `config/services_<env>.yaml` ([KernelTrait][src-kerneltrait], [docs][doc-config]). Service definitions go straight into the builder; top-level keys such as `doctrine:` are stored as extension configs.
4. `compile()` starts with `MergeExtensionConfigurationPass` ([source][src-merge]):
   1. empty config for registered extensions that have none;
   2. every `prepend()`, in registration order;
   3. every `load()`, each on a temporary builder that is then merged back;
   4. the app's definitions and aliases are re-added last, so on an id clash the **app wins** over any bundle (`$container->addDefinitions($definitions)`).
5. The remaining passes run: autoconfiguration, decoration, autowiring, validation, removal of unused services, inlining ([PassConfig][src-passconfig]). The container is dumped to PHP and cached.
6. `boot()` of every bundle, in order.

### 2.2 Where bundle order matters

| Effect of order | Rule | Source |
|---|---|---|
| Required bundles | registered immediately before the bundle that requires them | [KernelTrait][src-kerneltrait] |
| `prepend()` conflicts | "the bundle that is registered **first** will take priority" for the same key | [docs][doc-prepend] |
| `load()` id clashes between bundles | later extension's definition replaces the earlier one (`merge()` → `setDefinition`); the app overrides all | [MergeExtension][src-merge], [ContainerBuilder][src-cb] |
| Compiler passes | sorted by phase and priority; equal priority keeps registration order (bundle order) | [PassConfig][src-passconfig] |
| Translations | project `translations/` beats every bundle; overrides work per key. Between bundles the docs say bundles "appearing earlier have higher priority", but in the 8.1 code `FrameworkExtension` adds bundle directories in registration order and `MessageCatalogue::add()` lets each later file replace earlier keys, so the later bundle wins (source reading, not run) | [docs][doc-translation], [FrameworkExtension][src-fwext], [MessageCatalogue][src-msgcatalogue] |
| `boot()` / `shutdown()` | registration order | [AbstractKernel][src-abstractkernel] |
| Templates | each bundle has its own namespace, so order is irrelevant; the app's `templates/bundles/<Name>/` is searched first | [TwigExtension][src-twigext] |
| Shopware storefront templates | plugin order and `getTemplatePriority()` decide the inheritance chain (§5.4) | [hierarchy][sw-hierarchy] |

Flex appends newly installed bundles to the end of `bundles.php`, so the order is roughly install order ([BundlesConfigurator][flex-bundles]).

### 2.3 Environment-specific activation

- Per bundle: env keys in `bundles.php`. Recipes list the environments in their `bundles` key; Flex's auto-generated recipes (§3.2) register bundles from `require-dev` packages for `['dev', 'test']` ([Flex][flex-main]).
- Per config: `config/packages/<env>/`, `services_<env>.yaml`, and `when@prod:` blocks inside any config file (5.3) ([docs][doc-config]).
- Per class: `#[When(env: 'dev')]` (5.3) and `#[WhenNot]` (7.2) skip auto-registration ([docs][doc-svc]).
- Each env+debug pair compiles its own container class, e.g. `App_KernelProdContainer` ([KernelTrait][src-kerneltrait]). `APP_RUNTIME_ENV` / `kernel.runtime_environment` is resolved at runtime, so one compiled `prod` container can serve several deployments ([docs][doc-config]).

---

## 3. Composer + Symfony Flex: from `composer require` to working functionality

### 3.1 Composer's part

- Package metadata: `type: symfony-bundle`; `provide` for virtual packages such as `psr/cache-implementation` (§4.3); `conflict` to constrain optional integrations (§4.2).
- `Composer\InstalledVersions`, the runtime API added in Composer 2, is what `ContainerBuilder::willBeAvailable()` queries (§4.1) ([ContainerBuilder][src-cb]).
- `extra.symfony.require` (or `SYMFONY_REQUIRE`) makes Flex pin every `symfony/*` package to one minor line ([Flex][flex-main]).

### 3.2 Flex: recipe resolution

- Flex is a Composer plugin that hooks `require`, `update` and `remove` ([docs][doc-setup-flex]). `composer require logger` works because the recipe index maps aliases to packages (`logger` → `symfony/monolog-bundle`, `orm` → `symfony/orm-pack`). As of 2026-11-25 the official index lists 269 recipes and 740 aliases ([index][recipes-index]).
- Repositories ([docs][doc-setup-flex], [README][recipes-readme]):
  - official `symfony/recipes`: curated, may define aliases;
  - `symfony/recipes-contrib`: 840 recipes, no aliases. Flex 2.12.0 queries both indexes by default and asks for permission before applying a contrib recipe unless `extra.symfony.allow-contrib` is set ([contrib index][recipes-contrib-index], [Downloader][flex-downloader], [Flex][flex-main]);
  - private recipe endpoints via `extra.symfony.endpoint` ([Downloader][flex-downloader]).
- Recipe directories are named after the **minimum** package version they support. A `conflict` key makes Flex fall back to an older recipe ([README][recipes-readme]).
- Without a recipe, Flex writes an **auto-generated recipe** that only registers the bundle class. The class is located from the PSR-4 namespace by naming convention (`…\FooBundle`; `sylius-plugin` packages may end in `Plugin`). It is accepted if the package type is `symfony-bundle` or the class file references HttpKernel's `Bundle`/`AbstractBundle`; the heuristic does not look for the 8.1 DI-level `AbstractBundle` ([Flex][flex-main], [SymfonyBundle][flex-symfonybundle]). The README's submission checks accordingly reject a recipe that only registers a bundle for all environments ([README][recipes-readme]).

### 3.3 Configurators, in execution order ([Configurator.php][flex-configurator], [README][recipes-readme])

| Configurator | Effect on install | On `composer remove` |
|---|---|---|
| `bundles` | appends `Class => [env => true]` to `bundles.php` | entry removed ([source][flex-bundles]) |
| `copy-from-recipe` / `copy-from-package` | copies files (`config/packages/x.yaml`, `config/routes/x.yaml`, `src/Entity/.gitignore`); existing files are not overwritten without `--force` | files listed in `symfony.lock` are deleted unless another recipe also lists them ([source][flex-copy], [Options][flex-options]) |
| `env` / `dotenv` | appends variables to `.env` / `.env.<name>`, wrapped in `###> vendor/pkg ###` markers; `%generate(secret)%` creates random values | marked block removed |
| `container` | adds parameters to `services.yaml` | removed |
| `makefile` | appends a marked block | marked block removed |
| `composer-scripts`, `composer-commands` | add `auto-scripts` entries (e.g. `assets:install`) or `scripts` entries | removed |
| `gitignore`, `dockerfile`, `docker-compose` | append marked blocks or lines | marked blocks removed |
| `add-lines` (runs after the others) | inserts lines at the top, the bottom or after a target in arbitrary files (`webpack.config.js`, `assets/app.js`) | — |
| `post-install-output` | prints `post-install.txt` after all recipes ran (handled in `Flex.php`, not `Configurator.php`); shown again by `composer recipes vendor/pkg` | — |

Real manifest, `doctrine/doctrine-bundle` recipe 3.1 (abridged, [source][recipe-doctrine]):

```json
{
  "bundles": { "Doctrine\\Bundle\\DoctrineBundle\\DoctrineBundle": ["all"] },
  "copy-from-recipe": { "config/": "%CONFIG_DIR%/", "src/": "%SRC_DIR%/" },
  "env": { "DATABASE_URL": "postgresql://app:!ChangeMe!@127.0.0.1:5432/app?serverVersion=16&charset=utf8" },
  "dockerfile": ["RUN install-php-extensions pdo_pgsql"],
  "docker-compose": { "docker-compose.yml": { "services": ["database:", "  image: postgres:${POSTGRES_VERSION:-16}-alpine"] } },
  "conflict": { "symfony/framework-bundle": "<8.2" }
}
```

### 3.4 Packs, lock, updates, ownership

- **Packs** are metapackages (`symfony/debug-pack`, `symfony/orm-pack`). Flex unpacks them: the pack's dependencies replace the pack in `composer.json`, so the app owns the list ([docs][doc-setup-flex]).
- **`symfony.lock`** must be committed. It records per package the recipe repo, branch, version, git `ref` and the files it created ([docs][doc-setup-flex]; example entry: `api-platform/symfony` → `config/packages/api_platform.yaml`, `config/routes/api_platform.yaml`, `src/ApiResource/.gitignore`, [Sylius lock][sylius-lock]).
- **`composer recipes:update [pkg]`** (Flex 1.18 / 2.1+) diffs the installed recipe version against the latest one and applies the diff with `git apply -3`. Conflicts are resolved like git conflicts. Files that the new recipe drops are removed unless the user modified them ([docs][doc-upgrade-minor], [blog][blog-recipes-update], [RecipePatcher][flex-patcher]).
- **Ownership**: generated files are ordinary application files. They are committed and edited freely, and Flex writes them only once. Later recipe changes reach the app only through `recipes:update`.
- **What still needs files after install**: "Routing is never automatically imported in Symfony" ([override docs][doc-override]). Bundles that serve routes depend on a recipe-copied `config/routes/*.yaml` (API Platform does this). Laravel differs: `extra.laravel.providers` package discovery registers providers with no generated file, and providers can call `loadRoutesFrom()` ([Laravel docs][laravel-discovery]).

---

## 4. Integration between independent bundles

### 4.1 Conditional integration: activating code when another package or bundle is present

| Check | Where | Evaluated | Example |
|---|---|---|---|
| `class_exists` / `interface_exists` | extension, config tree, compiler pass | compile time | DoctrineBundle keeps its form services only if `AbstractType` exists and its entity-exists validator only if `ConstraintValidator` exists, and loads the Messenger middleware only if `MessageBusInterface` exists ([source][doctrine-ext]) |
| `ContainerBuilder::willBeAvailable($pkg, $class, $parents)` (5.3+) | extension, config tree | compile time | true if the class exists **and** the package is unknown to Composer, or installed as a non-dev dependency, or a listed parent package is the root or is itself dev-only (or the root is `symfony/symfony`). This keeps features from being compiled in for packages that `composer install --no-dev` would remove ([source][src-cb]) |
| `kernel.bundles` parameter / `$container->getExtensions()` / `hasExtension()` | `prepend()`, `load()` | compile time | API Platform removes its Twig-rendered GraphiQL action unless `kernel.bundles` contains `TwigBundle` (and throws if GraphiQL is enabled without it); its `prepend()` checks `getExtensions()['lexik_jwt_authentication']` ([source][apip-ext]) |
| `$container->has('service.id')` | compiler pass (sees all definitions) | compile time | TwigBundle predefines untagged bridge extensions; `ExtensionPass` tags them `twig.extension` only when the backing service exists (`router`, `form.extension`, `html_sanitizer`, `fragment.handler`, `request_stack`) and removes those whose library class is missing; untagged leftovers are later dropped as unused ([source][src-twigpass]) |
| `container.remove_if_missing` tag (8.2) | any service definition | compile time, iterated to a fixpoint | see below ([source][src-removemissing-82]) |
| Reference invalid-behavior `ignore` / `null`; `decoration_on_invalid` | definitions | compile time | optional dependencies; decorators of optional services |
| `prepend()` into another extension | bundle | compile time, before `load()` | enable features of another bundle when both are installed |

**FrameworkBundle as hub (7.4, 8.1).** Most component sections of the `framework` config (form, assets, translator, validation, serializer, lock, messenger, mailer, notifier, http_client, ...) default to *enabled* when the component is installed as a non-dev dependency, and to *disabled* otherwise ([Configuration][src-fwconf]):

```php
$enableIfStandalone = static fn (string $package, string $class) =>
    !class_exists(FullStack::class) && $willBeAvailable($package, $class) ? 'canBeDisabled' : 'canBeEnabled';
// ...
->arrayNode('mailer')->{$enableIfStandalone('symfony/mailer', Mailer::class)}()
```

`FullStack` is a marker class present only when the monolithic `symfony/symfony` package is installed; in that case every such section defaults to off ([source][src-fullstack]). Since 7.0 `FrameworkExtension` throws when an application requires `symfony/symfony` (deprecated in 6.1), so the marker only matters when `symfony/symfony` is the root package, i.e. inside the Symfony repository itself. `FrameworkExtension` then imports each component's service files only for enabled sections. In the 8.1 branch `FrameworkExtension` calls `willBeAvailable()` at 41 sites, and `Configuration` routes 22 section defaults through `$enableIfStandalone` ([FrameworkExtension][src-fwext], [Configuration][src-fwconf]). In 8.2.0-RC1 these sections move into the per-component bundles: FrameworkBundle requires each with `ignoreOnInvalid` (§1.5), so a component bundle is registered whenever its class exists, and its root node is `canBeDisabled()` ([MailerBundle][src-mailerbundle-82]). `#[RequiredBundle]` resolution checks only `class_exists()`, so the dev-only distinction of `willBeAvailable()` no longer decides these defaults (RC1 source reading, not run).

**Declarative removal (8.2).** A definition declares what it needs, and `RemoveMissingDependenciesPass` drops it when a condition fails. Every attribute of a tag must hold and every tag must hold; a `service` list holds if any one of them exists. The container is swept repeatedly, because removing one definition can invalidate another. The pass runs near the start of compilation (`TYPE_BEFORE_OPTIMIZATION`, priority 100), so definitions that compiler passes with the default priority 0 remove later do not trigger it ([source][src-removemissing-82], [8.2 PassConfig][src-passconfig-82]):

```yaml
services:
    app.search_bridge:
        class: App\SearchBridge
        tags:
            - { name: container.remove_if_missing, service: [search.client, search.fallback] }
            - { name: container.remove_if_missing, class: Vendor\Client, package: vendor/client }
```

**Configuring another bundle with `prepend()`.** Real examples:

- API Platform turns on `framework.serializer` and `framework.property_info`, and enables `lexik_jwt_authentication.api_platform` when LexikJWTAuthenticationBundle is registered ([source][apip-ext]).
- SyliusResourceBundle enables FOSRestBundle's body listener ([source][sylius-res-prepend]).
- Sylius CoreBundle pushes `driver` into the configs of 17 domain bundles (`sylius_order`, `sylius_payment`, ...) and Doctrine identity settings into `doctrine` (guarded by `hasExtension('doctrine')`) ([source][sylius-core-ext]).
- Resources outside the conventional directories are announced the same way: by prepending `twig.paths` (directory → namespace) or `doctrine.orm.mappings` (`dir`, `prefix`, `type`), or by registering DoctrineBundle's `DoctrineOrmMappingsPass` from `build()`, which SyliusResourceBundle does ([TwigBundle config][src-twigconf], [DoctrineBundle config][doctrine-conf], [AbstractResourceBundle][sylius-res-bundle]).

Prepended values sit *below* the app's config files, so the app always overrides them ([docs][doc-prepend]).

### 4.2 Bridge packages

Two kinds of package carry "bridge" in their name.

**(a) Library ↔ Symfony bridges** in `src/Symfony/Bridge` (8.1: Doctrine, Monolog, PhpUnit, PsrHttpMessage, Twig) ([tree][src-bridges]). Each requires the third-party library and declares `conflict` against incompatible versions of optional Symfony components instead of requiring them. Example: twig-bridge requires only `twig/twig` and `symfony/translation-contracts` and conflicts with old `symfony/form`/`symfony/mime`.

| Bridge | Code inside | Activated by |
|---|---|---|
| twig-bridge | Twig extensions for routing, translation, forms, assets, security, workflow, importmap, ...; form theme templates; `TemplatedEmail`/body renderer; translation extractor | TwigBundle: `willBeAvailable('symfony/form', ...)` → `form.php`, mailer → `mailer.php`, ...; `ExtensionPass` tags an extension only if its service exists ([TwigExtension][src-twigext], [ExtensionPass][src-twigpass]) |
| doctrine-bridge | `EntityType` form type, `UniqueEntity` constraint, `EntityUserProvider`, `ManagerRegistry` base class, Messenger middleware, PropertyInfo extractor, data collector, id generators | DoctrineBundle (separate repository) with `class_exists` checks per integration ([source][doctrine-ext]) |
| monolog-bridge | handlers (console etc.), processors, formatters | MonologBundle |
| psr-http-message-bridge | HttpFoundation ⇄ PSR-7 factories, controller value resolver, response listener | no bundle in the 8.1 tree references it; the `symfony/psr7-pack` recipe copies `config/packages/psr_http_message_bridge.yaml`, which defines the factories and leaves the value resolver and response listener commented out ([recipe][recipe-psr7-pack], [docs][doc-psr7]) |

**(b) Transport/provider packages** (`symfony/amazon-mailer`, `symfony/slack-notifier`, `symfony/amqp-messenger`, `symfony/crowdin-translation-provider`, ...). Each implements one component factory interface for one vendor. A package becomes usable just by being installed ([8.1 FrameworkExtension][src-fwext], [8.2 MailerBundle][src-mailerbundle-82], [mailer_transports.php][src-mailertransports-82]):

1. The hub (FrameworkBundle in 8.1, MailerBundle in 8.2) carries a **closed list** of known factory classes and defines one service per factory, tagged `mailer.transport_factory`, even when the class does not exist.
2. In `load()`, each factory definition whose package is not installed is removed:

   ```php
   foreach ($classToServices as $class => [$package, $service]) {   // e.g. SesTransportFactory => ['symfony/amazon-mailer', 'mailer.transport_factory.amazon']
       if (!ContainerBuilder::willBeAvailable($package, $class, ['symfony/mailer'])) {
           $container->removeDefinition($service);
       }
   }
   ```
3. `mailer.transport_factory` receives `tagged_iterator('mailer.transport_factory')`. At runtime the DSN scheme (`ses+api://...`) selects the factory whose `supports()` matches.
4. A third-party transport outside the list registers its own service with the tag (app config or its own bundle).

### 4.3 Contracts

- `symfony/contracts` 3.8.1 is split into `cache-`, `deprecation-`, `event-dispatcher-`, `http-client-`, `service-` and `translation-contracts` ([tree][src-contracts-tree]).
- Rules from the [README][src-contracts]: "small and consistent sets of PHP interfaces, traits, normative docblocks and reference test suites"; "all contracts must have a proven implementation to enter this repository"; built on PSRs where applicable.
- Implementations advertise themselves through Composer virtual packages (`provide`). From the 8.1 component manifests:
  - `symfony/cache`: `psr/cache-implementation`, `psr/simple-cache-implementation`, `symfony/cache-implementation`;
  - `symfony/dependency-injection`: `psr/container-implementation`, `symfony/service-implementation`;
  - `symfony/event-dispatcher`: `psr/event-dispatcher-implementation`;
  - `symfony/http-client`: `psr/http-client-implementation`;
  - `symfony/clock`: `psr/clock-implementation`.
- PSRs in play: 3 (log), 6 and 16 (cache), 7, 17 and 18 (HTTP), 11 (container), 14 (events), 20 (clock).
- In the container, a contract becomes injectable through an autowiring alias from the interface to a service id, which the implementing bundle registers ([autowiring docs][doc-autowiring]). Some contracts are marker interfaces that autoconfiguration acts on: `ResetInterface` → `kernel.reset` tag; `ServiceSubscriberInterface` → `container.service_subscriber` ([ServicesBundle][src-servicesbundle]).

### 4.4 Extension points: tags, autoconfiguration, collections, compiler passes

A **tag** is a named label with attributes on a definition ([docs][doc-tags]). It means nothing until a consumer collects it.

*Bundle side: declare the extension point and the rule.* From `ServicesBundle::loadExtension()` (8.1, closure abridged, [source][src-servicesbundle]):

```php
$container->registerForAutoconfiguration(EventSubscriberInterface::class)->addTag('kernel.event_subscriber');
$container->registerForAutoconfiguration(ResetInterface::class)->addTag('kernel.reset', ['method' => 'reset']);
$container->registerAttributeForAutoconfiguration(AsEventListener::class,
    static function (ChildDefinition $d, AsEventListener $a, \ReflectionClass|\ReflectionMethod $r) {
        $d->addTag('kernel.event_listener', get_object_vars($a));   // method name filled from $r
    });
```

*Contributor side (app or another bundle)*: implement the interface or add the attribute. Autoconfigured services are tagged without listing them anywhere. Attribute forms: `#[AutoconfigureTag]` and `#[Autoconfigure]` on interfaces or base classes (5.3+); `#[AsEventListener]`, `#[AsCommand]`, `#[AsMessageHandler]`, `#[AsController]`, `#[AsDecorator]`, `#[AsAlias]`, `#[AsTaggedItem]` on classes. Autoconfiguration applies only to definitions with `autoconfigure: true`, which the app's `_defaults` enable. This is why bundles define their own services explicitly but still *provide* autoconfiguration rules for app classes ([docs][doc-tags], [best practices][doc-bundle-bp]).

*Consumer side*: collect without a compiler pass ([docs][doc-tags], [locators][doc-locators]):

```php
public function __construct(
    #[AutowireIterator('app.handler')] iterable $handlers,     // ordered by priority; lazy iteration
    #[AutowireLocator('app.handler')] ContainerInterface $byId, // PSR-11 subset, instantiates on get()
) {}

#[AsTaggedItem(index: 'tsv', priority: 10)]       // 5.3+; repeatable (several indexes) since 7.3
final class TsvHandler implements HandlerInterface {}

#[AsTaggedItem(after: CsvHandler::class, before: XlsxHandler::class)]   // 8.2: ordering constraints
final class OdsHandler implements HandlerInterface {}
```

- **Ordering.** Priority is an integer, higher comes first, default 0. Default-priority and default-index *methods* are deprecated in 8.1 in favor of `#[AsTaggedItem]` ([changelog][cl-di-82]). 8.2 adds `before`/`after` constraints that place a service between services of a bundle you do not control. Targets that are not in the collection are ignored, so a constraint against an optional bundle keeps working; cyclic or priority-contradicting constraints fail compilation ([8.2 docs][doc-tags-82]).
- **Resource tags (7.3; attribute and config-file forms 7.4).** Tag classes that are *not* services (entities, DTOs): `Definition::addResourceTag()` (7.3), `#[AutoconfigureResourceTag]` and `resource_tags:` (7.4). Compiler passes read them with `findTaggedResourceIds()` and the classes stay out of the runtime container ([docs][doc-tags], [changelog][cl-di-82]). 8.2 FrameworkBundle tags `#[Entity]` classes with `doctrine.orm.entity`; DoctrineBundle 3.4's `auto_discover_entities` maps them with no explicit `mappings`, and is on by default when neither `mappings` nor `auto_mapping` is configured and Symfony 8.2 and doctrine/orm 3.6 are available ([changelog][cl-fw-82], [DoctrineBundle][doctrine-conf]). 8.2 adds `#[AutowireClassMap]` to inject such class maps ([changelog][cl-di-82]).
- **Compiler passes.** `CompilerPassInterface::process(ContainerBuilder)` is registered from `build()`. Phases: `TYPE_BEFORE_OPTIMIZATION` (default), `TYPE_OPTIMIZE`, `TYPE_BEFORE_REMOVING`, `TYPE_REMOVE`, `TYPE_AFTER_REMOVING`; integer priority within a phase ([docs][doc-passes], [PassConfig][src-passconfig]). Typical use: `findTaggedServiceIds('x')` followed by `addMethodCall()` on a registry definition, reading per-tag attributes. Cross-bundle collectors in core include event listeners (`RegisterListenersPass`), console commands, Twig extensions, Messenger handlers and Validator constraints.

### 4.5 Overriding and decorating

| Mechanism | Effect | Notes |
|---|---|---|
| Redefine the same id in app config | replaces the bundle definition; the original is gone | app definitions re-added after all `load()` calls ([source][src-merge]) |
| Retarget an alias | `Interface → my.service` changes what autowiring injects everywhere | [autowiring docs][doc-autowiring] |
| Decoration `decorates: X` / `#[AsDecorator(decorates: X)]` (6.1) | `X` becomes an alias of the decorator; the original stays reachable as `.inner` / `#[AutowireDecorated]` (6.3) | custom tags move to the decorator; built-in tags such as `kernel.reset` and `kernel.event_listener` stay ([docs][doc-decoration]) |
| `decoration_priority` | several decorators on one service; **higher priority sits closer to the original** | `new RateLimiting(new Logging(new Mailer()))` for priorities 1 and 5 |
| `decoration_on_invalid: exception / ignore / null` | behavior when `X` does not exist | `ignore` removes the decorator |
| Stacks (5.1) | an ordered list in which each frame wraps the next; defines a new service; stacks can embed stacks via `parent` | [blog][blog-stack] |
| Stack as decorator; `decorates_tag` / `#[AsTagDecorator]` (8.1) | decorate an existing service with a stack, or **every** service carrying a tag | [docs][doc-decoration], [changelog][cl-di-82] |
| `within` / `around`, `container.decoration_order` (8.2) | order decorators relative to each other instead of by integers | [changelog][cl-di-82] |
| Compiler pass | arbitrary edits to other bundles' definitions: remove, change class or arguments, add calls | "removing services created by other bundles" ([override docs][doc-override]) |
| Config precedence | app config > prepended config > bundle defaults | [docs][doc-prepend] |
| Resource override | `templates/bundles/<Bundle>/` plus `@!Bundle` to extend the original; app `translations/` per key; validation is additive only (use groups); form type extensions; Doctrine mapped superclasses; routes by not importing them | [override docs][doc-override]; details in [symfony-assets-and-performance.md](symfony-assets-and-performance.md) |

### 4.6 Events as runtime seams

- Kernel events: `kernel.request`, `kernel.controller`, `kernel.controller_arguments`, `kernel.view`, `kernel.response`, `kernel.finish_request`, `kernel.terminate`, `kernel.exception`. Console events: `console.command`, `console.signal`, `console.terminate`, `console.error`.
- Other families: security (login success or failure), Doctrine lifecycle, Messenger worker, Workflow, Form, Mailer `MessageEvent`.
- Listeners are tagged services (`kernel.event_listener` with `event`, `method`, `priority`; `kernel.event_subscriber`), usually via autoconfiguration. `RegisterListenersPass` registers each as `[ServiceClosureArgument(Reference($id)), $method]`, so **a listener is instantiated only when its event fires** ([source][src-listeners]). The dispatcher implements the PSR-14 interface.
- Bundles that know nothing of each other cooperate through events: a firewall listens on `kernel.request`, the profiler on `kernel.response`, API Platform's `use_symfony_listeners` mode hooks its state providers and processors into kernel events ([source][apip-ext]).

---

## 5. Real-world compositions

### 5.1 API Platform 5.0 (released 2026-09-16; 5.0.9 on 2026-11-20, [Packagist][pkg-apip])

- **Structure.** A monorepo published as separate packages ([tree][apip-src]). First stable releases on Packagist: `api-platform/metadata` v3.1.6 (2023-03-21), `api-platform/symfony` v3.2.1 (2023-10-18), `api-platform/laravel` v3.3.8 (2024-06-28). Package groups:
  - framework-agnostic core: `api-platform/metadata`, `state`, `serializer`, `jsonld`, `hydra`, `openapi`, `json-schema`, `validator`, `mcp`, ...;
  - **framework bridges**: `api-platform/symfony` (a `symfony-bundle` holding `ApiPlatformBundle`) and `api-platform/laravel`, whose service providers are registered through `extra.laravel.providers` ([composer.json][apip-laravel]);
  - **persistence bridges**: `api-platform/doctrine-orm`, `doctrine-odm`, `elasticsearch`; Eloquent support lives inside the Laravel package.
- **Contract.** The State component's `ProviderInterface` and `ProcessorInterface`. The bundle autoconfigures them to `api_platform.state_provider` / `api_platform.state_processor`; persistence packages and apps implement them ([source][apip-ext]).
- **What makes integration automatic** ([Configuration][apip-conf], [Extension][apip-ext]):
  - config sections default on or off by class presence: `doctrine` is `canBeDisabled` iff `DoctrineBundle` and `EntityManagerInterface` exist, likewise for MongoDB, GraphQL, Mercure, Messenger and Maker;
  - an enabled `doctrine` section without the `api-platform/doctrine-orm` package throws "Try running `composer require api-platform/doctrine-orm`";
  - the extension scans **every registered bundle** (`kernel.bundles_metadata`) for `ApiResource/`, `src/ApiResource/`, `config/api_resources*` and, when Doctrine is enabled, `Entity/`, so any bundle contributes API resources just by being registered;
  - `prepend()` configures FrameworkBundle and LexikJWTAuthenticationBundle (§4.1).

### 5.2 Sylius 2.3 (2.3.3, 2026-11-18)

- **Components vs bundles, one pair per domain.** `src/Sylius/Component/{Order, Payment, Product, Shipping, Core, ...}` are framework-agnostic models and services; `src/Sylius/Bundle/{OrderBundle, PaymentBundle, ..., CoreBundle, AdminBundle, ShopBundle, ApiBundle}` integrate them with Symfony ([tree][sylius-tree]).
- **Shared base: SyliusResourceBundle** (1.14.2, separate repository).
  - `AbstractResourceBundle::build()` registers Doctrine mapping passes for the bundle's `Model` namespace, only `if (class_exists(DoctrineOrmMappingsPass::class))` ([source][sylius-res-bundle]);
  - `AbstractResourceExtension::registerResources()` turns `resources:` config (model, interface, repository, factory, controller classes per resource) into services and metadata under `sylius.<name>` ([source][sylius-res-ext]).
  - Domain bundles extend both: `SyliusOrderBundle extends AbstractResourceBundle`, and `SyliusOrderExtension extends AbstractResourceExtension` and calls `registerResources('sylius', $driver, $config['resources'], ...)` ([bundle][sylius-order], [extension][sylius-order-ext]).
- **CoreBundle as the bridge between domains.** Core models (`Sylius\Component\Core\Model\Order`) connect order, payment, shipping, channel and customer. CoreBundle ships config that *replaces* the model classes of the domain bundles ([source][sylius-core-order-yml]):

```yaml
# @SyliusCoreBundle/Resources/config/app/sylius/sylius_order.yml
sylius_order:
    resources:
        order:
            classes:
                model: Sylius\Component\Core\Model\Order
                repository: Sylius\Bundle\CoreBundle\Doctrine\ORM\OrderRepository
```

  These files take effect through an app-level import, not through registration: the app's `config/packages/_sylius.yaml` imports `@SyliusCoreBundle/Resources/config/app/config.yml`, which pulls in `app/sylius/*.yml`. The app then swaps in its own entities the same way (`model: App\Entity\Addressing\Address`) ([Sylius-Standard][sylius-standard]). Precedence follows config merging (§2.1).
- **Extension points**: autoconfiguration attributes such as `#[AsOrderProcessor]` and `#[AsCartContext]`, mapped to tagged, prioritized services that compiler passes collect ([source][sylius-order-ext]).
- **Template extension: Twig Hooks** (0.14.3).
  - Templates declare `{% hook 'name' %}`; bundles, plugins and the app attach "hookables" in config with `template`/`component`, `priority` (higher renders earlier), `enabled` (evaluated statically at boot) and `condition`, an Expression Language expression evaluated at each render ([docs][twig-hooks]).
  - A hookable with the same name in the same hook replaces another. A hook given as a list (`['app.course.create', 'app.common.create']`) lets the specific name override the generic one ([docs][twig-hooks-override]).
- Plugins are bundles with Composer type `sylius-plugin`; Flex auto-registers them ([SymfonyBundle][flex-symfonybundle]).

### 5.3 Sonata Admin 4 (SonataAdminBundle 4.45.0, DoctrineORMAdminBundle 4.22.0)

- **Hub**: AdminBundle defines the admin machinery and its interfaces (`ModelManagerInterface`, form, list, show and datagrid builders).
- **Spokes**: persistence bundles implement those interfaces. DoctrineORMAdminBundle requires `sonata-project/admin-bundle` and `doctrine/orm`.
- **Mechanism: a service-id naming convention used as the contract.** An admin is a service tagged `sonata.admin` with `model_class` and `manager_type` attributes. `AddDependencyCallsCompilerPass` derives the default collaborators from `manager_type` ([source][sonata-pass]):

```php
'model_manager'   => sprintf('sonata.admin.manager.%s', $managerType),       // orm → sonata.admin.manager.orm
'form_contractor' => sprintf('sonata.admin.builder.%s_form', $managerType),
'list_builder'    => sprintf('sonata.admin.builder.%s_list', $managerType),
```

  DoctrineORMAdminBundle defines exactly those ids (`sonata.admin.manager.orm`, `sonata.admin.builder.orm_form`, ...) ([source][sonata-orm]). A per-admin tag attribute or global `default_admin_services` config overrides each one.

### 5.4 Shopware 6.7 (6.7.16.2, 2026-11-24)

- **Plugins are bundles**: `Plugin extends Shopware\Core\Framework\Bundle extends Symfony Bundle` ([Plugin][sw-plugin], [Bundle][sw-bundle]). The Composer type is `shopware-platform-plugin`, and `extra.shopware-plugin-class` names the class ([PluginFinder][sw-pluginfinder]).
- **Registry with a database layer.**
  - `Kernel::registerBundles()` yields each `bundles.php` entry followed by its `getAdditionalBundles()`, then the active plugins' bundles from a plugin loader ([Kernel][sw-kernel], [KernelPluginLoader][sw-kpl]).
  - `DbalKernelPluginLoader` reads the `plugin` table, treats rows with `active = 1 AND installed_at IS NOT NULL` as active, and orders plugins by `installed_at` ([source][sw-dbal-loader]); `ComposerPluginLoader` uses the installed Composer packages instead ([source][sw-composer-loader]).
- **Lifecycle.** `install`, `postInstall`, `update`, `postUpdate`, `activate`, `deactivate` and `uninstall` hooks (migrations included) ([Plugin][sw-plugin]). Activation and deactivation rebuild the container with the new plugin set; a plugin can skip that rebuild for CLI calls by overriding `rebuildContainer()` ([PluginLifecycleService][sw-lifecycle]).
- **Dependencies.** Declared as Composer `require` between plugins. `RequirementsValidator` blocks install or activation on missing, conflicting or mismatched requirements, and `resolveActiveDependants()` finds active plugins that depend on one being deactivated ([source][sw-requirements]).
- **Bundle conventions.** `Resources/config/services.*` is auto-loaded (XML deprecated for 6.8), plus routes and migration paths ([Bundle][sw-bundle]).
- **Template inheritance across plugins.** `{% sw_extends '@Storefront/storefront/...' %}` ([docs][sw-docs-templates]). `TemplateFinder` searches a namespace hierarchy and, when resolving the parent of a template, *starts after the requesting bundle*, so plugin A's override extends plugin B's override, which extends the core template ([TemplateFinder][sw-finder]).
  - The hierarchy is built from bundles that have `Resources/views`, sorted by `getTemplatePriority()` (lower value wins; equal values put later-registered bundles first, so a plugin installed later wraps one installed earlier), plus active apps' `template_load_priority` ([BundleHierarchyBuilder][sw-hierarchy]; source reading, not run).
  - Themes reorder it with `theme.json` `views`, e.g. `["@Storefront", "@Plugins", "@MyTheme"]` ([docs][sw-docs-theme]).

### 5.5 Drupal 11.4 (11.4.13, 2026-11-18)

- **Modules are not Symfony bundles.** Drupal uses the Symfony DI component with its own kernel ([DrupalKernel][drupal-kernel]):
  - enabled modules come from `core.extension` config;
  - for each module the kernel loads `<module>.services.yml` and, if present, a `Drupal\<module>\<Module>ServiceProvider` class. `ServiceProviderInterface::register()` adds services; `ServiceModifierInterface::alter()` edits *any* definition, which plays the role of a compiler pass;
  - the compiled container is dumped as a PHP array (`OptimizedPhpArrayDumper`) and cached.
- **Dependencies**: `.info.yml` lists `dependencies: [drupal:text]` ([node.info.yml][drupal-node-info]). `ModuleInstaller::install($modules, $enable_dependencies = TRUE)` installs them, then updates the kernel, which rebuilds the container ([source][drupal-installer]). Modules are installed and uninstalled while the site runs (admin UI or CLI), and each change rebuilds the container.
- **Extension points**:
  - plugin managers discover classes in `Plugin/<Type>` sub-namespaces of enabled modules via PHP attributes (e.g. `#[Block(id: ...)]`) ([DefaultPluginManager][drupal-pluginmgr]);
  - hooks became object-oriented in 11.1: classes in `Drupal\<module>\Hook` with `#[Hook('...')]` are collected by `HookCollectorPass` into autowired services. Ordering (`order:`, `#[ReorderHook]`) and removal (`#[RemoveHook]`) of other modules' implementations came later (both attributes in 11.2) ([HookCollectorPass][drupal-hookpass], [change record][drupal-hook-cr]).

### 5.6 Symfony UX 3.x (StimulusBundle and UX packages 3.8, 2026-11-22)

- **A UX package is a bundle plus front-end code.** Its `assets/package.json` carries a `symfony` section listing Stimulus controllers (`enabled`, `fetch: eager|lazy`, `autoimport`) and `importmap` dependencies ([ux-turbo package.json][ux-turbo-pkg]).
- **Install-time sync.** For packages with the `symfony-ux` keyword, Flex's `PackageJsonSynchronizer` merges those defaults into the app's `assets/controllers.json` and keeps choices the user has already made. With AssetMapper it also runs `importmap:require`, or `importmap:remove` on uninstall ([source][flex-pkgjson]).
- **Runtime.** StimulusBundle builds `@symfony/stimulus-bundle` from `controllers.json` plus `assets/controllers/` ([docs][ux-stimulus]). The registry is `controllers.json`, owned by the app; disabling a package's controller is `"enabled": false` there.

### 5.7 Summary

| Project | Hub / shared base | Spokes | Mechanism that makes it automatic | Override path |
|---|---|---|---|---|
| Symfony core | FrameworkBundle (8.2: per-component bundles) | components, transport packages | installed ⇒ config enabled ⇒ services loaded; known-factory lists + `willBeAvailable` | app config, decoration |
| API Platform | metadata/state core + `api-platform/symfony` | doctrine-orm/odm, elasticsearch, laravel | class-presence defaults, bundle directory scan, state provider tags, `prepend` | own providers/processors, decoration |
| Sylius | SyliusResourceBundle + CoreBundle | domain bundles, plugins | resource config → services and mappings; Core rewires model classes | `resources.*.classes`, Twig Hooks |
| Sonata | AdminBundle | ORM / MongoDB admin bundles | `manager_type` → conventional service ids | tag attributes, `default_admin_services` |
| Shopware | Core + Storefront | plugins (bundles), apps | DB-backed plugin registry, lifecycle, container rebuild | `sw_extends` chain, template priority, theme `views` |
| Drupal | core | modules | `core.extension` list, `*.services.yml`, ServiceProviders, attribute discovery | `alter()`, hook ordering, plugin alter hooks |
| Symfony UX | StimulusBundle | UX packages | Flex syncs `controllers.json` / importmap | edit `controllers.json`, own controllers |

---

## 6. The Symfony DI container in detail

### 6.1 Model

Three stages: build mutable `Definition`s, compile them through ordered passes (47 built in on the 8.1 branch, merge pass included, plus those bundles add), and dump optimized PHP that the runtime container includes ([PassConfig][src-passconfig], [docs][doc-passes]).

| Definition field | Meaning |
|---|---|
| id | string; app services use the class FQCN by convention, bundles `alias.name` |
| class, arguments | positional or named; arguments are references, parameters, inline definitions, iterators, locators or closures |
| reference invalid-behavior | exception (default), null, ignore, runtime exception, ignore-uninitialized |
| calls, properties | setter and property injection; `#[Required]` methods (ordered by priority in 8.2) |
| factory, configurator | static or service factory; `constructor:` option (6.3); `#[Autoconfigure(factory:)]` (8.2) |
| shared | `true` (default): one instance per container; `false`: a new instance per injection or `get()` ([docs][doc-advdef]) |
| public / private | private services cannot be fetched by id at runtime and are inlined or removed |
| lazy | inject a lazy object instead of the instance (§6.3) |
| synthetic | instance supplied at runtime, e.g. `kernel` |
| abstract / parent | template definitions (`ChildDefinition`) |
| autowire, autoconfigure, bind | per-definition flags; `bind` supplies arguments by name or type |
| tags, resource tags | §4.4 |
| decorated service | §4.5 |
| errors | recorded problems, e.g. autowiring failures, that throw only if the service survives (§6.5) |

### 6.2 Identity and autowiring

- Autowiring is a lookup: "looks for a service whose id exactly matches the type-hint". If none exists, a clear exception is thrown. Aliases connect interfaces to ids ([docs][doc-autowiring]).
- An interface implemented by a single class discovered through resource loading gets an automatic alias ([docs][doc-autowiring]).
- Several implementations of one interface: one *default* alias plus **named autowiring aliases** (`Type $argumentName`), selected with `#[Target]` (5.3). 8.1 deprecates named aliases used without `#[Target]` ([changelog][cl-di-82]).
- `#[Autowire(service: ..., param: ..., env: ..., expression: ..., lazy: ...)]` for explicit injection; `#[AutowireCallable]` and `#[AutowireServiceClosure]` (6.3), `#[AutowireInline]` (7.1).
- "Thanks to Symfony's compiled container, there is no runtime overhead for using autowiring": resolution happens at compile time ([docs][doc-autowiring]).

### 6.3 Lifetimes and laziness

- No scopes. "The concept of scopes" (including the old `request` scope) was deprecated in 2.8 and removed with the other 2.x deprecations in 3.0 ([DI changelog][cl-di-82]); per-request state lives in services such as `RequestStack` and is cleared by reset (§6.6).
- Ways to defer instantiation ([lazy docs][doc-lazy], [locators][doc-locators], [changelog][cl-di-82]):

| Mechanism | Injected value | Instantiated when | Since |
|---|---|---|---|
| `lazy: true`, `#[Lazy]` | ghost object or proxy with the class's signature; native PHP 8.4 lazy objects | first access | ghosts 6.2, native 7.3 |
| `lazy_proxy` per argument (`!lazy_proxy`, `@~`) | proxy for one injection only | first access | 8.2 |
| service closure (`!service_closure`, `@>`, `#[AutowireServiceClosure]`) | `Closure` returning the service | call | 6.3 attribute |
| `#[AutowireCallable]`, `#[AutowireMethodOf]` | callable bound to a service method | call (lazy by default in 8.2) | 6.3 / 7.1 |
| service locator / subscriber (`ServiceSubscriberInterface`, `#[SubscribedService]`) | PSR-11 container limited to the declared services | `get()` | 3.3+ |
| tagged iterator | rewindable generator | iteration | 3.4+ |
| event listener registration | service closure | event dispatch | — |

### 6.4 Parameters and environment variables

- **Parameters** (`%name%`) are compile-time values. Build parameters whose name starts with `.` are removed after compilation (6.3); `parameterCannotBeEmpty()` (7.2) ([changelog][cl-di-82]).
- **Env vars** (`%env(PROCESSOR:NAME)%`):
  - at compile time they are opaque placeholders; values are resolved at runtime when the consuming service is built, "only once per request", with no cache clear needed ([docs][doc-config]);
  - 21 built-in processors: `base64 bool not const csv file float int json key url query_string resolve default string trim require enum shuffle defined urlencode` ([source][src-envproc]); custom processors and loaders (e.g. the secrets vault) are autoconfigured services ([ServicesBundle][src-servicesbundle]);
  - consequence for bundle authors: no `validate()` or `beforeNormalization()` logic that inspects values, and no inspection in `load()`. "Wire the value into the container, don't inspect it"; parse at runtime in a factory, as DoctrineBundle's `ConnectionFactory` does for `DATABASE_URL` ([docs][doc-config]).
  - 8.2: config nodes marked `resolvesAtCompileTime()` receive real values during compilation, and `debug:container --env-vars` shows which variables are inlined ([changelog][cl-di-82], [FW changelog][cl-fw-82]).

### 6.5 What fails at compile time and what fails at runtime

| Problem | Detected | Mechanism |
|---|---|---|
| Config for an unregistered extension | compile | `UndefinedExtensionHandler` ([source][src-undef]) |
| Invalid config value or type | compile, unless the value is an env placeholder | Config component tree |
| Missing parameter | compile | `ParameterNotFoundException` |
| Hard reference to a missing service | compile | `CheckExceptionOnInvalidReferenceBehaviorPass` ([PassConfig][src-passconfig]) |
| Autowiring failure | **compile** if the service survives and any reference to it is a hard one, or it survives with no references at all (e.g. a public service); **runtime** (on `get`) if every reference to it is a runtime one such as locators and closures; **never** if the service is unused and removed | `AutowirePass(false)` records definition errors; `DefinitionErrorExceptionPass` throws only for errors not reserved for runtime ([source][src-deferr]) |
| Circular constructor dependencies | compile | `CheckCircularReferencesPass`; cycles through method calls "will only be detected at run-time" ([source][src-circ]) |
| Argument type mismatches, alias/interface mismatch | not by default; `lint:container` | `CheckTypeDeclarationsPass`, `CheckAliasValidityPass` ([source][src-lint]) |
| Decorating a missing service | compile, unless `decoration_on_invalid` is `ignore` or `null` | [docs][doc-decoration] |
| Contradictory or cyclic `before`/`after` | compile (8.2) | [8.2 docs][doc-tags-82] |
| Missing or ill-typed env var | runtime, when the consumer is built | env processors |

### 6.6 Dumping and long-running processes

- `PhpDumper` writes the per-env container as one file per service factory (`as_files`), plus preload lists, and records resources for freshness checks in debug mode ([KernelTrait][src-kerneltrait]). Costs and caching: [symfony-assets-and-performance.md](symfony-assets-and-performance.md).
- **Reset.** Services tagged `kernel.reset` (autoconfigured from `ResetInterface`) go into `services_resetter` as an iterator of `IGNORE_ON_UNINITIALIZED_REFERENCE` references, so only services that were actually instantiated are reset ([ResettableServicePass][src-resettable], [ServicesResetter][src-resetter]).
  - HttpKernel calls the resetter on each main request after the first ([docs][doc-dictags], [Kernel][src-httpkernel-kernel]); the Messenger worker resets after each message unless `--no-reset` is given (8.1 also accepts `--no-reset=N` to reset every N messages).
  - 8.1 also resets non-shared services; 8.2 adds `on_shutdown` and `Container::reset($shutdown)` ([changelog][cl-di-82]).

---

## 7. Spring Boot comparison

Spring Boot 4.2.0 (2026-11-19; 4.0.0 was 2025-11-20, [Maven Central][maven-boot]) is a close non-PHP analog of "registered, therefore working" and of conditional bridges.

- **Registration.** No registry file: a jar on the classpath with a `META-INF/spring/org.springframework.boot.autoconfigure.AutoConfiguration.imports` file *is* registered. "Auto-configurations must be loaded *only* by being named in the imports file" ([docs][spring-autoconf-dev]).
- **Conditions.** `@ConditionalOnClass`, `@ConditionalOnMissingClass`, `@ConditionalOnBean`, `@ConditionalOnMissingBean`, `@ConditionalOnProperty`, `@ConditionalOnBooleanProperty`, `@ConditionalOnResource`, `@ConditionalOnWebApplication`, `@ConditionalOnExpression`. Bean conditions "are evaluated based on what has been processed so far"; Spring therefore recommends them only on auto-configuration classes, which load after user definitions ([docs][spring-autoconf-dev]).
- **Back-off.** "Auto-configuration is non-invasive": with a user-defined `DataSource` bean, "the default embedded database support backs away". Exclusion works through `exclude`, `excludeName` or `spring.autoconfigure.exclude`; `--debug` prints a conditions report ([docs][spring-autoconf-use]).
- **Starters.** `acme-spring-boot` (auto-configuration plus API) and `acme-spring-boot-starter` (dependency bundle) ([docs][spring-autoconf-dev]). Spring Boot 4.0 split the monolithic `spring-boot-autoconfigure` jar into per-technology modules ([blog][spring-modular]), the same direction as Symfony 8.2's per-component bundles.
- **Evaluation time.** Conditions are evaluated at each application start. In AOT mode "the classpath is fixed and fully defined at build time" and "the beans defined in your application cannot change at runtime" ([docs][spring-aot]).

| Symfony | Spring Boot |
|---|---|
| bundle registered in `bundles.php` (+ `#[RequiredBundle]`) | jar on the classpath + `AutoConfiguration.imports` entry |
| Flex recipe + pack | starter (dependencies only; no generated files) |
| `willBeAvailable` / `class_exists` default enabling | `@ConditionalOnClass` |
| compiler pass `has()` checks, `container.remove_if_missing` | `@ConditionalOnBean` |
| app definition with the same id or alias wins | `@ConditionalOnMissingBean` back-off |
| `framework.x.enabled: false`, removing a bundle | `spring.autoconfigure.exclude`, `exclude=` |
| bundle order, pass priority, 8.2 `before`/`after` | `@AutoConfiguration(before/after)`, `@AutoConfigureOrder` |
| compiler pass (edits definitions) | `BeanFactoryPostProcessor` (edits bean definitions before instantiation) ([docs][spring-ext]) |
| decoration (wraps at definition level) | `BeanPostProcessor` (wraps instances after creation) ([docs][spring-ext]) |
| tagged iterator / locator, priorities | `List<T>` / `ObjectProvider<T>` injection, `@Order` |
| default and named autowiring aliases, `#[Target]` | `@Primary`, `@Qualifier` |
| `when@env`, `#[When]` | `@Profile` |
| compiled, cached container per env | runtime evaluation per start; optional AOT |

---

## 8. Concept catalog

"Bound at" names when the decision is fixed: **install** (Composer/Flex), **compile** (container build), **boot** (kernel start), **runtime** (per request or message).

| # | Concept | Definition | Symfony mechanism | Bound at |
|---|---|---|---|---|
| 1 | Component | reusable library with no knowledge of the framework or the container | `symfony/<component>` packages, used standalone by Laravel, Drupal, Composer | — |
| 2 | Bundle | unit that wires a feature into an app: DI definitions, config schema, compiler passes, resources | `BundleInterface`, `AbstractBundle` (6.1; DI-level 8.1) | compile |
| 3 | Registry | explicit, editable list of enabled bundles | `config/bundles.php`; Shopware `plugin` table; Drupal `core.extension` | install / boot |
| 4 | Environment activation | enable bundles, config or services per environment | env keys in `bundles.php`, `packages/<env>/`, `when@env`, `#[When]`/`#[WhenNot]`, per-env container | compile |
| 5 | Bundle dependency | a bundle declares bundles it needs; resolved recursively, deduplicated, ordered before it | `#[RequiredBundle]` (8.1); Shopware Composer `require` + `RequirementsValidator`; Drupal `.info.yml` dependencies | boot (cached) |
| 6 | Registration ⇒ activation | registering a bundle runs its extension with default config, without any config file | implicit empty extension config (`MergeExtensionConfigurationPass`) | compile |
| 7 | Install-time recipe | automated, reversible project edits when a package is added: registry entry, config, env, routes, files | Flex configurators, `symfony.lock`, unconfigure on remove, `recipes:update` (3-way) | install |
| 8 | Alias / pack | install by short name; metapackage that expands into its dependencies | recipe `aliases`, `symfony/*-pack` + unpack | install |
| 9 | Config tree | typed, validated, mergeable per-bundle schema with defaults | `configure(DefinitionConfigurator)`, Config component; JSON schema for YAML (8.2) | compile |
| 10 | Config prepend | a bundle injects config into another bundle below app precedence; first registered wins among prependers | `prependExtension()`, `prependExtensionConfig()`, `extension(..., prepend: true)` | compile |
| 11 | Config forwarding | one bundle's config key is owned by another bundle | `NodeDefinition::aliasOf()`; `framework.<key>` → component bundle (8.2) | compile |
| 12 | Presence-conditional wiring | features default on or off by package or class presence | `willBeAvailable`, `class_exists`, `canBeEnabled`/`canBeDisabled`, `FullStack` marker | compile |
| 13 | Coexistence bridge | services that exist only when two other things both exist | compiler pass `has()` checks (TwigBundle `ExtensionPass`), `container.remove_if_missing` (8.2), `ignore`/`null` references, `decoration_on_invalid` | compile |
| 14 | Bridge package | code depending on two libraries, activated by a host bundle when both are installed | `symfony/twig-bridge`, `doctrine-bridge`, `monolog-bridge`; `conflict` constraints instead of hard requires | install + compile |
| 15 | Hub with known adapters | hub lists adapter classes; installing an adapter package activates it; runtime selection by key | mailer/notifier/messenger transport factories + tagged iterator + DSN scheme | compile + runtime |
| 16 | Contract | interface-only package decoupling consumers from implementations | `symfony/*-contracts`, PSRs, Composer `provide: *-implementation`, autowiring aliases | install + compile |
| 17 | Type-based identity | dependencies resolved by type through aliases; several implementations disambiguated by name | id = FQCN, aliases, named aliases + `#[Target]`, `#[AsAlias]` | compile |
| 18 | Tag | label with attributes marking a service's role | `tags:`, `Definition::addTag()` | compile |
| 19 | Autoconfiguration rule | the extension point owner maps interface or attribute → tags, calls, flags for all matching classes | `registerForAutoconfiguration()`, `registerAttributeForAutoconfiguration()`, `#[AutoconfigureTag]`, `_instanceof` | compile |
| 20 | Collection injection | inject all contributors of a tag, ordered or keyed, eager or lazy | `#[AutowireIterator]`, `#[AutowireLocator]`, `#[AsTaggedItem]` (priority, index, 8.2 `before`/`after`), `#[AutowireClassMap]` (8.2) | compile (order) + runtime (instantiation) |
| 21 | Class discovery without instantiation | find classes (entities, DTOs) by marker for compile-time metadata | resource tags (7.3), `findTaggedResourceIds()`; Drupal attribute plugin discovery | compile |
| 22 | Compiler pass | whole-graph transformation over definitions, in ordered phases | `CompilerPassInterface` via `build()`, `PassConfig` phases and priorities; Drupal `alter()` | compile |
| 23 | Replacement | swap a service by redefining its id; the app beats bundles, later bundles beat earlier ones | merge order in `MergeExtensionConfigurationPass` | compile |
| 24 | Alias retarget | point an interface alias at another implementation | `services: Interface: '@impl'` | compile |
| 25 | Decoration | wrap a service, keeping access to the inner one; ordered stacks; decorate every tagged service | `decorates`, `#[AsDecorator]`, priorities, stacks (5.1), `decorates_tag`/`#[AsTagDecorator]` (8.1), `within`/`around` (8.2) | compile |
| 26 | Model substitution | replace entity or model classes owned by another bundle | Sylius `resources.*.classes.model`, Doctrine `resolve_target_entities`, mapped superclasses | compile |
| 27 | Naming convention as contract | hub derives collaborator service ids from a key; spokes provide those ids | Sonata `manager_type` → `sonata.admin.manager.<type>` | compile |
| 28 | Event seam | runtime extension through dispatched events with priorities and lazy listeners | EventDispatcher (PSR-14), kernel/console/domain events, `RegisterListenersPass` closures | runtime |
| 29 | Resource namespace + override | bundle resources addressed by namespace; app-level directory takes precedence | `@Bundle/...`, `templates/bundles/<B>/`, `@!B`, translation priority by bundle order ([sibling doc](symfony-assets-and-performance.md)) | compile / runtime |
| 30 | Resource inheritance chain | each override extends the next one in an ordered hierarchy, not just the original | Shopware `sw_extends` + `TemplateFinder` + `getTemplatePriority()`/theme `views` | runtime (cached) |
| 31 | Named slot / hook | resource declares named slots; contributors attach prioritized, replaceable, disableable fragments | Sylius Twig Hooks (`{% hook %}`, hookables) | boot (config) + runtime |
| 32 | Front-end asset registry | install-time merge of package-declared client controllers into an app-owned registry | `assets/package.json` `symfony.controllers` → `controllers.json` (Flex), StimulusBundle | install + runtime |
| 33 | Lifetimes | one instance per container, or a new one per injection; no request scope | `shared`, synthetic services, `RequestStack` | compile |
| 34 | Deferred instantiation | inject a handle that creates the dependency on first use | lazy objects (native 8.4), service closures, locators, iterators, lazy listeners | runtime |
| 35 | Runtime parameters | values resolved after compilation, typed by processors, never inspected at build | `%env(int:FOO)%`, `EnvVarProcessorInterface`, env var loaders; opt-in compile-time resolution (8.2) | runtime |
| 36 | Compile-time validation | graph checked once (missing refs, cycles, config) before any request; errors in lazily reachable services deferred | validation passes, `DefinitionErrorExceptionPass`, `lint:container` | compile (+ runtime remainder) |
| 37 | Compiled artifact | resolved graph emitted as code and cached per environment | `PhpDumper`, container class per env+debug, preload | compile |
| 38 | State reset | clear per-request state of instantiated services in long-running processes | `kernel.reset`, `ResetInterface`, `services_resetter` | runtime |
| 39 | Plugin lifecycle | install/activate/deactivate/uninstall hooks with data migrations; container rebuilt on change | Shopware `Plugin` lifecycle; Drupal `ModuleInstaller` | runtime (admin) + compile |
| 40 | App is not a bundle | application code is wired by conventions (resource loading, autowiring, autoconfiguration), not packaged as a feature | `App\` + `services.yaml` `_defaults`; kernel as extension and compiler pass | compile |
| 41 | Convention scan of registered bundles | hub bundles look into every registered bundle's directory for conventional content (templates, entities, API resources) | `kernel.bundles`, `kernel.bundles_metadata`; TwigBundle paths, DoctrineBundle `auto_mapping`, API Platform resource scan | compile |
| 42 | Introspection | the resolved graph, config tree and listeners can be queried and explained | `debug:container`, `debug:autowiring`, `debug:config`, `config:dump-reference`, `debug:event-dispatcher`, `debug:autoconfiguration` (8.2), compiler log (all environments in 8.2) | compile output |

---

## Sources

Symfony documentation (8.1 unless noted): [bundles][doc-bundles], [bundle configuration][doc-bundle-config], [bundle extension][doc-bundle-ext], [prepend][doc-prepend], [bundle best practices][doc-bundle-bp], [override][doc-override], [no app bundles][doc-bp-nobundle], [HTTP-less kernel][doc-httpless], [configuration][doc-config], [env var processors][doc-envproc], [Flex and packs][doc-setup-flex], [recipe updates][doc-upgrade-minor], [service container][doc-svc], [autowiring][doc-autowiring], [tags][doc-tags], [tags 8.2][doc-tags-82], [compiler passes][doc-passes], [decoration][doc-decoration], [lazy services][doc-lazy], [locators][doc-locators], [advanced definitions][doc-advdef], [kernel.reset][doc-dictags], [translation locations][doc-translation], [PSR-7 bridge][doc-psr7]; [releases][releases], [releases.json][releases-json]; blog: [stack decorators][blog-stack], [recipes:update][blog-recipes-update]; [Fabien Potencier, 2017][fabpot-2017].

Symfony source: [KernelTrait][src-kerneltrait], [AbstractKernel][src-abstractkernel], [AbstractBundle][src-abstractbundle], [BundleInterface][src-bundleiface], [RequiredBundle][src-requiredbundle], [ServicesBundle][src-servicesbundle], [MergeExtensionConfigurationPass][src-merge] ([7.4][src-merge-74]), [ContainerBuilder][src-cb], [PassConfig][src-passconfig], [DefinitionErrorExceptionPass][src-deferr], [CheckCircularReferencesPass][src-circ], [ContainerLintCommand][src-lint], [UndefinedExtensionHandler][src-undef], [EnvVarProcessor][src-envproc], [ServicesResetter][src-resetter], [ResettableServicePass][src-resettable], [HttpKernel Kernel][src-httpkernel-kernel], [MicroKernelTrait][src-microkernel], [FrameworkBundle Configuration][src-fwconf], [FrameworkExtension][src-fwext], [FullStack][src-fullstack], [TwigExtension][src-twigext], [Twig ExtensionPass][src-twigpass], [TwigBundle Configuration][src-twigconf], [RegisterListenersPass][src-listeners], [Contracts README][src-contracts], [Contracts tree][src-contracts-tree], [MessageCatalogue][src-msgcatalogue], [Bridge tree][src-bridges], [component tree][src-tree]; 8.2.0-RC1: [FrameworkBundle][src-fwbundle-82], [Configuration][src-fwconf-82], [MailerBundle][src-mailerbundle-82], [mailer_transports.php][src-mailertransports-82], [RemoveMissingDependenciesPass][src-removemissing-82], [KernelTrait][src-kerneltrait-82], [PassConfig][src-passconfig-82], [DI CHANGELOG][cl-di-82], [FrameworkBundle CHANGELOG][cl-fw-82]; [HttpKernel CHANGELOG][cl-httpkernel], [UPGRADE-4.0][upgrade-40], [symfony-standard 3.4 AppKernel][se-34].

Flex and recipes: [Flex v2.12.0][flex], [Configurator][flex-configurator], [BundlesConfigurator][flex-bundles], [CopyFromRecipeConfigurator][flex-copy], [Options][flex-options], [Flex.php][flex-main], [SymfonyBundle][flex-symfonybundle], [Downloader][flex-downloader], [RecipePatcher][flex-patcher], [PackageJsonSynchronizer][flex-pkgjson]; [recipes README][recipes-readme], [doctrine-bundle recipe 3.1][recipe-doctrine], [mailer recipe 8.2][recipe-mailer], [mailer recipe config][recipe-mailer-config], [psr7-pack recipe config][recipe-psr7-pack], [official index][recipes-index], [contrib index][recipes-contrib-index].

Ecosystem: [laravel/framework][pkg-laravel], [drupal/core][pkg-drupal], [composer/composer][pkg-composer], [Laravel package discovery][laravel-discovery]; API Platform [Extension][apip-ext], [Configuration][apip-conf], [src tree][apip-src], [Laravel composer.json][apip-laravel], [Packagist][pkg-apip]; Sylius [tree][sylius-tree], [OrderBundle][sylius-order], [OrderExtension][sylius-order-ext], [CoreExtension][sylius-core-ext], [Core sylius_order.yml][sylius-core-order-yml], [Sylius-Standard _sylius.yaml][sylius-standard], [symfony.lock][sylius-lock], [AbstractResourceBundle][sylius-res-bundle], [AbstractResourceExtension][sylius-res-ext], [SyliusResourceExtension][sylius-res-prepend], [Twig Hooks][twig-hooks], [overriding hookables][twig-hooks-override]; Sonata [AddDependencyCallsCompilerPass][sonata-pass], [doctrine_orm.php][sonata-orm]; Shopware [Plugin][sw-plugin], [Bundle][sw-bundle], [Kernel][sw-kernel], [KernelPluginLoader][sw-kpl], [DbalKernelPluginLoader][sw-dbal-loader], [ComposerPluginLoader][sw-composer-loader], [PluginLifecycleService][sw-lifecycle], [RequirementsValidator][sw-requirements], [BundleHierarchyBuilder][sw-hierarchy], [TemplateFinder][sw-finder], [PluginFinder][sw-pluginfinder], [theme inheritance][sw-docs-theme], [customize templates][sw-docs-templates]; Drupal [DrupalKernel][drupal-kernel], [ModuleInstaller][drupal-installer], [node.info.yml][drupal-node-info], [HookCollectorPass][drupal-hookpass], [OOP hooks change record][drupal-hook-cr], [DefaultPluginManager][drupal-pluginmgr]; Symfony UX [StimulusBundle][ux-stimulus], [ux-turbo package.json][ux-turbo-pkg]; DoctrineBundle [DoctrineExtension][doctrine-ext], [Configuration][doctrine-conf]; Spring [developing auto-configuration][spring-autoconf-dev], [using auto-configuration][spring-autoconf-use], [AOT][spring-aot], [modularization blog][spring-modular], [container extension points][spring-ext], [Maven metadata][maven-boot].

[releases]: https://symfony.com/releases
[releases-json]: https://symfony.com/releases.json
[doc-bundles]: https://symfony.com/doc/8.1/bundles.html
[doc-bundle-config]: https://symfony.com/doc/8.1/bundles/configuration.html
[doc-bundle-ext]: https://symfony.com/doc/8.1/bundles/extension.html
[doc-prepend]: https://symfony.com/doc/8.1/bundles/prepend_extension.html
[doc-bundle-bp]: https://symfony.com/doc/8.1/bundles/best_practices.html
[doc-override]: https://symfony.com/doc/8.1/bundles/override.html
[doc-bp-nobundle]: https://symfony.com/doc/8.1/best_practices.html#don-t-create-any-bundle-to-organize-your-application-logic
[doc-httpless]: https://symfony.com/doc/8.1/configuration/front_controllers_and_kernel.html#building-http-less-applications
[doc-config]: https://symfony.com/doc/8.1/configuration.html
[doc-envproc]: https://symfony.com/doc/8.1/configuration/env_var_processors.html
[doc-setup-flex]: https://symfony.com/doc/8.1/setup.html#symfony-flex
[doc-upgrade-minor]: https://symfony.com/doc/8.1/setup/upgrade_minor.html
[doc-svc]: https://symfony.com/doc/8.1/service_container.html
[doc-autowiring]: https://symfony.com/doc/8.1/service_container/autowiring.html
[doc-tags]: https://symfony.com/doc/8.1/service_container/tags.html
[doc-tags-82]: https://symfony.com/doc/8.2/service_container/tags.html
[doc-passes]: https://symfony.com/doc/8.1/service_container/compiler_passes.html
[doc-decoration]: https://symfony.com/doc/8.1/service_container/decoration.html
[doc-lazy]: https://symfony.com/doc/8.1/service_container/lazy_services.html
[doc-locators]: https://symfony.com/doc/8.1/service_container/subscribers_locators.html
[doc-advdef]: https://symfony.com/doc/8.1/service_container/advanced_definitions.html
[doc-dictags]: https://symfony.com/doc/8.1/reference/dic_tags.html#kernel-reset
[doc-translation]: https://symfony.com/doc/8.1/translation.html#translation-resource-file-names-and-locations
[doc-psr7]: https://symfony.com/doc/8.1/components/psr7.html
[blog-stack]: https://symfony.com/blog/new-in-symfony-5-1-stack-decorators
[blog-recipes-update]: https://symfony.com/blog/fast-smart-flex-recipe-upgrades-with-recipes-update
[fabpot-2017]: https://fabien.potencier.org/symfony4-monolith-vs-micro.html
[src-tree]: https://github.com/symfony/symfony/tree/8.1/src/Symfony/Component
[src-kerneltrait]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/KernelTrait.php
[src-abstractkernel]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/AbstractKernel.php
[src-abstractbundle]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/AbstractBundle.php
[src-bundleiface]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/BundleInterface.php
[src-requiredbundle]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/RequiredBundle.php
[src-servicesbundle]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/ServicesBundle.php
[src-merge]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/MergeExtensionConfigurationPass.php
[src-merge-74]: https://github.com/symfony/symfony/blob/7.4/src/Symfony/Component/HttpKernel/DependencyInjection/MergeExtensionConfigurationPass.php
[src-cb]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/ContainerBuilder.php
[src-passconfig]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/PassConfig.php
[src-deferr]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/DefinitionErrorExceptionPass.php
[src-circ]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/CheckCircularReferencesPass.php
[src-lint]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/Command/ContainerLintCommand.php
[src-undef]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Loader/UndefinedExtensionHandler.php
[src-envproc]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/EnvVarProcessor.php
[src-resetter]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/ServicesResetter.php
[src-resettable]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/ResettableServicePass.php
[src-httpkernel-kernel]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/HttpKernel/Kernel.php
[src-microkernel]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/Kernel/MicroKernelTrait.php
[src-fwconf]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/Configuration.php
[src-fwext]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/FrameworkExtension.php
[src-fullstack]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FullStack.php
[src-twigext]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/TwigBundle/DependencyInjection/TwigExtension.php
[src-twigpass]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/TwigBundle/DependencyInjection/Compiler/ExtensionPass.php
[src-twigconf]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/TwigBundle/DependencyInjection/Configuration.php
[src-listeners]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/EventDispatcher/DependencyInjection/RegisterListenersPass.php
[src-contracts]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Contracts/README.md
[src-contracts-tree]: https://github.com/symfony/symfony/tree/8.1/src/Symfony/Contracts
[src-msgcatalogue]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Translation/MessageCatalogue.php
[src-bridges]: https://github.com/symfony/symfony/tree/8.1/src/Symfony/Bridge
[src-fwbundle-82]: https://github.com/symfony/symfony/blob/v8.2.0-RC1/src/Symfony/Bundle/FrameworkBundle/FrameworkBundle.php
[src-fwconf-82]: https://github.com/symfony/symfony/blob/v8.2.0-RC1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/Configuration.php
[src-mailerbundle-82]: https://github.com/symfony/symfony/blob/v8.2.0-RC1/src/Symfony/Component/Mailer/MailerBundle.php
[src-mailertransports-82]: https://github.com/symfony/symfony/blob/v8.2.0-RC1/src/Symfony/Component/Mailer/Resources/config/mailer_transports.php
[src-removemissing-82]: https://github.com/symfony/symfony/blob/v8.2.0-RC1/src/Symfony/Component/DependencyInjection/Compiler/RemoveMissingDependenciesPass.php
[src-kerneltrait-82]: https://github.com/symfony/symfony/blob/v8.2.0-RC1/src/Symfony/Component/DependencyInjection/Kernel/KernelTrait.php
[src-passconfig-82]: https://github.com/symfony/symfony/blob/v8.2.0-RC1/src/Symfony/Component/DependencyInjection/Compiler/PassConfig.php
[cl-di-82]: https://github.com/symfony/symfony/blob/v8.2.0-RC1/src/Symfony/Component/DependencyInjection/CHANGELOG.md
[cl-fw-82]: https://github.com/symfony/symfony/blob/v8.2.0-RC1/src/Symfony/Bundle/FrameworkBundle/CHANGELOG.md
[cl-httpkernel]: https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/HttpKernel/CHANGELOG.md
[upgrade-40]: https://github.com/symfony/symfony/blob/4.4/UPGRADE-4.0.md
[se-34]: https://github.com/symfony/symfony-standard/blob/3.4/app/AppKernel.php
[flex]: https://github.com/symfony/flex/tree/v2.12.0
[flex-configurator]: https://github.com/symfony/flex/blob/v2.12.0/src/Configurator.php
[flex-bundles]: https://github.com/symfony/flex/blob/v2.12.0/src/Configurator/BundlesConfigurator.php
[flex-copy]: https://github.com/symfony/flex/blob/v2.12.0/src/Configurator/CopyFromRecipeConfigurator.php
[flex-options]: https://github.com/symfony/flex/blob/v2.12.0/src/Options.php
[flex-main]: https://github.com/symfony/flex/blob/v2.12.0/src/Flex.php
[flex-symfonybundle]: https://github.com/symfony/flex/blob/v2.12.0/src/SymfonyBundle.php
[flex-downloader]: https://github.com/symfony/flex/blob/v2.12.0/src/Downloader.php
[flex-patcher]: https://github.com/symfony/flex/blob/v2.12.0/src/Update/RecipePatcher.php
[flex-pkgjson]: https://github.com/symfony/flex/blob/v2.12.0/src/PackageJsonSynchronizer.php
[recipes-readme]: https://github.com/symfony/recipes/blob/main/README.rst
[recipe-doctrine]: https://github.com/symfony/recipes/blob/main/doctrine/doctrine-bundle/3.1/manifest.json
[recipe-mailer]: https://github.com/symfony/recipes/blob/main/symfony/mailer/8.2/manifest.json
[recipe-mailer-config]: https://github.com/symfony/recipes/blob/main/symfony/mailer/8.2/config/packages/mailer.yaml
[recipe-psr7-pack]: https://github.com/symfony/recipes/blob/main/symfony/psr7-pack/1.0/config/packages/psr_http_message_bridge.yaml
[recipes-index]: https://raw.githubusercontent.com/symfony/recipes/flex/main/index.json
[recipes-contrib-index]: https://raw.githubusercontent.com/symfony/recipes-contrib/flex/main/index.json
[pkg-laravel]: https://packagist.org/packages/laravel/framework
[pkg-drupal]: https://packagist.org/packages/drupal/core
[pkg-composer]: https://packagist.org/packages/composer/composer
[laravel-discovery]: https://laravel.com/docs/13.x/packages#package-discovery
[apip-ext]: https://github.com/api-platform/core/blob/v5.0.9/src/Symfony/Bundle/DependencyInjection/ApiPlatformExtension.php
[apip-conf]: https://github.com/api-platform/core/blob/v5.0.9/src/Symfony/Bundle/DependencyInjection/Configuration.php
[apip-src]: https://github.com/api-platform/core/tree/v5.0.9/src
[apip-laravel]: https://github.com/api-platform/core/blob/v5.0.9/src/Laravel/composer.json
[pkg-apip]: https://packagist.org/packages/api-platform/core
[sylius-tree]: https://github.com/Sylius/Sylius/tree/v2.3.3/src/Sylius
[sylius-order]: https://github.com/Sylius/Sylius/blob/v2.3.3/src/Sylius/Bundle/OrderBundle/SyliusOrderBundle.php
[sylius-order-ext]: https://github.com/Sylius/Sylius/blob/v2.3.3/src/Sylius/Bundle/OrderBundle/DependencyInjection/SyliusOrderExtension.php
[sylius-core-ext]: https://github.com/Sylius/Sylius/blob/v2.3.3/src/Sylius/Bundle/CoreBundle/DependencyInjection/SyliusCoreExtension.php
[sylius-core-order-yml]: https://github.com/Sylius/Sylius/blob/v2.3.3/src/Sylius/Bundle/CoreBundle/Resources/config/app/sylius/sylius_order.yml
[sylius-standard]: https://github.com/Sylius/Sylius-Standard/blob/2.3/config/packages/_sylius.yaml
[sylius-lock]: https://github.com/Sylius/Sylius/blob/v2.3.3/symfony.lock
[sylius-res-bundle]: https://github.com/Sylius/SyliusResourceBundle/blob/v1.14.2/src/Bundle/AbstractResourceBundle.php
[sylius-res-ext]: https://github.com/Sylius/SyliusResourceBundle/blob/v1.14.2/src/Bundle/DependencyInjection/Extension/AbstractResourceExtension.php
[sylius-res-prepend]: https://github.com/Sylius/SyliusResourceBundle/blob/v1.14.2/src/Bundle/DependencyInjection/SyliusResourceExtension.php
[twig-hooks]: https://stack.sylius.com/twig-hooks/getting-started
[twig-hooks-override]: https://stack.sylius.com/twig-hooks/advanced/overriding-hookables
[sonata-pass]: https://github.com/sonata-project/SonataAdminBundle/blob/4.45.0/src/DependencyInjection/Compiler/AddDependencyCallsCompilerPass.php
[sonata-orm]: https://github.com/sonata-project/SonataDoctrineORMAdminBundle/blob/4.22.0/src/Resources/config/doctrine_orm.php
[sw-plugin]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Plugin.php
[sw-bundle]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Bundle.php
[sw-kernel]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Kernel.php
[sw-kpl]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Plugin/KernelPluginLoader/KernelPluginLoader.php
[sw-dbal-loader]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Plugin/KernelPluginLoader/DbalKernelPluginLoader.php
[sw-composer-loader]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Plugin/KernelPluginLoader/ComposerPluginLoader.php
[sw-lifecycle]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Plugin/PluginLifecycleService.php
[sw-requirements]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Plugin/Requirement/RequirementsValidator.php
[sw-hierarchy]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Adapter/Twig/NamespaceHierarchy/BundleHierarchyBuilder.php
[sw-finder]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Adapter/Twig/TemplateFinder.php
[sw-pluginfinder]: https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Plugin/Util/PluginFinder.php
[sw-docs-theme]: https://developer.shopware.com/docs/guides/plugins/themes/add-theme-inheritance.html
[sw-docs-templates]: https://developer.shopware.com/docs/guides/plugins/plugins/storefront/customize-templates.html
[drupal-kernel]: https://github.com/drupal/core/blob/11.4.13/lib/Drupal/Core/DrupalKernel.php
[drupal-installer]: https://github.com/drupal/core/blob/11.4.13/lib/Drupal/Core/Extension/ModuleInstaller.php
[drupal-node-info]: https://github.com/drupal/core/blob/11.4.13/modules/node/node.info.yml
[drupal-hookpass]: https://github.com/drupal/core/blob/11.4.13/lib/Drupal/Core/Hook/HookCollectorPass.php
[drupal-hook-cr]: https://www.drupal.org/node/3442349
[drupal-pluginmgr]: https://github.com/drupal/core/blob/11.4.13/lib/Drupal/Core/Plugin/DefaultPluginManager.php
[ux-stimulus]: https://symfony.com/bundles/StimulusBundle/current/index.html
[ux-turbo-pkg]: https://github.com/symfony/ux/blob/v3.8.0/src/Turbo/assets/package.json
[doctrine-ext]: https://github.com/doctrine/DoctrineBundle/blob/3.4.2/src/DependencyInjection/DoctrineExtension.php
[doctrine-conf]: https://github.com/doctrine/DoctrineBundle/blob/3.4.2/src/DependencyInjection/Configuration.php
[spring-autoconf-dev]: https://docs.spring.io/spring-boot/reference/features/developing-auto-configuration.html
[spring-autoconf-use]: https://docs.spring.io/spring-boot/reference/using/auto-configuration.html
[spring-aot]: https://docs.spring.io/spring-boot/reference/packaging/aot.html
[spring-modular]: https://spring.io/blog/2025/10/28/modularizing-spring-boot
[spring-ext]: https://docs.spring.io/spring-framework/reference/core/beans/factory-extension.html
[maven-boot]: https://repo1.maven.org/maven2/org/springframework/boot/spring-boot/maven-metadata.xml
