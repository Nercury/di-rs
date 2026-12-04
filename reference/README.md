# Reference

This directory holds the facts the code does not state: research findings, verified behaviour, and how the repository is organised.

## Repository layout

- `plans/`: work that is not done yet. [`plans/tracking.md`](../plans/tracking.md) is the entry point. A plan file is deleted once its work has become code or reference.
- `reference/`: this directory.
- `research/<name>/`: research builds. Each is a small standalone Cargo workspace that demonstrates or checks one idea on a real toolchain. Its commands are in the crate-level doc comment of its primary crate. Findings are recorded here, not in the builds.
- Code comments describe the code. No plans or worklogs; git history is the worklog.

All research here was done on 2026-11-25 with Rust stable 1.100.0 and nightly 1.102.0 on x86_64-pc-windows-msvc. Results tied to a toolchain or crate version say so.

## Start here

[`gap-analysis.md`](gap-analysis.md) maps Symfony's composition concepts onto what Rust offers today and lists what no Rust tool does well.

## Documents

| Document | Covers |
|---|---|
| [symfony-composition.md](symfony-composition.md) | Components vs bundles. The bundle registry and required bundles. Flex recipes. Bridges, contracts and wiring that switches on when a package is present. Tags, autoconfiguration, decoration. Symfony's DI container. A Spring Boot comparison. A catalog of composition concepts. |
| [symfony-assets-and-performance.md](symfony-assets-and-performance.md) | Resources bundles ship (templates, translations, assets, config, routes) and how apps override or extend them, including Shopware, Drupal and Sylius. Container compilation. PHP runtime costs and the caching that hides them. Which mechanisms exist because of PHP and which belong to the composition model. |
| [rust-web-minimal-frameworks.md](rust-web-minimal-frameworks.md) | axum, actix-web, poem, salvo, ntex and others: modularity, state/DI, failure modes, a gap table against Symfony. |
| [rust-web-integrated-frameworks.md](rust-web-integrated-frameworks.md) | Rocket, Loco, Pavex, Cot, summer-rs (spring-rs), Leptos, Dioxus, autumn-web and others: the same questions and a gap table. |
| [rust-ecosystem.md](rust-ecosystem.md) | DI crates. Cross-crate registration (linkme, inventory). Dynamic and WASM plugins. The contracts layer. Config layering. Assets, templates, translations, slots. Events. Cargo as a composition tool. |
| [rust-language-features.md](rust-language-features.md) | What stable 1.100 and nightly 1.102 allow for async, errors, Send/Sync, type-level registries and diagnostics, plus a cost model. |
| [desktop-and-non-web.md](desktop-and-non-web.md) | Bevy, Tauri, Zed/GPUI, GUI toolkits, CLI, embedded; IDE and desktop platforms outside Rust; where ownership-scoped DI fits. |
| [di-0.2.md](di-0.2.md) | Behaviour and verified defects of the old 0.2 crate, which the new core replaced. |
| [attach-candidates.md](attach-candidates.md) | Four candidate designs for a mod attached to one parent, measured on one scenario and judged for cost, mod-author fit and the problems that come next. |
| [attach-design.md](attach-design.md) | The design the crate now holds, combined from those candidates: its measured cost, verified behaviour, limits, how it moved from research build to crate, and what compiled probes showed for islands, joins, errors, async and keys. |
| [onboarding.md](onboarding.md) | How developers from other ecosystems find and judge a Rust DI crate: crates.io search mechanics and results, DI crates' metadata, forum threads, the outcomes each ecosystem expects with its vocabulary, how each is met in plain Rust and by `di` today, and docs.rs/crates.io discoverability features. |
| [use-cases.md](use-cases.md) | `di` used in axum, Bevy, egui and clap: where it solves a real problem, where plain framework code is as good or better, and the gaps each example hit, counted across the four. |
| [registration-signature.md](registration-signature.md) | Four candidate registration signatures compiled against the editor scenario while fallible, async, shared and disabled mods were added: lines changed per crate, the cost of erased errors and additive methods, and plugin types against identity for functions. |

## Research builds

| Build | What it checks |
|---|---|
| [legacy-0.2-defects](../research/legacy-0.2-defects) | The old 0.2 crate (a copy is kept in the build): soundness, duplicate bridges, bridge lifetimes, deadlocks, the poison cascade, zombies after failed creates, drop order. |
| [poc-2015](../research/poc-2015) | The 2015 proof of concept on edition 2024. Thread safety through marker bounds without `unsafe`. Ways to make a scope `Sync`. An allocation baseline. |
| [registration](../research/registration) | linkme and inventory across crates on Windows MSVC: which crates get linked, order, LTO. Runtime bridges. Cargo features as bridges. Explicit registration. |
| [bevy-plugins](../research/bevy-plugins) | Bevy 0.20: plugin lifecycle and dependencies, missing resources, required components, hooks and observers, relationships, bridge analogs, build cost. |
| [axum-composition](../research/axum-composition) | Composing independent feature crates in axum 0.8: glue per feature, failure modes, bridge options, async state construction. |
| [asset-overrides](../research/asset-overrides) | Feature resources: a layered resolver, rust-embed and include_dir, linkme asset slices, minijinja multi-level inheritance, askama's limits, links metadata, dev-loop cost. |
| [language-probes](../research/language-probes) | Single-file probes of language features on stable vs nightly: async traits, dyn compatibility, AsyncFn, type erasure, specialization, diagnostics, the never type, GATs, const generics, the allocator API, Polonius, froodi diagnostics. |
| [manifest-registration](../research/manifest-registration) | Whether adding a dependency alone can register a feature: link lines generated by `build.rs`, and descriptors passed through links metadata. |
| [translations](../research/translations) | Per-key override of Fluent catalogues across feature crates, locale fallback, and how i18n crates compare. |
| [template-slots](../research/template-slots) | Named hooks that several features contribute to, with priorities and replacement by name (minijinja). |
| [config-protocol](../research/config-protocol) | Symfony's config protocol with Rust crates: per-feature schemas, prepend, layered merge, validation, a reference dump. |
| [attach-lean-erased](../research/attach-lean-erased), [attach-components](../research/attach-components), [attach-embedded-slot](../research/attach-embedded-slot), [attach-static](../research/attach-static) | Four candidate designs for single-parent attach on one shared scenario (a core crate, four mod crates, an app), each with the same checks and measurements. |
| [attach-judging](../research/attach-judging) | The three judges' harnesses and probes for those candidates: a uniform measurement harness and attack probes (`audit`), extra mods and provoked mistakes (`author`), and compiled extensions for joins, threads, errors, async and override (`evolution`). The `final-*` directories hold the same three kinds of probe against the combined design, plus the confirmation of its fixes; the `crate-*` directories hold the audit, the newcomer review and the confirmation against the crate. |
| [attach](../research/attach) | The combined single-parent attach design on the shared scenario: the library, the scenario crates, 19 checks, must-not-compile fixtures and the measurement harness. |
