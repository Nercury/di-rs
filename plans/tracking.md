# Tracking

Goal: revive `di` as the base for Rust code composable as plugins. A feature registered in the app brings its full functionality: code, configuration, and assets that can be extended or overridden. Separate features integrate through shared features that act as bridges. Model: Symfony bundles, without PHP's runtime costs.

Constraints for the implementation: no `unsafe`. Injection pays only for what it uses: no `Arc` unless something is shared, and no async or error machinery unless a constructor needs it.

This file lists only work that is not done. Finished work lives in code, in `reference/` (start at [`reference/README.md`](../reference/README.md)), or in git history.

## Now: DI core, one problem at a time

- [ ] Decide what comes after the signature from the framework findings (`reference/use-cases.md`): the gaps all four examples hit and that remain are reaching other scopes' state, scopes that cross threads, and order and identity for single contributions.
- [ ] Step 2: a mod attached to several parents (a join), plus the small items step 1 left open → [`di-core.md`](di-core.md)
- [ ] Later problems (threads, errors, async, other dependencies, extension points, registration) → [`di-core.md`](di-core.md)
- [ ] Onboarding for developers from other ecosystems, on hold until the use cases are clear: identity, front page, migration guides, doc aliases, first release → [`onboarding.md`](onboarding.md)

## Later (each gets its own plan file when it starts)

- **Config per feature.** A typed section per feature, data-only merge rules, prepends applied in registration order (the first registered wins), layered sources, validation that reports every error, and a reference dump. Starting points: `research/config-protocol` and `reference/rust-ecosystem.md` §5.1. Open question: figment (no release since 2024-05, 22 extra crates) or a small merger of our own over toml values.
- **Resources per feature.**
  - Templates: a layered resolver with `@ns/x` and `@!ns/x` names and next-layer extension (`research/asset-overrides`).
  - Slots and hooks: ordered by priority then name, with explicit app edits (`research/template-slots`).
  - Translations: fluent-bundle layering over an app-owned layer list. Still to decide: the fallback strategy and the merge order (`research/translations`).
  - Static assets: static tables, a disk layer in debug builds, `rerun-if-changed`.
- **Framework adapters.** One feature definition emits framework-native units (an axum `Router`, a Bevy `Plugin`, ...). `research/axum-composition` and `research/bevy-plugins` show what each host needs.
- **Platform check.** Rerun `research/registration` and `research/manifest-registration` on Linux (ELF) and wasm32-wasip2; every linking result so far is from Windows MSVC. Blocked on this machine: WSL fails with `Wsl/Service/0x80072747`, and using Docker instead needs approval.

## Optional (needs approval to install PHP 8.4 and Composer)

- Settle which bundle wins a translation conflict in Symfony 8.1 (the docs say the earlier-registered one, the code says the later one), and count the files a Symfony request loads with and without OPcache preloading.
