# Symfony bundle resources and the PHP cost model

Scope: the non-code resources Symfony bundles ship and how applications replace or extend them (with Shopware, Drupal and Sylius as the furthest-reaching variants), and the compilation and caching machinery that hides PHP's per-request costs.

As of: 2026-11-25. Symfony 8.1.12 (stable), 7.4.24 (LTS), 8.2.0-RC1 ([releases.json](https://symfony.com/releases.json)); PHP 8.4.28 / 8.5.13 / 8.6.0, 8.6.0 released 2026-11-19 ([php.net](https://www.php.net/releases/index.php?json&max=3&version=8)); Twig 3.31 (4.0.0-beta1 out since 2026-11-24); Composer 2.11; Symfony UX 3.8; Doctrine ORM 3.8; Shopware 6.7.16; Drupal 11.4.13 (12.0 in beta); Sylius 2.3.3 with SyliusThemeBundle 2.5 and Twig Hooks 0.14 (package versions from [Packagist](https://repo.packagist.org/)); FrankenPHP 1.14.0 ([releases](https://github.com/php/frankenphp/releases)); RoadRunner 3.0.1, the release line after 2025.1 (3.0.0 on 2026-10-08, [releases](https://github.com/roadrunner-server/roadrunner/releases)). Symfony source links point at the `8.1` branch unless stated otherwise.

Related: [symfony-composition.md](symfony-composition.md) (bundles, registry, Flex, bridges, DI model), [rust-ecosystem.md](rust-ecosystem.md) (asset embedding and config layering in Rust), [desktop-and-non-web.md](desktop-and-non-web.md), [gap-analysis.md](gap-analysis.md). Build that reproduces the template override rules in Rust: [../research/asset-overrides/](../research/asset-overrides/).

## Key facts

- Most override mechanisms below are one of five kinds: an **ordered search list** where the first hit wins (Twig namespaces, AssetMapper paths, theme directories); a **keyed merge** where the later source wins (translations, config trees, Twig Hooks, routes and commands by name); an **additive merge** (validation constraints, serializer groups); **explicit chaining** to the previous layer (Twig `parent()`, Shopware `sw_extends`); or **editing an app-owned copy** that Symfony Flex wrote at install time (`config/packages/*.yaml`, `config/routes/*.yaml`, `assets/controllers.json`, `importmap.php`). The platforms add two more: **named slots** that contributions attach to (Sylius Twig Hooks, where each contribution has a priority and can be disabled; Drupal `libraries-extend`; Shopware `theme.json` slots), and **per-request selection** of the active layer (themes).
- Plain Symfony allows one override per template. `templates/bundles/<Bundle>/` shadows the bundle's file, and `@!Bundle/...` reaches only the bundle's original file, so two parties cannot stack changes on one template. Shopware's `sw_extends` adds stacking: it builds one linear namespace list per request, and each template extends the next template in that list.
- Bundle registration order (`config/bundles.php`) decides precedence between bundles for translations and prepended configuration. For prepended configuration, the bundle registered **first** wins. For translations the sources disagree: the 8.1 docs say bundles listed earlier have higher priority, while the 8.1 code lets the bundle registered **last** win (source reading, not run; A.3). Both put the app's `translations/` above every bundle.
- Most resolution happens when the container is compiled or caches are warmed. Resolved per request: env vars, the active theme (Sylius, Shopware) and Twig Hooks `condition` expressions.
- In production, Symfony does almost no configuration work per request. The container, routes, Twig templates, translation catalogues and metadata are compiled to PHP files that OPcache keeps in shared memory. What is left per request comes from PHP's shared-nothing model: loading classes, creating the kernel and every service the request uses, and freeing them all at the end.
- Worker runtimes (FrankenPHP worker mode, RoadRunner, Swoole) remove the per-request boot. In one measured real-app endpoint, throughput was about 2.7x that of PHP-FPM. Keeping objects alive between requests creates a state-reset problem, which Symfony handles with `ResetInterface`, the `kernel.reset` tag, kernel reboots and periodic worker restarts.

---

## Part A. Resources that bundles ship

### A.1 Layout and registration order

| Resource | `AbstractBundle` layout | Legacy layout (also probed) |
|---|---|---|
| Twig templates | `templates/` | `Resources/views/` |
| Translations | `translations/` | `Resources/translations/` |
| Public web assets | `public/` | `Resources/public/` |
| Asset sources (JS, Stimulus, SCSS) | `assets/` | `Resources/assets/` |
| Routes, services, config | `config/` | `Resources/config/` |
| Validation / serializer / Doctrine mapping files | `config/validation/`, `config/serialization/`, `config/doctrine/` | same under `Resources/config/` |

The layout comes from [bundle best practices](https://symfony.com/doc/8.1/bundles/best_practices.html); the code probes both layouts ([TwigExtension](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/TwigBundle/DependencyInjection/TwigExtension.php), [FrameworkExtension](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/FrameworkExtension.php), [AssetsInstallCommand](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/Command/AssetsInstallCommand.php)).

- **Order.** The kernel instantiates bundles in `config/bundles.php` order, filtered by environment. Symfony 8.1 adds the `#[RequiredBundle]` attribute: the kernel registers the declared dependency before the bundle that declares it, and a required bundle missing from `bundles.php` inherits the declaring bundle's environments ([KernelTrait](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/KernelTrait.php); the [DI 8.1 CHANGELOG](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/CHANGELOG.md) lists this only as "Kernel and Bundle infrastructure in the `Kernel\` subnamespace"). The `kernel.bundles_metadata` parameter keeps this order, and every resource collector described below iterates over it.
- **Bundle inheritance is gone.** Up to Symfony 3.x, `getParent()` let one bundle override another bundle's templates, controllers and routes. It was deprecated in 3.4 and removed in 4.0 ([blog 2017-09](https://symfony.com/blog/new-in-symfony-3-4-deprecated-bundle-inheritance)). Since then, bundle resources are overridden by the application, or by a bundle that writes explicit configuration.

### A.2 Twig templates

**Registration** (from [TwigExtension::load()](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/TwigBundle/DependencyInjection/TwigExtension.php)). For each bundle, Symfony registers a Twig namespace named after the bundle without its `Bundle` suffix:

```text
@AcmeUser  (AcmeUserBundle), searched in this order:
  1. twig.paths entries mapped to namespace "AcmeUser"  (app config and other bundles' prepends)
  2. templates/bundles/AcmeUserBundle/                  (registered only if it existed at compile time)
  3. <bundle>/Resources/views/, or else <bundle>/templates/  (probed in that order)
@!AcmeUser: path 3 only
main namespace (no @): twig.paths entries without a namespace, then templates/
```

Twig's `FilesystemLoader` returns the first path in the list that contains the file, and memoizes the result per loader instance ([Twig API docs](https://twig.symfony.com/doc/3.x/api.html), [FilesystemLoader](https://github.com/twigphp/Twig/blob/3.x/src/Loader/FilesystemLoader.php)).

**Full replacement:** put a file at the same relative path under `templates/bundles/<BundleName>/`. **Partial change:** in that file, extend the original through the `!` prefix and redefine only the blocks you need ([override docs](https://symfony.com/doc/8.1/bundles/override.html); the `@!` prefix exists since 3.4, [blog](https://symfony.com/blog/new-in-symfony-3-4-improved-the-overriding-of-templates)):

```twig
{# templates/bundles/AcmeUserBundle/registration/confirmed.html.twig #}
{% extends '@!AcmeUser/registration/confirmed.html.twig' %}
{% block content %}{{ parent() }}<p>Extra line</p>{% endblock %}
```

- **Precedence.** Each template name resolves to exactly one file. The code registers `twig.paths` entries for a bundle namespace before `templates/bundles/<Bundle>/`, so a `twig.paths` entry for that namespace, for example one prepended by a third bundle, shadows the application's override. This follows from the registration order in the code; the docs do not state it.
- **Chains.** `@!` always points at the bundle's own directory. A second overrider has no namespace for "the previous override", so two parties cannot stack changes on one template unless they reference concrete template names. Shopware fills this gap (A.8). [research/asset-overrides](../research/asset-overrides/) reproduces both rules with minijinja's loader: when the app's template extends `@!blog/post.html`, the theme layer's block is lost, while "extend the next layer below me" stacks app, theme and feature.
- **Freshness.** The docs warn that a new override location may need `cache:clear` even in debug mode ([override docs](https://symfony.com/doc/8.1/bundles/override.html)). In production, `twig.auto_reload` defaults to `kernel.debug` (false), so compiled template classes are used without checking the source files ([TwigExtension](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/TwigBundle/DependencyInjection/TwigExtension.php)).
- Other reuse tools: Twig `use` (horizontal reuse of blocks), `embed`, and form themes (A.7).

### A.3 Translations

- **Files.** Translation files are named `<domain>.<locale>.<format>`, for example `messages.fr.yaml` or `validators.de.xlf`. A domain suffixed with `+intl-icu` holds ICU MessageFormat messages. Domains are global: "Translations are not related to bundles, but to translation domains" ([override docs](https://symfony.com/doc/8.1/bundles/override.html)).
- **Resource order** (from [FrameworkExtension::registerTranslatorConfiguration()](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/FrameworkExtension.php)):
  1. Translation directories of the Validator, Form and Security Core components.
  2. Each bundle's translation directory, in bundle order.
  3. `framework.translator.paths`.
  4. The default `translations/` directory.
- **Merge.** Resources are loaded into one catalogue per locale in that order: FrameworkExtension lists the files directory by directory (sorted by name within a directory), FrameworkBundle's `Translator::addResourceFiles()` registers them in that order, and `Translator::doLoadCatalogue()` loads them in that order. `MessageCatalogue::add()` assigns each message by id, so a later resource wins ([FrameworkBundle Translator](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/Translation/Translator.php), [Translator::doLoadCatalogue()](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Translation/Translator.php), [MessageCatalogue](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Translation/MessageCatalogue.php)). Effective precedence in the code (source reading, not run): app `translations/` > `translator.paths` > later bundles > earlier bundles > components. Adding an id to `messages` deletes the same id from `messages+intl-icu`, and the reverse.
- **Docs vs code between bundles.** The 8.1 translation docs list the project `translations/` directory before bundle directories, "with the highest priority first", and add: "Bundles are processed in the order in which they are listed in the `config/bundles.php` file, so bundles appearing earlier have higher priority" ([translation docs](https://symfony.com/doc/8.1/translation.html#translation-resource-file-names-and-locations)). Docs and code agree that the app directory beats every bundle and that overrides work per key; they disagree on which of two bundles wins. The sentence came in with [symfony-docs PR #20652](https://github.com/symfony/symfony-docs/pull/20652), merged into the 6.4 docs on 2025-04-01, and is in the 6.4 and 7.2–8.1 docs branches; the 6.4 and 7.4 code orders and merges the files the same way as 8.1 (source reading). [symfony-composition.md §2.2](symfony-composition.md#22-where-bundle-order-matters) records the same conflict.
- **Fallback.** Lookup walks from the locale to its parent locales, then to the configured fallbacks (`framework.translator.fallbacks`, which defaults to the default locale). Parent locales come from CLDR parent data, or else by stripping subtags, so `fr_CA` falls back to `fr` ([LocaleFallbackProvider](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Translation/LocaleFallbackProvider.php)). Fallback applies per message id. A consequence of the mechanism: an app override in `messages.fr.yaml` does not change `fr_CA` output if a bundle ships a `fr_CA` value for the same id.
- **Caching.** Catalogues are compiled to one PHP file per locale in the cache directory. `framework.enabled_locales` limits which files are generated ([performance docs](https://symfony.com/doc/8.1/performance.html)).

### A.4 Public assets

**`assets:install`** ([command source](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/Command/AssetsInstallCommand.php)):
- Copies or symlinks each bundle's `public/` (or `Resources/public/`) to `public/bundles/<name>`, where `<name>` is the lowercased bundle name without `bundle`.
- Use `--symlink` for symlinks; `--relative` makes them relative. The command falls back to copying when it cannot create symlinks.
- It deletes the target directory before writing, and removes directories of bundles that are no longer installed.
- It has no override or merge step. An app changes a bundle asset only by changing the template that references it.

**AssetMapper** (recommended frontend system, no build step) ([docs](https://symfony.com/doc/8.1/frontend/asset_mapper.html), [repository source](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/AssetMapper/AssetMapperRepository.php), [config tree](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/Configuration.php)):
- **How bundles expose assets.** Every bundle `public/` directory is added automatically as an asset path with the namespace `bundles/<name>`. UX bundles also prepend `framework.asset_mapper.paths` entries for their `assets/dist` directory under a package namespace such as `@acme/feature-bundle`. Flex then runs `importmap:require` for each `importmap` entry in the bundle's `package.json`. An entry can point into the package with `path:%PACKAGE%/...` ([create a UX bundle](https://symfony.com/doc/8.1/frontend/create_ux_bundle.html)).
- **Lookup.** `AssetMapperRepository::find()` walks the directories in order and returns the first file that matches the logical path. The order is the merged `asset_mapper.paths` (prepended bundle entries first, then app config such as `assets/`), followed by the automatic `bundles/<name>` directories.
- **Documented override.** Create the file under `assets/` with the same logical path, for example `assets/bundles/babdevpagerfanta/css/pagerfanta.css` ([docs](https://symfony.com/doc/8.1/frontend/asset_mapper.html)).
- **Limit of that override** (follows from the order above; not documented). An app file in `assets/` shadows assets under the automatic `bundles/<name>` namespace, but not assets under a namespace a bundle prepended, because that bundle's directory is searched first. For those, the app-level lever is editing the entry in `importmap.php`, which the app owns.
- **Production.** `asset-map:compile` writes versioned files plus `manifest.json` and `importmap.json` into `public/assets/` ([docs](https://symfony.com/doc/8.1/frontend/asset_mapper.html)).

**Bundlers.** In the 8.1 docs, Webpack Encore is in "low-maintenance mode", and Symfony Reprise (an integration for Vite and Rsbuild that generates the same `entrypoints.json` and `manifest.json`) is recommended for new bundler-based projects; that page's comparison table marks Reprise production-ready and stable ([frontend docs](https://symfony.com/doc/8.1/frontend.html)), while the StimulusBundle installation section still labels it "(experimental)". With a bundler, Flex adds a "virtual" npm dependency that points into `vendor/`, for example `"@symfony/ux-chartjs": "file:vendor/symfony/ux-chartjs/assets"`. The app build compiles that package together with the app's own JS ([StimulusBundle docs](https://symfony.com/bundles/StimulusBundle/current/index.html)).

**Symfony UX Stimulus controllers** ([StimulusBundle docs](https://symfony.com/bundles/StimulusBundle/current/index.html), [create a UX bundle](https://symfony.com/doc/8.1/frontend/create_ux_bundle.html)):
- A bundle declares its controllers in its `package.json` under `symfony.controllers`, with `main`, `enabled`, `fetch` and `autoimport` keys.
- Flex copies these into the app-owned `assets/controllers.json`:

```json
{ "controllers": { "@acme/feature": { "slug": {
      "enabled": true,
      "fetch": "lazy",
      "autoimport": { "@acme/feature/dist/bootstrap5-theme.css": true } } } },
  "entrypoints": [] }
```

- **Disable:** `"enabled": false` removes the registration.
- **Load later:** `fetch: lazy` downloads the controller only when its `data-controller` appears on the page.
- **Toggle shipped CSS:** set the `autoimport` entries.
- **Extend:** a UX controller dispatches DOM events, for example `chartjs:pre-connect` and `chartjs:connect`, which an app controller on the same element can listen to ([UX Chart.js docs](https://symfony.com/bundles/ux-chartjs/current/index.html)).
- **Replace:** disable the bundle's controller and register an app controller.

### A.5 Configuration

**Config tree (TreeBuilder).** A bundle defines its configuration tree in `AbstractBundle::configure()` or in a `Configuration` class. The tree declares defaults, normalization (YAML vs XML keys, singular vs plural names), merge rules and validation ([bundle config docs](https://symfony.com/doc/8.1/bundles/configuration.html), [Config definition docs](https://symfony.com/doc/8.1/components/config/definition.html)). Processing normalizes each source, merges the sources in order, then validates and finalizes. The tree must be static: the docs forbid reading container parameters (such as `kernel.debug`), env vars or the state of the machine while building it, because "Symfony generates the configuration reference from the tree, so it must be identical in every environment".

| Node rule | Merge behaviour when a later source sets the node again |
|---|---|
| scalar | later value wins |
| prototype list (no key attribute) | entries appended ([PrototypedArrayNode](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/Definition/PrototypedArrayNode.php)) |
| keyed prototype (`useAttributeAsKey`) | per-key recursive merge; new keys appended |
| `performNoDeepMerging()` | later array replaces earlier |
| `cannotBeOverwritten()` | a later source setting it again is an error (`ForbiddenOverwriteException`), not silently ignored ([BaseNode::merge()](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/Definition/BaseNode.php)) |
| entry of a `canBeUnset()` array node set to `false` | entry removed at finalization |

**Sources, from lowest to highest precedence:**

1. TreeBuilder defaults.
2. Configuration prepended by bundle extensions. When several bundles prepend the same key, the bundle registered first wins ([prepend docs](https://symfony.com/doc/8.1/bundles/prepend_extension.html)).
3. `config/packages/*.{php,yaml}`, loaded in natural sort order ([GlobResource](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/Resource/GlobResource.php)).
4. `config/packages/<env>/*`.
5. `config/services.*`.
6. `config/services_<env>.*` ([KernelTrait::configureContainer()](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/KernelTrait.php), [configuration docs](https://symfony.com/doc/8.1/configuration.html)).

Inside a YAML file, a `when@<env>` block is loaded right after the body of the same file ([YamlFileLoader](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Loader/YamlFileLoader.php)). Example of a prepend:

```php
// in AcmeFeatureBundle (AbstractBundle)
public function prependExtension(ContainerConfigurator $c, ContainerBuilder $b): void
{
    $b->prependExtensionConfig('framework', ['asset_mapper' => ['paths' => [
        __DIR__.'/../assets/dist' => '@acme/feature-bundle',
    ]]]);
}
```

- **Extension isolation.** `MergeExtensionConfigurationPass` first calls `prepend()` on every extension. It then calls each extension's `load()` with that extension's merged config, inside a temporary `ContainerBuilder`, and merges the result in. Finally it re-applies the service definitions that came from config files. As a result, an app service definition with the same id replaces the bundle's definition ([source](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/MergeExtensionConfigurationPass.php)). To change bundle services selectively, use decoration; to remove them, use a compiler pass ([override docs](https://symfony.com/doc/8.1/bundles/override.html)).
- **Env vars.** `%env(NAME)%` becomes a placeholder at compile time. The value is resolved at runtime when the service is created, "only once per request". Processors (`int:`, `json:`, `default:` and so on) transform the value. Bundle authors must not inspect or validate such values at compile time; the rule is "wire the value into the container, don't inspect it" ([configuration docs](https://symfony.com/doc/8.1/configuration.html), [env var processors](https://symfony.com/doc/8.1/configuration/env_var_processors.html)). `APP_RUNTIME_ENV` names the deployment target independently of `APP_ENV`, so one compiled container serves several deployments.
- **Formats.** YAML and PHP. PHP semantic configuration returns arrays, `return App::config([...])`, with generated array shapes in an autogenerated `config/reference.php`. XML configuration was deprecated in 7.4 and removed in 8.0. The fluent config builders were deprecated in 7.4, and 8.0 removed their fluent methods ([blog](https://symfony.com/blog/new-in-symfony-7-4-deprecated-xml-configuration), [blog](https://symfony.com/blog/new-in-symfony-7-4-better-php-configuration), [Config CHANGELOG](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/CHANGELOG.md), [DI CHANGELOG](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/CHANGELOG.md)).
- **App-owned defaults.** Flex recipes write `config/packages/<pkg>.yaml` once, at install time. From then on the app owns the file. `composer recipes:update` diffs the installed recipe version against the latest one and applies the result as a patch, which can produce git-style conflicts ([upgrade docs](https://symfony.com/doc/8.1/setup/upgrade_minor.html)). See [symfony-composition.md](symfony-composition.md) for Flex itself.

### A.6 Routes and controllers

- **Import.** Bundle routes are never imported automatically ([override docs](https://symfony.com/doc/8.1/bundles/override.html)). The Flex recipe writes the import into the app's `config/routes/`, for example `web_profiler.yaml` with `when@dev` and `resource: '@WebProfilerBundle/Resources/config/routing/wdt.php'`, `prefix: /_wdt` ([recipe](https://github.com/symfony/recipes/blob/main/symfony/web-profiler-bundle/8.1/config/routes/web_profiler.yaml)).
- **Name collisions.** `RouteCollection::add()` and `addCollection()` remove an existing route with the same name and append the new one: the last definition wins and moves to the end ([source](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Routing/RouteCollection.php)). Matching walks routes in order, first match wins, adjusted by the integer `priority` option ([routing docs](https://symfony.com/doc/8.1/routing.html)).
- **Overriding a route.** Do not import the bundle's file; import an edited copy instead. A route `alias` gives the app its own name for a bundle route.
- **Overriding a controller.** Define a route with the same path that loads before the bundle's route. If the controller is a service, decorate it ([override docs](https://symfony.com/doc/8.1/bundles/override.html)).

### A.7 Other resource kinds

| Resource | Shipped as | Full replacement | Partial change |
|---|---|---|---|
| Doctrine entity mapping | attributes or files in `config/doctrine/` | not possible, except through a mapped superclass or `resolve_target_entities` (interface → app entity) ([override docs](https://symfony.com/doc/8.1/bundles/override.html), [resolve target](https://symfony.com/doc/8.1/doctrine/resolve_target_entity.html)) | attribute and association overrides on a mapped superclass |
| Validation metadata | attributes, `config/validation/` | not possible: all files are combined, so constraints can be added but not overridden | new constraints in custom validation groups, if the bundle exposes its groups ([override docs](https://symfony.com/doc/8.1/bundles/override.html)) |
| Serializer metadata | attributes, `config/serialization/` | not possible | loaders run in order (attributes, then bundle files in bundle order, then the app's `config/serializer/` and configured paths) and write into the same metadata object: groups are unioned, while a later loader's `serializedName` overwrites an earlier one. Only when parent-class and interface metadata are merged in does the class's own value win ([LoaderChain](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Serializer/Mapping/Loader/LoaderChain.php), [AttributeMetadata](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Serializer/Mapping/AttributeMetadata.php), [FrameworkExtension](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/FrameworkExtension.php)) |
| Form themes | Twig block files | list a theme with the same blocks; `{% form_theme form with [...] only %}` drops the global themes | `twig.form_themes` is searched in reverse order, so the last listed theme is checked first and block-level overrides fall back through the list ([form themes docs](https://symfony.com/doc/8.1/form/form_themes.html)) |
| Error pages | TwigBundle templates | `templates/bundles/TwigBundle/Exception/error404.html.twig`, `error.html.twig` ([error pages docs](https://symfony.com/doc/8.1/controller/error_pages.html)) | extend a base layout; custom error controller; `kernel.exception` listener |
| Console commands | `#[AsCommand]` / `console.command` tag | a later-registered command with the same name replaces the earlier one in the lazy command map ([AddConsoleCommandPass](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Console/DependencyInjection/AddConsoleCommandPass.php)) | decorate the command service |
| Services | bundle extension definitions | redefine the same id in app config | `decorates`; compiler passes |

### A.8 Shopware 6.7: theme inheritance and multi-inheritance through `sw_extends`

**Theme inheritance** is declared in `theme.json` ([theme inheritance docs](https://developer.shopware.com/docs/guides/plugins/themes/add-theme-inheritance.html), [theme configuration docs](https://developer.shopware.com/docs/guides/plugins/themes/theme-configuration.html)):

```json
{ "views":  ["@Storefront", "@Plugins", "@ParentTheme", "@ChildTheme"],
  "style":  ["app/storefront/src/scss/overrides.scss", "@ParentTheme", "app/storefront/src/scss/base.scss"],
  "script": ["@Storefront", "@ParentTheme", "app/storefront/dist/storefront/js/child-theme/child-theme.js"],
  "asset":  ["@Storefront", "@ParentTheme", "app/storefront/src/assets"],
  "configInheritance": ["@Storefront", "@ParentTheme"] }
```

Documented meaning of `views`: the Storefront template is the base, installed plugins' extensions are applied on top, then the parent theme, then the current theme. The docs never define `@Plugins`; in the code it is the slot for every plugin not named explicitly (step 2 below).

**How the namespace list is built** (code identical in tag v6.7.16.2 and trunk):

1. `BundleHierarchyBuilder` collects every Shopware bundle or plugin that has `Resources/views`, plus active apps' templates. The order comes from `getTemplatePriority()` (default 0) and each app's `template_load_priority` ([source](https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Adapter/Twig/NamespaceHierarchy/BundleHierarchyBuilder.php), [Bundle](https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Bundle.php)).
2. When a theme is active, `ThemeInheritanceBuilder` puts each bundle into its `theme.json` slot. Bundles not named in `theme.json` go into `@Plugins`. It then flattens the slots in `views` order and reverses the result, giving `[ChildTheme, ParentTheme, plugins…, Storefront]` ([source](https://github.com/shopware/shopware/blob/v6.7.16.2/src/Storefront/Theme/Twig/ThemeInheritanceBuilder.php)).
3. The theme is detected per request from request attributes, so the list is per request ([ThemeNamespaceHierarchyBuilder](https://github.com/shopware/shopware/blob/v6.7.16.2/src/Storefront/Theme/Twig/ThemeNamespaceHierarchyBuilder.php)).

**Resolution** ([TemplateFinder](https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Adapter/Twig/TemplateFinder.php), [ExtendsTokenParser](https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Adapter/Twig/TokenParser/ExtendsTokenParser.php)):

- Rendering `@Storefront/x.html.twig` returns the first namespace in the list, skipping Storefront, that has `x.html.twig`. Storefront's own file is used only if no other namespace has one.
- `{% sw_extends '@Storefront/x.html.twig' %}` in a file from namespace N resolves to the next namespace after N in the list that has the file, wrapping around. Storefront ends up as the root.
- Every plugin can therefore write the same `sw_extends` line without knowing about the others. The result is a chain `ChildTheme → ParentTheme → PluginB → PluginA → Storefront`. Each layer redefines blocks, and `{{ parent() }}` pulls in the content of the next layer down.
- The parser resolves the parent at compile time and injects a plain `extends` with the concrete name. Compiled templates therefore depend on the hierarchy, and Shopware keeps a separate Twig compile cache per hierarchy hash and template scope (`ConfigurableFilesystemCache`).
- A template can limit its `sw_extends` to scopes. Outside those scopes, the parser ends the file right after the `extends`, so the layer contributes nothing but stays in the chain.
- `TemplateFinder::find()` memoizes per request; per the code comment, `sw_include`, `sw_icon` and `sw_thumbnails` call it "thousands of times per page".

**Other resource kinds in Shopware:**

| Kind | Mechanism |
|---|---|
| Storefront JS | Entry point `src/Resources/app/storefront/src/main.js`. Plugins call `PluginManager.register(...)`. To replace an existing JS plugin, a plugin calls `PluginManager.override('CookiePermission', MyClass, selector)`, usually with a subclass that calls `super`. "Each JavaScript plugin can only be overridden once. If two Shopware plugins try to override the same plugin, only the last one of them will actually work" ([override JS docs](https://developer.shopware.com/docs/guides/plugins/plugins/storefront/override-existing-javascript.html)). The compiled file `dist/storefront/js/<plugin>/<plugin>.js` must ship with the plugin; dynamically imported plugins load only when their selector appears ([custom JS docs](https://developer.shopware.com/docs/guides/plugins/plugins/storefront/add-custom-javascript.html)). |
| SCSS | `src/Resources/app/storefront/src/scss/base.scss` is picked up automatically ([styling docs](https://developer.shopware.com/docs/guides/plugins/plugins/storefront/styling/add-custom-styling.html)). In a theme, `overrides.scss` comes before `@Storefront` in `style` so it can set variables; theme `config.fields` are injected as SCSS variables unless `scss: false`. `bin/console theme:compile` compiles the CSS for themes assigned to sales channels ([v6.6 docs](https://developer.shopware.com/docs/v6.6/guides/plugins/themes/add-css-js-to-theme.html)). |
| Administration (Vue) | `Component.extend()` creates a new component; `Component.override()` changes the existing one, `this.$super('method')` calls the previous implementation, and `{% parent %}` keeps a block's original markup ([docs](https://developer.shopware.com/docs/guides/plugins/plugins/administration/module-component-management/customizing-components.html)). The docs do not define the order across several plugins. |
| Translations ("snippets") | `Resources/snippet/**/<domain>.<locale>.json` in every bundle is scanned. Overrides saved in the Administration are stored in the database and "take precedence over everything else" ([docs](https://developer.shopware.com/docs/concepts/framework/translations/extension-points)). |

### A.9 Drupal 11.4: libraries, template suggestions, component replacement

- **Libraries** are defined in `*.libraries.yml` and overridden from a theme's `*.info.yml` ([docs](https://www.drupal.org/docs/develop/theming-drupal/adding-assets-css-js-to-a-drupal-theme-via-librariesyml), [change record, 8.0.0-RC1](https://www.drupal.org/node/2497313)):

```yaml
libraries-override:
  core/drupal.collapse: mytheme/collapse          # replace a whole library
  core/modernizr: false                           # remove a whole library
  drupal/dialog:
    css: { theme: { dialog.theme.css: false } }   # remove one file
libraries-extend:
  core/drupal.user: [mytheme/user1, mytheme/user2] # attach extra libraries whenever this one is attached
```

  "Sub-themes inherit the `libraries-override` and `libraries-extend` specified in base themes." When a parent theme has already overridden a file, the key must be the full path of the most recent override. Modules and themes alter library definitions with [`hook_library_info_alter()`](https://api.drupal.org/api/drupal/core!lib!Drupal!Core!Render!theme.api.php/function/hook_library_info_alter/11.x).
- **Templates.** A module provides the default template through `hook_theme()`; "Themes can override a default implementation by creating a template file with the same name" ([theme API](https://api.drupal.org/api/drupal/core!lib!Drupal!Core!Render!theme.api.php/group/themeable/11.x)). Sub-themes inherit templates, CSS, JS and libraries from base themes ([inheritance table](https://www.drupal.org/node/2796797)), and "There are no limits on the chaining capabilities" ([sub-theme docs](https://www.drupal.org/docs/develop/theming-drupal/creating-sub-themes)). New templates are discovered only after a cache rebuild ([naming conventions](https://www.drupal.org/docs/develop/theming-drupal/twig-in-drupal/twig-template-naming-conventions)).
- **Template suggestions.** A suggestion is a list of candidate names; "the highest-priority suggestion is at the end of the array". Node templates, most specific first: `node--[nid]--[viewmode]`, `node--[nid]`, `node--[type]--[viewmode]`, `node--[type]`, `node--[viewmode]`, `node`. Modules and themes change the suggestion array (the docs name adding and removing entries) with `hook_theme_suggestions_HOOK_alter()` ([theme API](https://api.drupal.org/api/drupal/core!lib!Drupal!Core!Render!theme.api.php/group/themeable/11.x), [naming conventions](https://www.drupal.org/docs/develop/theming-drupal/twig-in-drupal/twig-template-naming-conventions)).
- **Single-Directory Components** (core since 10.3). A theme replaces a module's or base theme's component with `replaces: 'provider:component'`. "Only themes can override components (modules cannot override)", and both components must declare schemas with matching props and slots ([SDC docs](https://www.drupal.org/docs/develop/theming-drupal/using-single-directory-components/creating-a-single-directory-component)).
- **Asset aggregation.** Since 10.1, CSS and JS aggregates are generated lazily in a separate request instead of during the HTML request ([change record](https://www.drupal.org/node/3301716)).

### A.10 Sylius 2.3: themes and Twig Hooks

**Themes** (SyliusThemeBundle) ([important changes](https://github.com/Sylius/SyliusThemeBundle/blob/master/docs/important_changes.md), [first theme](https://github.com/Sylius/SyliusThemeBundle/blob/master/docs/your_first_theme.md), [inheritance](https://github.com/Sylius/SyliusThemeBundle/blob/master/docs/theme_inheritance.md)):

- **Loading order.** App templates: `<Theme>/templates` > `templates`. Bundle templates: `<Theme>/templates/bundles/<Bundle>` > `templates/bundles/<Bundle>` > bundle views. Translations: `<Theme>/translations` > `translations` > bundle translations.
- **Several parents.** A theme can declare multiple parents; they are linearized depth-first. `child → [first-parent → grand-parent], second-parent` gives the order child, first parent, grandparent, second parent.
- **Runtime selection.** The active theme is chosen per request by a theme context service; SyliusShopBundle prepends a channel-based context ([SyliusShopExtension](https://github.com/Sylius/Sylius/blob/2.3/src/Sylius/Bundle/ShopBundle/DependencyInjection/SyliusShopExtension.php)). Adding or removing a theme requires a container rebuild. `sylius:theme:assets:install` runs after `assets:install`; with `--symlink` it links each file individually.

**Twig Hooks** (Sylius Stack) ([getting started](https://github.com/Sylius/Stack/blob/main/docs/twig-hooks/getting-started.md), [overriding hookables](https://github.com/Sylius/Stack/blob/main/docs/twig-hooks/advanced/overriding-hookables.md), [autoprefixing](https://github.com/Sylius/Stack/blob/main/docs/twig-hooks/autoprefixing-feature.md)):

```twig
{% hook 'sylius_shop.product.show' %}
```

```yaml
sylius_twig_hooks:
  hooks:
    'sylius_shop.product.show':
      reviews: { template: 'product/reviews.html.twig', priority: 100 }
      gallery: { enabled: false }                       # disable a bundle-provided hookable
```

- **Hooks and hookables.** A template declares a named hook. Configuration attaches named hookables to it: a template, a Twig component or a Live Component. Each hookable has `priority` (higher renders earlier), `enabled`, `context`, `configuration`, `props` and a runtime `condition` (Expression Language).
- **Overriding.** Hookables are keyed config nodes (`hooks.<hook>.<hookable>`), so a later config source with the same names changes or disables a hookable through the normal config merge ([Configuration](https://github.com/Sylius/Stack/blob/main/src/TwigHooks/src/DependencyInjection/Configuration.php)). In Sylius-Standard, `config/packages/_sylius.yaml` imports the bundles' `Resources/config/app/config.yml`, which import `twig_hooks/**/*.yaml`; app files loaded later override those ([_sylius.yaml](https://github.com/Sylius/Sylius-Standard/blob/2.3/config/packages/_sylius.yaml), [ShopBundle config](https://github.com/Sylius/Sylius/blob/2.3/src/Sylius/Bundle/ShopBundle/Resources/config/app/config.yml)).
- **Several hook names.** `{% hook ['app.course.create', 'app.common.create'] %}` lets same-named hookables of earlier hook names override later ones. With autoprefixing on, a hook declared inside a hookable is prefixed with the parent hook's name.

**Models.** `sylius_*.resources.<name>.classes.model` replaces a bundle entity class with an app class ([_sylius.yaml](https://github.com/Sylius/Sylius-Standard/blob/2.3/config/packages/_sylius.yaml)).

### A.11 Comparison

| Resource | Full replacement | Partial change | Several bundles touch it | Resolved |
|---|---|---|---|---|
| Twig template (Symfony) | `templates/bundles/<B>/` | `@!B` + blocks + `parent()` | one winner per name; no stacking | compile time (paths), first render (lookup) |
| Twig template (Shopware) | theme or plugin file with the same path | `sw_extends` + blocks + `parent()` | linear chain over all plugins and themes | per request (hierarchy), compiled per hierarchy |
| Twig template (Sylius theme) | `<Theme>/templates/...` | not covered by the theme docs | parent themes linearized | per request (theme context) |
| Twig fragment (Sylius) | redefine hookable with the same name | priority, `enabled`, `condition` | keyed config merge | compile time; `condition` per render |
| Translation | same id, same domain, later resource | per key | resource order; app last; between bundles, code and docs disagree (A.3) | compile time (catalogue per locale) |
| Public asset (`assets:install`) | none | none | separate `public/bundles/<b>` dirs | deploy time |
| Public asset (AssetMapper) | same logical path earlier in path list | none | first directory wins | compile (`asset-map:compile`) or dev request |
| Stimulus controller | disable + own controller | DOM events | per-controller entries in `controllers.json` | build or importmap time |
| Drupal library | `libraries-override` | `libraries-extend`, per-file replace/remove | base theme → sub-theme | cached library discovery |
| Config | later source, same key | keyed merge | prepend (first bundle wins) < app files < env files | compile time; env vars at runtime |
| Service | same id in app config | decoration | compiler passes | compile time |
| Route | later route with the same name | none | last wins; order and `priority` matter for matching | compile time |
| Validation / serializer metadata | not possible | add constraints, groups | additive; serializer scalars such as `serializedName`: last loader wins | compile time (warmed metadata) |

---

## Part B. Runtime cost model and the caching that hides it

### B.1 Classic PHP: shared-nothing requests

PHP initializes modules once per process (MINIT). It runs request startup (RINIT) and request shutdown (RSHUTDOWN) for every request, and "PHP will forget and free the request memory at the end of every request" ([PHP Internals Book](https://www.phpinternalsbook.com/php7/extensions_design/php_lifecycle.html)). Under PHP-FPM, each request therefore rebuilds every object it uses. What survives between requests is OPcache's shared memory (compiled opcodes, interned strings, immutable arrays), the realpath cache, APCu, and preloaded classes.

Per-request work for Symfony in production (`APP_DEBUG=0`, warm cache, OPcache on):

| Step | Done on every request | What avoids redoing it |
|---|---|---|
| Front controller | `vendor/autoload_runtime.php` registers Composer's autoloader and creates the Runtime; env vars are loaded | OPcache caches the classmap array ([Composer docs](https://getcomposer.org/doc/articles/autoloader-optimization.md)); `composer dump-env prod` writes `.env.local.php` so the `.env` files are not parsed ([configuration docs](https://symfony.com/doc/8.1/configuration.html)) |
| Kernel | `new Kernel`; the bundle list is built. In 8.1 a dumped `*.bundles.php` replaces reflection over `#[RequiredBundle]` | compiled file ([KernelTrait](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/KernelTrait.php)) |
| Container | `include` the compiled container class (one root file, plus a factory file per service when needed); create a new container | compiled once per deploy |
| Services | every service touched is constructed; "shared" means shared within the request only | lazy services, service closures and locators (B.4) |
| Event listeners | registered as `[ServiceClosure, method]`; a listener service is created on the first dispatch of its event | compiled listener map ([RegisterListenersPass](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/EventDispatcher/DependencyInjection/RegisterListenersPass.php)) |
| Routing | include `url_matching_routes.php` / `url_generating_routes.php` (compiled arrays), then match | `RouterCacheWarmer` ([Router](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Routing/Router.php)) |
| Templates, translations, metadata | include compiled Twig classes, per-locale catalogues, and `validation.php` / serializer metadata arrays | warmers, `PhpArrayAdapter`: "optimized and preloaded into OPcache memory storage" ([docs](https://symfony.com/doc/current/components/cache/adapters/php_array_cache_adapter.html)) |
| End | all objects freed; DB connections closed unless persistent | none |

### B.2 Container compilation

**Pipeline** (from [KernelTrait](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/KernelTrait.php), [PassConfig](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/PassConfig.php) and [MergeExtensionConfigurationPass](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/MergeExtensionConfigurationPass.php)):

1. The kernel registers each bundle's extension and calls each bundle's `build()`, which adds compiler passes. In 8.1, a bundle can itself be a compiler pass (priority −10000, before optimization).
2. `configureContainer()` loads the config files: YAML, PHP, glob and directory loaders.
3. `compile()` runs the passes in this order:

| Phase | Notable passes (8.1) |
|---|---|
| merge | `MergeExtensionConfigurationPass`: all `prepend()` calls, then each extension's `load()` in an isolated builder |
| before optimization | `ResolveClassPass`, attribute autoconfiguration, `#[AsDecorator]`, `_instanceof` conditionals, env var processors; bundle and app passes (default priority 0) |
| optimization | decorator stacks, child definitions, service subscribers, parameter placeholders, named arguments, `#[Required]`, bindings, service locators, tag decorators, `DecoratorServicePass`, `AutowirePass`, tagged iterators, alias resolution, invalid references, circular-reference and validity checks |
| removing | `RemovePrivateAliasesPass`, `ReplaceAliasByActualDefinitionPass`, `RemoveAbstractDefinitionsPass`, `RemoveUnusedDefinitionsPass`, `InlineServiceDefinitionsPass` |
| after removing | `ResolveHotPathPass`, `ResolveNoPreloadPass`, `RemoveBuildParametersPass` (drops `.`-prefixed build-only parameters) |

Symfony "transforms all of them into PHP and caches them", so the config formats perform identically at runtime ([configuration docs](https://symfony.com/doc/8.1/configuration.html)). Bundle `configure()` and `loadExtension()` run only at compile time ([bundle config docs](https://symfony.com/doc/8.1/bundles/configuration.html)).

**Dump** (`PhpDumper` options set in [KernelTrait::dumpContainer()](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/KernelTrait.php), [PhpDumper](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Dumper/PhpDumper.php)):

- `as_files: true` writes one file per non-inlined service factory into `Container<hash>/`, plus the root class file. The root file also holds the factories of every service tagged `container.hot_path`, whatever `inline_class_loader` is set to ([PhpDumper](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Dumper/PhpDumper.php)). The option has existed since 3.4. In the author's 2017 benchmark on the Standard Edition front page, memory went from 4 MB to 2 MB, with about −1% wall time. A real-app comparison in the same thread found no significant difference ([PR #23678](https://github.com/symfony/symfony/pull/23678), merged as #23741).
- `.container.dumper.inline_factories: true` puts everything in one file instead; the docs say this "could improve performance" with preloading ([performance docs](https://symfony.com/doc/8.1/performance.html)).
- `.container.dumper.inline_class_loader` (in 8.1 it defaults to the debug flag, so it is off in production unless set) makes the dumper emit plain `include_once` calls for service class files, bypassing the autoloader. The `container.hot_path` tag (router, event dispatcher, HTTP kernel, request stack and their dependencies) has two effects. Its up-front `include_once` of the hot-path class files is emitted only when this option is on. Keeping the tagged factories in the root file does not depend on the option ([DI tags](https://symfony.com/doc/8.1/reference/dic_tags.html), [PhpDumper](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Dumper/PhpDumper.php)).
- A `<ContainerClass>.preload.php` file is generated for OPcache preloading (B.3).
- Rebuilds take an `flock`. The directory of the previous container is deleted only on the next dump, because concurrent requests may still be using it.

**Cache directories.**

- `var/cache/<env>`; the container class name contains the environment and a `Debug` suffix, for example `App_KernelDevDebugContainer`.
- `kernel.build_dir` (`APP_BUILD_DIR`) holds read-only artifacts such as the compiled container, for read-only filesystems. `kernel.cache_dir` is writable at runtime. `kernel.share_dir` (in `KernelInterface` since 8.0) is a shared cache directory ([kernel config](https://symfony.com/doc/8.1/reference/configuration/kernel.html), [HttpKernel CHANGELOG](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/HttpKernel/CHANGELOG.md)).
- 8.1 honors `SOURCE_DATE_EPOCH` for reproducible container builds ([kernel config](https://symfony.com/doc/8.1/reference/configuration/kernel.html)).

**Cache warmers** (`kernel.cache_warmer` tag, [DI tags](https://symfony.com/doc/8.1/reference/dic_tags.html)):

- FrameworkBundle 8.1 ships Router, Translations, Validator, Serializer and CachePoolClearer warmers; TwigBundle ships `TemplateCacheWarmer` ([directory](https://github.com/symfony/symfony/tree/8.1/src/Symfony/Bundle/FrameworkBundle/CacheWarmer)). DoctrineBundle warms ORM proxy classes; Doctrine ORM 3.4+ can use native lazy objects instead of generated proxies (B.4).
- `warmUp()` returns files and classes to preload; the kernel appends them to the preload file.
- A warmer marked optional (`isOptional()`) can be skipped. After a rebuild during a request, the kernel runs only the required warmers, unless the cache and build dirs differ ([Kernel::initializeContainer()](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/HttpKernel/Kernel.php)).
- "If your cache warmer fails … Symfony won't try to execute it again for the next requests."

**Debug-mode freshness checks:**

- `ConfigCache` writes a `.meta` file with the serialized resources that were tracked while building ([ResourceCheckerConfigCache](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/ResourceCheckerConfigCache.php)). Since 7.2 a JSON copy is written as well.
- Resource types include files, directories, globs, class existence, file existence, Composer state, and `ReflectionClassResource`, which tracks each service class's public and protected signature ([JoliCode 2020](https://jolicode.com/blog/battle-log-a-deep-dive-in-symfony-stack-in-search-of-optimizations-2-n)). Routing has its own `ConfigCache`, which the matcher and the generator each check ([Router](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Routing/Router.php)).
- In debug mode, the kernel checks freshness before using the cached container and rebuilds it if anything changed. The result is memoized in a static, so it happens on every request under FPM and once per process in a worker. In production nothing is checked ([KernelTrait](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/KernelTrait.php)).
- 7.2 added `SYMFONY_DISABLE_RESOURCE_TRACKING` to skip tracking entirely or for selected resource types ([HttpKernel CHANGELOG](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/HttpKernel/CHANGELOG.md), [Config CHANGELOG](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/CHANGELOG.md)).
- Debug mode also dumps the container as XML for the `debug:*` commands. In very large apps this takes "up to a few seconds" and produces about 20 MB; `debug.container.dump: false` turns it off (6.3, [blog](https://symfony.com/blog/new-in-symfony-6-3-performance-improvements)).

### B.3 PHP code-loading costs and their mitigations

| Mechanism | What it does | Limits and notes |
|---|---|---|
| Composer PSR-4 | Maps a class to a candidate path and checks the filesystem ([docs](https://getcomposer.org/doc/articles/autoloader-optimization.md)) | stat calls; misses also fall back to the filesystem |
| `-o` optimized classmap | Turns PSR rules into one classmap array, cached by OPcache | misses still go to PSR-4 |
| `-a` authoritative classmap | Anything not in the classmap does not exist | classes generated at runtime cannot be autoloaded; recommended by Symfony with `--no-dev` ([performance docs](https://symfony.com/doc/8.1/performance.html)) |
| `--apcu` | Caches hits and misses in APCu | cannot be combined with `-a` |
| OPcache | Keeps compiled opcodes in shared memory | Symfony recommends `memory_consumption=256`, `max_accelerated_files=32531`, `interned_strings_buffer=32` (FQCN-heavy), and `validate_timestamps=0` in production. That last setting requires resetting OPcache on every deploy, and the CLI and web servers have separate OPcaches ([performance docs](https://symfony.com/doc/8.1/performance.html)) |
| Inheritance cache (PHP 8.1) | Persists linked classes, so class data is no longer copied from shared memory and relinked on every request | Symfony Demo, 1000 requests without JIT: 20.87 s → 18.43 s; with preloading: 17.14 s → 17.01 s ([php-src #6627](https://github.com/php/php-src/pull/6627)). PHP 8.1 overall: "23.0% Symfony Demo speedup" vs 8.0 ([PHP 8.1 release](https://www.php.net/releases/8.1/en.php)) |
| Preloading (PHP 7.4+) | `opcache.preload` runs a script at server start; the classes it loads are available to all requests. Symfony generates `var/cache/prod/App_KernelProdContainer.preload.php` (since 4.4) and Flex adds `config/preload.php`. `container.preload` and `container.no_preload` tags tune the list ([performance docs](https://symfony.com/doc/8.1/performance.html), [blog 4.4](https://symfony.com/blog/new-in-symfony-4-4-preloading-symfony-applications-in-php-7-4)) | Changing preloaded files requires a server restart, and `opcache_reset()` does not reload them. Only fully linkable classes are preloaded. It "will not be compatible with servers that host multiple applications" ([RFC](https://wiki.php.net/rfc/preload)); "Preloading is not supported on Windows"; it raises baseline memory ([manual](https://www.php.net/manual/en/opcache.preloading.php)) |
| realpath cache | Caches path resolution | `realpath_cache_size=4096K`, `ttl=600` recommended; disabled when `open_basedir` is set ([performance docs](https://symfony.com/doc/8.1/performance.html)) |
| deepclone extension | Restores objects from PHP cache files and copies the container during compilation | the polyfill fallback is "several times slower" (8.1 [performance docs](https://symfony.com/doc/8.1/performance.html)) |
| JIT | PHP 8.0: "Typical application performance is on par with PHP 7.4" ([PHP 8.0 release](https://www.php.net/releases/8.0/en.php)); PHP 8.4 has a new JIT built on the IR framework ([PHP 8.4 release](https://www.php.net/releases/8.4/en.php)) | not listed in Symfony's performance checklist |

**Files loaded per request.** Blackfire measured the Symfony 5.1 demo on PHP 7.4 (2020-09): 626 calls to `Composer\Autoload\includeFile` and 676 to `ClassLoader::loadClass` per request without preloading, versus 162 and 170 with preloading ([Blackfire](https://blog.blackfire.io/php-preloading-and-performance-impact.html)). Nicolas Grekas (2020-04): "A typical app spends 15% loading code" ([slides](https://speakerdeck.com/nicolasgrekas/preloading-and-symfony-a-love-story)). Tideways (2025-07): "In a typical Symfony or Shopware app, autoloading takes around 10–16ms". The same post suggests preloading mainly for apps that already respond in under about 100–200 ms, and calls the relative gain for slower apps negligible ([Tideways](https://tideways.com/profiler/blog/should-you-use-opcache-preloading-in-your-php-app)). No newer published count of files loaded per request for Symfony 7 or 8 was found.

### B.4 Lazy instantiation

PHP-FPM constructs objects per request, so an unused but injected dependency costs on every request. Symfony's ways to avoid that:

- **Lazy services.** Set `lazy: true` or use the `#[Lazy]` attribute, on the service or on a single argument ([docs](https://symfony.com/doc/8.1/service_container/lazy_services.html)).
- **Service closures and service locators.** The consumer controls when, or whether, a service is created.

Implementation history:

| Version | Mechanism |
|---|---|
| ≤ 6.1 | ocramius/proxy-manager (later the friendsofphp LTS fork) generated proxy classes |
| 6.2 (2022) | VarExporter `LazyGhostTrait` / `LazyProxyTrait` ([blog](https://symfony.com/blog/revisiting-lazy-loading-proxies-in-php)) |
| 7.3 (2025-05) | on PHP ≥ 8.4, lazy services use PHP's native lazy objects ([blog](https://symfony.com/blog/new-in-symfony-7-3-dx-improvements-part-2)); both traits are deprecated ([VarExporter docs](https://symfony.com/doc/7.3/components/var_exporter.html)) |
| 8.x (PHP ≥ 8.4 required) | `LazyServiceDumper` emits `new \ReflectionClass(...)->newLazyGhost(...)`, or `newLazyProxy(...)`. Generated proxy classes remain for interfaces and abstract classes (including `proxy`-tag, interface-restricted proxies) and for classes that extend an internal PHP class. VarExporter 8.0 removed `LazyGhostTrait` and `LazyProxyTrait` ([source](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/LazyProxy/PhpDumper/LazyServiceDumper.php), [ProxyHelper](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/VarExporter/ProxyHelper.php), [VarExporter CHANGELOG](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/VarExporter/CHANGELOG.md)) |

The PHP 8.4 lazy objects RFC (Le Blanc, Grekas; 2024-06) motivates the feature with DI containers and ORMs: userland laziness "is complex, limited, and can have a significant performance impact" ([RFC](https://wiki.php.net/rfc/lazy-objects)). PHP 8.4 reached GA on 2024-11-21 ([php.net news](https://www.php.net/archive/2024.php#2024-11-21-4)). Doctrine ORM 3.4 (2025-06) added native lazy objects as an opt-in (`enableNativeLazyObjects(true)`), and 3.5 deprecated not using them on PHP 8.4+; ORM 4.0 will require them ([Doctrine 3.4 release](https://www.doctrine-project.org/2025/06/28/orm-3.4.0-released.html), [UPGRADE.md, "Upgrade to 3.5"](https://github.com/doctrine/orm/blob/3.8.x/UPGRADE.md)).

### B.5 Long-running runtimes and the reset problem

**The Runtime component** (5.3+) decouples the front controller from the server: `public/index.php` returns a closure that builds the kernel, and a runtime-specific runner drives it ([docs](https://symfony.com/doc/8.1/components/runtime.html)).

| Runtime | How Symfony runs on it | What resets between requests |
|---|---|---|
| FrankenPHP worker mode | Built into symfony/runtime since 7.4: when `FRANKENPHP_WORKER` is set, `SymfonyRuntime` picks `FrankenPhpWorkerRunner`. It loops over `frankenphp_handle_request()`, then calls `gc_collect_cycles()` and `memory_reset_peak_usage()`, and restarts the worker after `FRANKENPHP_LOOP_MAX` (or the `worker_loop_max` runtime option) requests: default 500, and 0 or a negative value never restarts ([runner](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Runtime/Runner/FrankenPhpWorkerRunner.php), [SymfonyRuntime](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Runtime/SymfonyRuntime.php), [CHANGELOG](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Runtime/CHANGELOG.md)) | kernel reused by default; `FRANKENPHP_RESET_KERNEL=1` (8.1) clones the kernel after each request, booting from the cached container, at "a noticeable performance cost" ([docs](https://symfony.com/doc/8.1/components/runtime.html)) |
| RoadRunner (Go) | baldinof/roadrunner-bundle 3.5 worker; its Composer constraint accepts RoadRunner 2023.1 through 3.0 ([README](https://github.com/Baldinof/roadrunner-bundle), [composer.json](https://github.com/Baldinof/roadrunner-bundle/blob/3.x/composer.json)) | kernel and container kept between requests. Reboot strategies: `on_exception` (default, with allow-listed exception classes), `always`, `max_jobs` (with dispersion), `memory` ([Configuration](https://github.com/Baldinof/roadrunner-bundle/blob/3.x/src/DependencyInjection/Configuration.php)). The Doctrine integration clears managers and checks connections after each request |
| Swoole / OpenSwoole | `runtime/swoole` 1.0 with `APP_RUNTIME=Runtime\Swoole\Runtime` ([README](https://github.com/php-runtime/swoole)) | Symfony's resetter mechanism |

**What worker mode saves:** autoloading and including after warm-up, kernel boot, container creation, building long-lived services, and reconnecting.

**What worker mode adds:** state that outlives the request.
- **Symfony's resetter.** Services implementing `ResetInterface` are autoconfigured with the `kernel.reset` tag ([ServicesBundle](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/ServicesBundle.php)). The `services_resetter` service calls their `reset()` methods. It only touches services that were already created (`IGNORE_ON_UNINITIALIZED_REFERENCE`) and skips uninitialized lazy objects. 8.1 can also reset non-shared services, tracked in a `WeakMap` ([ServicesResetter](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/ServicesResetter.php), [ResettableServicePass](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/ResettableServicePass.php), [DI tags](https://symfony.com/doc/8.1/reference/dic_tags.html)).
- **When the reset runs.** `Kernel::boot()` runs it at the start of the next main request, not at the end of the current one ([Kernel](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/HttpKernel/Kernel.php)).
- **Doctrine.** DoctrineBundle's registry `reset()` clears open entity managers and recreates managers that were closed by an exception ([Registry](https://github.com/doctrine/DoctrineBundle/blob/3.4.x/src/Registry.php)).
- **Knowing the mode.** `kernel.runtime_mode` (`APP_RUNTIME_MODE`, for example `web=1&worker=1`) tells services which mode they run in (6.4+). `FrankenPhpWorkerRunner` sets `web=1&worker=1`, or `web=1&worker=2` when `FRANKENPHP_RESET_KERNEL` is on ([runner](https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Runtime/Runner/FrankenPhpWorkerRunner.php)).
- **FrankenPHP's own caveats.** Static variables and class static properties are shared between requests on the same thread, `$_ENV` is not reset, and "many libraries and legacy code still leak memory", hence `MAX_REQUESTS` restarts ([worker docs](https://frankenphp.dev/docs/worker/)). FrankenPHP 1.13.5 (2026-11-05) narrowed the state its engine resets between requests to state built from the HTTP request (superglobals except `$_ENV`, body, headers and output, session). The same release fixed a worker-mode leak in which destructors of objects from the previous request, including session objects, ran while the next client's output was active, sending output and cookies to the wrong client (GHSA-8qcf-v46r-g2mc) ([releases](https://github.com/php/frankenphp/releases)).

### B.6 Measurements

Each row comes from a different setup and hardware, so compare within a row, not across rows.

| Date | Setup | Result | Source |
|---|---|---|---|
| 2017-02 | Hello World, PHP 5.6 + OPcache, Symfony 3.0 | 131.5 req/s, 2.18 MB peak; Slim 3.0: 550 req/s, 0.61 MB | [kenjis benchmark](https://github.com/kenjis/php-framework-benchmark) |
| 2017-07 | Symfony 3.4 `as_files` container, author's benchmark on the Standard Edition front page | memory 4 MB → 2 MB; wall time about −1%; a real-app comparison in the same thread showed no significant difference | [PR #23678](https://github.com/symfony/symfony/pull/23678) (merged as #23741) |
| 2018-10 | preloading RFC, Zend Framework 1 and 2 reference apps | ZF1 hello world 2650 → 3620 req/s; ZF2 test app 670 → 1300 req/s | [RFC](https://wiki.php.net/rfc/preload) |
| 2020-01 | dev mode in Docker/Alpine | `GlobResource` freshness check was 40–47% of a page; Doctrine annotations: 10,951 `filemtime` calls for 96 files | [JoliCode](https://jolicode.com/blog/battle-log-a-deep-dive-in-symfony-stack-in-search-of-optimizations-2-n) |
| 2020-04 | Twig Hello World, PHP 7.4.5 | 360 req/s → 560 with preloading (+55%) → 630 when warmed cache files are also preloaded (+75%) | [Grekas slides](https://speakerdeck.com/nicolasgrekas/preloading-and-symfony-a-love-story) |
| 2020-09 | Symfony 5.1 demo, PHP 7.4 | autoload includes per request: 626 → 162 with preloading | [Blackfire](https://blog.blackfire.io/php-preloading-and-performance-impact.html) |
| 2021-02 | Symfony Demo, 1000 requests, no JIT | inheritance cache −11.7%; with it, preloading adds only 7.7% (18.43 → 17.01 s) | [php-src #6627](https://github.com/php/php-src/pull/6627) |
| 2023-05 | very large app, debug mode | XML container dump up to a few seconds and about 20 MB; `InlineServiceDefinitionsPass` −58% after optimization | [Symfony 6.3 blog](https://symfony.com/blog/new-in-symfony-6-3-performance-improvements) |
| 2025-09 | raw PHP Hello World, PHP 8.4 | nginx + FPM 18,479 req/s vs FrankenPHP classic mode 18,404 req/s (no worker) | [Tideways](https://tideways.com/profiler/blog/testing-if-franken-php-classic-mode-is-faster-and-more-scalable-than-php-fpm) |
| undated (PHP 8.3) | Sylius API product endpoint, 2 vCPU, 100 connections | FPM 21.6 req/s; FrankenPHP classic (threads) 20.3; worker 57.7 (2.7x); p50 4.54 s → 1.65 s | [sylius-benchmarks](https://soyuka.github.io/sylius-benchmarks) |
| 2026-09 | Symfony 7.4.18 shop, PHP 8.4.25, FrankenPHP 1.12.7 | local single product read 12 ms (FPM) vs 2 ms (worker); Fly.io scenario +14% total requests (bcrypt-bound login dominates); product page p50 2.7x faster | [VoltTest](https://volt-test.com/blog/symfony-load-testing) |

No published measurement of container compile time (`cache:warmup`) was found for typical Symfony 7 or 8 apps.

### B.7 Attribution: PHP runtime vs composition model

"Intrinsic" means a composition system needs the work in some form regardless of language: resolving which contribution wins, merging layered configuration, building the dependency graph. "PHP" means the mechanism exists because code is interpreted, loaded per request and discarded after each request (B.1). A cell naming both splits the mechanism between the two; "intrinsic choice" marks a design decision that PHP's runtime does not force.

**Table B.7 (analysis).** The "Exists because of" column is this document's own attribution, reasoned from the mechanisms in the sections named in the first column; the attribution itself is not taken from a Symfony, PHP or third-party source, although some of the reasons cite one. Each cell gives the category, then the reason. The cost column summarizes facts sourced in those sections.

| Symfony mechanism | Exists because of (analysis) | Runtime cost in PHP (prod unless noted) |
|---|---|---|
| Config tree normalize/merge/validate, prepend (A.5) | intrinsic: bundle defaults, other bundles' prepends, app files and env files set the same keys, so they must be merged and validated in some form whatever the language | none per request; compile time only |
| Compiler passes: autowiring, decoration, tags, locators, unused-service removal (B.2) | intrinsic: choosing the service for each dependency, stacking decorators and collecting tagged services is graph resolution that any container with these features does; removal and inlining are partly PHP-driven, to shrink per-request work | none per request |
| Dumping the container to PHP code; `as_files`, `inline_factories`, `hot_path` (B.1, B.2) | PHP: there is no persistent process or native code, so the resolved graph must be reloaded on each request; file splitting trades file count against memory | include from OPcache; one container instance plus each used service per request |
| Env var placeholders resolved at runtime (A.5) | intrinsic: one compiled container serves several deployments (build once, deploy many), so deployment values stay open until runtime | resolution once per request (per process in workers) |
| Debug resource tracking and rebuild during a request (B.2) | PHP: there is no separate build step, so the "build" happens lazily in the request path | dev only: stat calls per request; measured 40–47% of a dev page in one 2020 Docker setup; in very large apps the debug XML dump alone took up to a few seconds (B.2) |
| Cache warmers: routes, Twig, translations, metadata (B.2) | intrinsic: compiling declarative resources ahead of time means none is parsed at runtime; PHP: the output is stored as PHP arrays and classes so that OPcache keeps it in shared memory | include per request; zero parsing |
| Twig namespace path search, `templates/bundles` override (A.2) | intrinsic: a layered override needs a lookup that picks one file per template name | `is_file` probes per distinct template name, memoized per request under FPM |
| Shopware hierarchy-dependent compile cache and memoized `TemplateFinder` (A.8) | intrinsic: per-tenant or per-theme layering yields different artifacts | one compiled-template set per hierarchy; thousands of `find()` calls per page are served from a per-request memo |
| Translation catalogue per locale (A.3) | intrinsic: several sources supply messages for the same id, so a merge with a precedence rule is needed; storing the result as PHP falls under the cache-warmer row | include one PHP file per locale used |
| `assets:install`, AssetMapper compile, theme SCSS compile (A.4, A.8) | intrinsic: web assets need stable public URLs, and SCSS needs a build step | none at runtime when compiled; AssetMapper serves on the fly in dev |
| Flex recipes writing app-owned config, routes, importmap, controllers.json (A.4–A.6) | intrinsic choice: PHP's runtime does not require it; installing a package writes files the app then owns, and editing them is the override path | none |
| Composer classmap, `-a`, APCu autoloader (B.3) | PHP: there is no linker; classes are found at runtime | hash lookup plus include per class used |
| OPcache, `validate_timestamps=0`, realpath cache tuning (B.3) | PHP: without OPcache, PHP loads and parses scripts on each request ([manual](https://www.php.net/manual/en/book.opcache.php)); the realpath cache saves repeated path resolution | shared memory lookup per file; stat calls unless timestamp checks are off |
| Preloading and the generated preload file (B.3) | PHP: without it, each request includes every class it uses through the autoloader; preloading loads the classes in the preload list once at server start | none for preloaded classes; higher baseline memory; restart per deploy; not on Windows |
| `.env.local.php` dump, `*.bundles.php` (B.1) | PHP: no process outlives a request, so parsing the `.env` files and reflecting over `#[RequiredBundle]` would repeat on every request | include |
| Lazy services, ghosts, closures, locators (B.4) | intrinsic: deferring construction to first use is a container feature in any language; PHP amplifies its weight, because every object is built per request | ghost creation and initializer on first access (native since PHP 8.4) |
| `ResetInterface`, `kernel.reset`, `services_resetter` (B.5) | intrinsic: any long-lived container that holds request state needs scoping or reset; in PHP it appears only when leaving shared-nothing | loop over created resettable services per request |
| Kernel reboot strategies, worker restart after N requests, `FRANKENPHP_RESET_KERNEL` (B.5) | PHP: libraries written for shared-nothing may leak memory or keep static state across requests, so workers reboot or restart to bound the damage | a full kernel boot per reboot, amortized over N requests; with `FRANKENPHP_RESET_KERNEL`, a kernel boot from the cached container on every request |

---

## Sources

**Versions and release data**

- <https://symfony.com/releases.json> (also https://symfony.com/releases/8.1.json)
- <https://www.php.net/releases/index.php?json&max=3&version=8>
- <https://www.php.net/archive/2024.php#2024-11-21-4>
- <https://repo.packagist.org/> (p2 metadata for composer/composer, twig/twig, shopware/core, drupal/core, sylius/sylius, sylius/theme-bundle, sylius/twig-hooks, symfony/stimulus-bundle, doctrine/orm, spiral/roadrunner, runtime/swoole)
- <https://github.com/php/frankenphp/releases>, <https://github.com/roadrunner-server/roadrunner/releases>

**Symfony documentation (8.1)**

- <https://symfony.com/doc/8.1/bundles/override.html>
- <https://symfony.com/doc/8.1/translation.html> (source: `translation.rst` in symfony/symfony-docs; the bundle-priority sentence was checked on the branches 4.4, 5.4, 6.0–6.4, 7.0–7.4, 8.0 and 8.1, and is present in 6.4 and 7.2–8.1)
- <https://symfony.com/doc/8.1/bundles/best_practices.html>
- <https://symfony.com/doc/8.1/bundles/configuration.html>
- <https://symfony.com/doc/8.1/bundles/prepend_extension.html>
- <https://symfony.com/doc/8.1/components/config/definition.html>
- <https://symfony.com/doc/8.1/configuration.html>
- <https://symfony.com/doc/8.1/configuration/env_var_processors.html>
- <https://symfony.com/doc/8.1/setup/upgrade_minor.html>
- <https://symfony.com/doc/8.1/routing.html>
- <https://symfony.com/doc/8.1/form/form_themes.html>
- <https://symfony.com/doc/8.1/controller/error_pages.html>
- <https://symfony.com/doc/8.1/doctrine/resolve_target_entity.html>
- <https://symfony.com/doc/8.1/frontend/asset_mapper.html>
- <https://symfony.com/doc/8.1/frontend.html>
- <https://symfony.com/doc/8.1/frontend/create_ux_bundle.html>
- <https://symfony.com/doc/8.1/performance.html>
- <https://symfony.com/doc/8.1/reference/dic_tags.html>
- <https://symfony.com/doc/8.1/service_container/lazy_services.html>
- <https://symfony.com/doc/8.1/components/runtime.html>
- <https://symfony.com/doc/8.1/reference/configuration/kernel.html>
- <https://symfony.com/doc/current/components/cache/adapters/php_array_cache_adapter.html>
- <https://symfony.com/bundles/StimulusBundle/current/index.html> (source: https://github.com/symfony/ux/blob/3.x/src/StimulusBundle/doc/index.rst)
- <https://symfony.com/bundles/ux-chartjs/current/index.html>
- <https://github.com/symfony/recipes/blob/main/symfony/web-profiler-bundle/8.1/config/routes/web_profiler.yaml>

**Symfony source (branch 8.1)**

- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/TwigBundle/DependencyInjection/TwigExtension.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/FrameworkExtension.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/DependencyInjection/Configuration.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/Command/AssetsInstallCommand.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/AssetMapper/AssetMapperRepository.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Translation/MessageCatalogue.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Translation/Translator.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Bundle/FrameworkBundle/Translation/Translator.php> (this file, `FrameworkExtension.php`, the component `Translator.php` and `MessageCatalogue.php` were also read on the `6.4` and `7.4` branches for A.3)
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Translation/LocaleFallbackProvider.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/Definition/PrototypedArrayNode.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/Definition/BaseNode.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/Resource/GlobResource.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Loader/YamlFileLoader.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/MergeExtensionConfigurationPass.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/PassConfig.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/KernelTrait.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/HttpKernel/Kernel.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Dumper/PhpDumper.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/ResourceCheckerConfigCache.php>
- <https://github.com/symfony/symfony/tree/8.1/src/Symfony/Bundle/FrameworkBundle/CacheWarmer>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Routing/Router.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Routing/RouteCollection.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Console/DependencyInjection/AddConsoleCommandPass.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/EventDispatcher/DependencyInjection/RegisterListenersPass.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Serializer/Mapping/Loader/LoaderChain.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Serializer/Mapping/AttributeMetadata.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/LazyProxy/PhpDumper/LazyServiceDumper.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/VarExporter/ProxyHelper.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/VarExporter/CHANGELOG.md>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Kernel/ServicesBundle.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/ServicesResetter.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/Compiler/ResettableServicePass.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Runtime/Runner/FrankenPhpWorkerRunner.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Runtime/SymfonyRuntime.php>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Runtime/CHANGELOG.md>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/HttpKernel/CHANGELOG.md>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/Config/CHANGELOG.md>
- <https://github.com/symfony/symfony/blob/8.1/src/Symfony/Component/DependencyInjection/CHANGELOG.md>
- <https://twig.symfony.com/doc/3.x/api.html>
- <https://github.com/twigphp/Twig/blob/3.x/src/Loader/FilesystemLoader.php>

**Symfony blog and history**

- <https://symfony.com/blog/new-in-symfony-3-4-improved-the-overriding-of-templates>
- <https://symfony.com/blog/new-in-symfony-3-4-deprecated-bundle-inheritance>
- <https://symfony.com/blog/new-in-symfony-4-4-preloading-symfony-applications-in-php-7-4>
- <https://symfony.com/blog/new-in-symfony-6-3-performance-improvements>
- <https://symfony.com/blog/new-in-symfony-7-3-dx-improvements-part-2>
- <https://symfony.com/blog/new-in-symfony-7-4-deprecated-xml-configuration>
- <https://symfony.com/blog/new-in-symfony-7-4-better-php-configuration>
- <https://symfony.com/blog/revisiting-lazy-loading-proxies-in-php>
- <https://symfony.com/doc/7.3/components/var_exporter.html>
- <https://github.com/symfony/symfony/pull/23678>
- <https://github.com/symfony/symfony-docs/pull/20652> ("[Translation] Explain how translation messages are merged among bundles", base `6.4`, merged 2025-04-01; commits ac4a5f7 and 6fd2b0e)

**Shopware (6.7; source tag v6.7.16.2)**

- <https://developer.shopware.com/docs/guides/plugins/themes/add-theme-inheritance.html>
- <https://developer.shopware.com/docs/guides/plugins/themes/theme-configuration.html>
- <https://developer.shopware.com/docs/guides/plugins/plugins/storefront/override-existing-javascript.html>
- <https://developer.shopware.com/docs/guides/plugins/plugins/storefront/add-custom-javascript.html>
- <https://developer.shopware.com/docs/guides/plugins/plugins/storefront/styling/add-custom-styling.html>
- <https://developer.shopware.com/docs/v6.6/guides/plugins/themes/add-css-js-to-theme.html>
- <https://developer.shopware.com/docs/guides/plugins/plugins/administration/module-component-management/customizing-components.html>
- <https://developer.shopware.com/docs/concepts/framework/translations/extension-points>
- <https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Adapter/Twig/TemplateFinder.php>
- <https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Adapter/Twig/TokenParser/ExtendsTokenParser.php>
- <https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Adapter/Twig/NamespaceHierarchy/BundleHierarchyBuilder.php>
- <https://github.com/shopware/shopware/blob/v6.7.16.2/src/Core/Framework/Bundle.php>
- <https://github.com/shopware/shopware/blob/v6.7.16.2/src/Storefront/Theme/Twig/ThemeInheritanceBuilder.php>
- <https://github.com/shopware/shopware/blob/v6.7.16.2/src/Storefront/Theme/Twig/ThemeNamespaceHierarchyBuilder.php>

**Drupal (11.x)**

- <https://www.drupal.org/docs/develop/theming-drupal/adding-assets-css-js-to-a-drupal-theme-via-librariesyml>
- <https://www.drupal.org/node/2497313>
- <https://api.drupal.org/api/drupal/core!lib!Drupal!Core!Render!theme.api.php/group/themeable/11.x>
- <https://api.drupal.org/api/drupal/core!lib!Drupal!Core!Render!theme.api.php/function/hook_library_info_alter/11.x>
- <https://www.drupal.org/node/2796797>
- <https://www.drupal.org/docs/develop/theming-drupal/creating-sub-themes>
- <https://www.drupal.org/docs/develop/theming-drupal/twig-in-drupal/twig-template-naming-conventions>
- <https://www.drupal.org/docs/develop/theming-drupal/using-single-directory-components/creating-a-single-directory-component>
- <https://www.drupal.org/node/3301716>

**Sylius (2.3)**

- <https://github.com/Sylius/SyliusThemeBundle/blob/master/docs/important_changes.md>
- <https://github.com/Sylius/SyliusThemeBundle/blob/master/docs/your_first_theme.md>
- <https://github.com/Sylius/SyliusThemeBundle/blob/master/docs/theme_inheritance.md>
- <https://github.com/Sylius/Stack/blob/main/docs/twig-hooks/getting-started.md>
- <https://github.com/Sylius/Stack/blob/main/docs/twig-hooks/advanced/overriding-hookables.md>
- <https://github.com/Sylius/Stack/blob/main/docs/twig-hooks/autoprefixing-feature.md>
- <https://github.com/Sylius/Stack/blob/main/src/TwigHooks/src/DependencyInjection/Configuration.php>
- <https://github.com/Sylius/Sylius-Standard/blob/2.3/config/packages/_sylius.yaml>
- <https://github.com/Sylius/Sylius/blob/2.3/src/Sylius/Bundle/ShopBundle/Resources/config/app/config.yml>
- <https://github.com/Sylius/Sylius/blob/2.3/src/Sylius/Bundle/ShopBundle/DependencyInjection/SyliusShopExtension.php>

**PHP, Composer, Doctrine**

- <https://www.phpinternalsbook.com/php7/extensions_design/php_lifecycle.html>
- <https://getcomposer.org/doc/articles/autoloader-optimization.md>
- <https://www.php.net/manual/en/book.opcache.php>
- <https://wiki.php.net/rfc/preload>
- <https://www.php.net/manual/en/opcache.preloading.php>
- <https://github.com/php/php-src/pull/6627>
- <https://www.php.net/releases/8.0/en.php>
- <https://www.php.net/releases/8.1/en.php>
- <https://www.php.net/releases/8.4/en.php>
- <https://wiki.php.net/rfc/lazy-objects>
- <https://www.doctrine-project.org/2025/06/28/orm-3.4.0-released.html>
- <https://github.com/doctrine/orm/blob/3.8.x/UPGRADE.md>
- <https://github.com/doctrine/DoctrineBundle/blob/3.4.x/src/Registry.php>

**Runtimes**

- <https://frankenphp.dev/docs/worker/>
- <https://github.com/php/frankenphp/releases>
- <https://github.com/Baldinof/roadrunner-bundle> (also its `composer.json` and `src/DependencyInjection/Configuration.php` on the `3.x` branch)
- <https://github.com/php-runtime/swoole>

**Measurements**

- <https://github.com/kenjis/php-framework-benchmark>
- <https://jolicode.com/blog/battle-log-a-deep-dive-in-symfony-stack-in-search-of-optimizations-2-n>
- <https://speakerdeck.com/nicolasgrekas/preloading-and-symfony-a-love-story>
- <https://blog.blackfire.io/php-preloading-and-performance-impact.html>
- <https://tideways.com/profiler/blog/testing-if-franken-php-classic-mode-is-faster-and-more-scalable-than-php-fpm>
- <https://tideways.com/profiler/blog/should-you-use-opcache-preloading-in-your-php-app>
- <https://soyuka.github.io/sylius-benchmarks>
- <https://volt-test.com/blog/symfony-load-testing>
