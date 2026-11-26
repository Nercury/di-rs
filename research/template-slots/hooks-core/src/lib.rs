//! Named template slots ("hooks") that several features contribute fragments
//! to, in the style of Sylius Twig Hooks: a template declares a hook, features
//! attach named fragments with a priority, and the application disables,
//! replaces or adds fragments by name. Drupal `libraries-extend` /
//! `libraries-override` and Symfony UX `controllers.json` apply the same
//! add, remove and replace operations to asset entries, so the same registry
//! serves an asset slot (`blog.post.head` in the app).
//!
//! One deliberate difference from Twig Hooks: there, a later hookable with
//! the same (hook, name) silently replaces the earlier one and equal
//! priorities keep registration order. Here registration order is link order
//! for the `linkme` slices, which changes with build profile and `use` order,
//! so equal priorities are ordered by name and a repeated name is an error;
//! the app replaces a contribution only through an explicit [`Edit`].
//!
//! * [`HookDecl`]: a hook, declared by the feature whose template renders it.
//! * [`Contribution`]: a named fragment for one hook, with a priority. The
//!   fragment is a template addressed by its logical name (`@<feature>/<file>`).
//! * [`TemplateFile`]: a template a feature ships, embedded with `include_str!`.
//! * Registration happens at link time (the `linkme` slices [`HOOKS`],
//!   [`CONTRIBUTIONS`] and [`TEMPLATES`]) or explicitly ([`Feature`] tables
//!   passed to [`Sources::feature`]). Both end up in [`Sources`].
//! * [`Edits`]: the application's changes, keyed by (hook, name).
//! * [`Registry::build`] validates everything at startup and orders the
//!   enabled contributions of each hook by priority (higher first, as in
//!   Sylius) and then by name. Registration order (link order or call order)
//!   never reaches the page. All errors are collected, sorted and returned
//!   together, so their text does not depend on link order either.
//! * [`assert_unique`]: the same duplicate rule as a `const` assertion over
//!   explicitly listed tables, which turns a duplicate into a compile error.
//! * [`jinja`]: the minijinja side: an environment whose loader serves the
//!   registry's templates (with an optional disk layer for live editing), and
//!   the `hook()` and `hook_items()` template functions.
//!
//! `#![forbid(unsafe_code)]` covers the code written here. linkme's expansion
//! contains `unsafe` `link_section` attributes. The lint accepts the slice
//! declarations below and the elements feature crates register (both expand
//! through macros of another crate), but rejects an element registered in
//! this crate ("usage of the unsafe `link_section` attribute"), so hooks-core
//! registers nothing into its own slices.
#![forbid(unsafe_code)]

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub mod jinja;

/// A hook, declared by the feature whose template renders it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookDecl {
    pub feature: &'static str,
    pub name: &'static str,
}

/// A named fragment attached to a hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contribution {
    /// Feature that registered it (diagnostics only, never used for order).
    pub feature: &'static str,
    pub hook: &'static str,
    /// Unique within the hook; the app addresses the contribution by it.
    pub name: &'static str,
    /// Higher renders earlier; ties are broken by `name`.
    pub priority: i32,
    /// Logical name of the fragment template.
    pub template: &'static str,
}

/// A template shipped by a feature (or the app) under its logical name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateFile {
    pub feature: &'static str,
    pub name: &'static str,
    pub source: &'static str,
}

/// Link-time registry of hook declarations.
#[linkme::distributed_slice]
pub static HOOKS: [HookDecl];

/// Link-time registry of contributions.
#[linkme::distributed_slice]
pub static CONTRIBUTIONS: [Contribution];

/// Link-time registry of templates.
#[linkme::distributed_slice]
pub static TEMPLATES: [TemplateFile];

/// Everything a feature ships, for explicit registration.
#[derive(Debug, Clone, Copy)]
pub struct Feature {
    pub name: &'static str,
    pub hooks: &'static [HookDecl],
    pub contributions: &'static [Contribution],
    pub templates: &'static [TemplateFile],
}

/// What features registered, in registration order (link order for
/// [`Sources::linked`], call order for [`Sources::feature`]).
#[derive(Debug, Clone, Default)]
pub struct Sources {
    hooks: Vec<HookDecl>,
    contributions: Vec<Contribution>,
    templates: Vec<TemplateFile>,
    app_templates: Vec<TemplateFile>,
}

impl Sources {
    /// No features; add them with [`Sources::feature`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Everything the linker collected into the three slices.
    pub fn linked() -> Self {
        Sources {
            hooks: HOOKS.to_vec(),
            contributions: CONTRIBUTIONS.to_vec(),
            templates: TEMPLATES.to_vec(),
            app_templates: Vec::new(),
        }
    }

    /// Adds one feature's tables.
    pub fn feature(mut self, feature: &Feature) -> Self {
        self.hooks.extend_from_slice(feature.hooks);
        self.contributions.extend_from_slice(feature.contributions);
        self.templates.extend_from_slice(feature.templates);
        self
    }

    /// App templates. They take precedence over a feature template with the
    /// same logical name (the override half, see research/asset-overrides).
    pub fn app_templates(mut self, templates: &[TemplateFile]) -> Self {
        self.app_templates.extend_from_slice(templates);
        self
    }

    /// Contributions in registration order.
    pub fn contributions(&self) -> &[Contribution] {
        &self.contributions
    }
}

/// One application change to the contributions, keyed by (hook, name), like a
/// `sylius_twig_hooks.hooks.<hook>.<name>` entry in an app config file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    /// Removes a contribution (`enabled: false`).
    Disable {
        hook: &'static str,
        name: &'static str,
    },
    /// Keeps the contribution's name and slot, swaps its template, and its
    /// priority if given.
    Replace {
        hook: &'static str,
        name: &'static str,
        template: &'static str,
        priority: Option<i32>,
    },
    /// A new contribution owned by the app.
    Add(Contribution),
}

impl Edit {
    fn key(&self) -> (&'static str, &'static str) {
        match *self {
            Edit::Disable { hook, name } | Edit::Replace { hook, name, .. } => (hook, name),
            Edit::Add(c) => (c.hook, c.name),
        }
    }

    fn action(&self) -> &'static str {
        match self {
            Edit::Disable { .. } => "disable",
            Edit::Replace { .. } => "replace",
            Edit::Add(_) => "add",
        }
    }
}

/// The application's edits, applied by [`Registry::build`].
#[derive(Debug, Clone, Default)]
pub struct Edits(Vec<Edit>);

impl Edits {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn disable(mut self, hook: &'static str, name: &'static str) -> Self {
        self.0.push(Edit::Disable { hook, name });
        self
    }

    pub fn replace(
        mut self,
        hook: &'static str,
        name: &'static str,
        template: &'static str,
    ) -> Self {
        self.0.push(Edit::Replace {
            hook,
            name,
            template,
            priority: None,
        });
        self
    }

    pub fn replace_with_priority(
        mut self,
        hook: &'static str,
        name: &'static str,
        template: &'static str,
        priority: i32,
    ) -> Self {
        self.0.push(Edit::Replace {
            hook,
            name,
            template,
            priority: Some(priority),
        });
        self
    }

    pub fn add(mut self, contribution: Contribution) -> Self {
        self.0.push(Edit::Add(contribution));
        self
    }
}

/// A contribution as it will render, after the app's edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub hook: &'static str,
    pub name: &'static str,
    pub priority: i32,
    pub template: &'static str,
    /// Who registered the contribution ("app" for additions).
    pub feature: &'static str,
    /// The app replaced the template (and possibly the priority).
    pub replaced: bool,
}

impl From<Contribution> for Entry {
    fn from(c: Contribution) -> Self {
        Entry {
            hook: c.hook,
            name: c.name,
            priority: c.priority,
            template: c.template,
            feature: c.feature,
            replaced: false,
        }
    }
}

/// Startup errors. Feature lists are sorted, and [`Registry::build`] sorts
/// the errors, so the text is the same for every link order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum RegistryError {
    DuplicateHook {
        hook: &'static str,
        features: Vec<&'static str>,
    },
    DuplicateContribution {
        hook: &'static str,
        name: &'static str,
        features: Vec<&'static str>,
    },
    DuplicateTemplate {
        template: &'static str,
        features: Vec<&'static str>,
    },
    ConflictingEdits {
        hook: &'static str,
        name: &'static str,
    },
    UnknownEditTarget {
        action: &'static str,
        hook: &'static str,
        name: &'static str,
    },
    AddExisting {
        hook: &'static str,
        name: &'static str,
        feature: &'static str,
    },
    AddToUnknownHook {
        hook: &'static str,
        name: &'static str,
    },
    MissingTemplate {
        hook: &'static str,
        name: &'static str,
        template: &'static str,
    },
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegistryError::DuplicateHook { hook, features } => write!(
                f,
                "hook \"{hook}\" is declared by more than one feature: {}",
                features.join(", ")
            ),
            RegistryError::DuplicateContribution {
                hook,
                name,
                features,
            } => write!(
                f,
                "contribution \"{hook}/{name}\" is registered by more than one feature: {}",
                features.join(", ")
            ),
            RegistryError::DuplicateTemplate { template, features } => write!(
                f,
                "template \"{template}\" is shipped by more than one feature: {}",
                features.join(", ")
            ),
            RegistryError::ConflictingEdits { hook, name } => {
                write!(f, "more than one app edit targets \"{hook}/{name}\"")
            }
            RegistryError::UnknownEditTarget { action, hook, name } => write!(
                f,
                "app edit \"{action}\" targets \"{hook}/{name}\", which no linked feature contributes"
            ),
            RegistryError::AddExisting {
                hook,
                name,
                feature,
            } => write!(
                f,
                "app adds \"{hook}/{name}\", which feature {feature} already contributes (replace it instead)"
            ),
            RegistryError::AddToUnknownHook { hook, name } => write!(
                f,
                "app adds \"{hook}/{name}\", but no linked feature declares hook \"{hook}\""
            ),
            RegistryError::MissingTemplate {
                hook,
                name,
                template,
            } => write!(
                f,
                "contribution \"{hook}/{name}\" uses template \"{template}\", which no feature or the app ships"
            ),
        }
    }
}

/// All startup errors of one [`Registry::build`], one per line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Errors(pub Vec<RegistryError>);

impl fmt::Display for Errors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, e) in self.0.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{e}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Errors {}

/// A template known to the registry: the app's copy if it has one.
#[derive(Debug, Clone, Copy)]
pub struct KnownTemplate {
    pub feature: &'static str,
    pub source: &'static str,
}

/// Validated hooks, ordered contributions and templates.
#[derive(Debug)]
pub struct Registry {
    hooks: BTreeMap<&'static str, Vec<Entry>>,
    templates: BTreeMap<&'static str, KnownTemplate>,
    disabled: Vec<Entry>,
    inactive: Vec<Contribution>,
}

/// The render order: priority descending, then name ascending.
fn render_order(e: &Entry) -> (Reverse<i32>, &'static str) {
    (Reverse(e.priority), e.name)
}

/// Groups `items` by `key` and reports every key that more than one feature
/// claims. Returns the unique items.
fn unique_by<T: Copy, K: Ord + Copy>(
    items: &[T],
    key: impl Fn(&T) -> K,
    feature: impl Fn(&T) -> &'static str,
    mut report: impl FnMut(K, Vec<&'static str>),
) -> BTreeMap<K, T> {
    let mut groups: BTreeMap<K, Vec<T>> = BTreeMap::new();
    for item in items {
        groups.entry(key(item)).or_default().push(*item);
    }
    let mut unique = BTreeMap::new();
    for (k, group) in groups {
        if let [only] = group[..] {
            unique.insert(k, only);
        } else {
            let mut features: Vec<&'static str> = group.iter().map(&feature).collect();
            features.sort_unstable();
            report(k, features);
        }
    }
    unique
}

impl Registry {
    /// Validates `sources`, applies `edits` and orders every hook.
    ///
    /// Errors (all of them, sorted): a hook, contribution (hook + name) or
    /// template registered by two features; two edits for one contribution;
    /// an edit naming a contribution nobody registered; an addition under a
    /// taken name or for an undeclared hook; an enabled contribution whose
    /// template does not exist.
    ///
    /// Contributions to a hook that no linked feature declares are not an
    /// error: that is a feature contributing to an absent feature, the same
    /// situation as a bridge whose counterpart is missing. They are listed by
    /// [`Registry::inactive`].
    pub fn build(sources: &Sources, edits: &Edits) -> Result<Registry, Errors> {
        let mut errors = Vec::new();

        let declared = unique_by(
            &sources.hooks,
            |h| h.name,
            |h| h.feature,
            |hook, features| errors.push(RegistryError::DuplicateHook { hook, features }),
        );

        let mut templates: BTreeMap<&'static str, KnownTemplate> = unique_by(
            &sources.templates,
            |t| t.name,
            |t| t.feature,
            |template, features| {
                errors.push(RegistryError::DuplicateTemplate { template, features })
            },
        )
        .into_iter()
        .map(|(name, t)| {
            (
                name,
                KnownTemplate {
                    feature: t.feature,
                    source: t.source,
                },
            )
        })
        .collect();
        for t in &sources.app_templates {
            templates.insert(
                t.name,
                KnownTemplate {
                    feature: t.feature,
                    source: t.source,
                },
            );
        }

        let mut duplicated = BTreeSet::new();
        let mut entries: BTreeMap<(&'static str, &'static str), Entry> = unique_by(
            &sources.contributions,
            |c| (c.hook, c.name),
            |c| c.feature,
            |(hook, name), features| {
                duplicated.insert((hook, name));
                errors.push(RegistryError::DuplicateContribution {
                    hook,
                    name,
                    features,
                });
            },
        )
        .into_iter()
        .map(|(k, c)| (k, Entry::from(c)))
        .collect();

        let mut disabled = Vec::new();
        let mut edited = BTreeSet::new();
        for edit in &edits.0 {
            let (hook, name) = edit.key();
            if !edited.insert((hook, name)) {
                errors.push(RegistryError::ConflictingEdits { hook, name });
                continue;
            }
            // A duplicate is already reported; editing it adds no information.
            if duplicated.contains(&(hook, name)) {
                continue;
            }
            let unknown = RegistryError::UnknownEditTarget {
                action: edit.action(),
                hook,
                name,
            };
            match *edit {
                Edit::Disable { .. } => match entries.remove(&(hook, name)) {
                    Some(e) => disabled.push(e),
                    None => errors.push(unknown),
                },
                Edit::Replace {
                    template, priority, ..
                } => match entries.get_mut(&(hook, name)) {
                    Some(e) => {
                        e.template = template;
                        e.priority = priority.unwrap_or(e.priority);
                        e.replaced = true;
                    }
                    None => errors.push(unknown),
                },
                Edit::Add(c) => {
                    if let Some(existing) = entries.get(&(hook, name)) {
                        errors.push(RegistryError::AddExisting {
                            hook,
                            name,
                            feature: existing.feature,
                        });
                    } else if !declared.contains_key(hook) {
                        errors.push(RegistryError::AddToUnknownHook { hook, name });
                    } else {
                        entries.insert((hook, name), Entry::from(c));
                    }
                }
            }
        }

        let mut hooks: BTreeMap<&'static str, Vec<Entry>> =
            declared.keys().map(|h| (*h, Vec::new())).collect();
        let mut inactive = Vec::new();
        for e in entries.into_values() {
            match hooks.get_mut(e.hook) {
                Some(list) => {
                    if !templates.contains_key(e.template) {
                        errors.push(RegistryError::MissingTemplate {
                            hook: e.hook,
                            name: e.name,
                            template: e.template,
                        });
                    }
                    list.push(e);
                }
                None => inactive.push(Contribution {
                    feature: e.feature,
                    hook: e.hook,
                    name: e.name,
                    priority: e.priority,
                    template: e.template,
                }),
            }
        }
        for list in hooks.values_mut() {
            list.sort_by_key(render_order);
        }

        if errors.is_empty() {
            Ok(Registry {
                hooks,
                templates,
                disabled,
                inactive,
            })
        } else {
            errors.sort();
            errors.dedup();
            Err(Errors(errors))
        }
    }

    /// Enabled contributions of `hook` in render order; `None` if no linked
    /// feature declares the hook.
    pub fn entries(&self, hook: &str) -> Option<&[Entry]> {
        self.hooks.get(hook).map(Vec::as_slice)
    }

    /// Declared hook names.
    pub fn hook_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.hooks.keys().copied()
    }

    /// The template registered under a logical name (app copy first).
    pub fn template(&self, name: &str) -> Option<KnownTemplate> {
        self.templates.get(name).copied()
    }

    /// Contributions the app disabled.
    pub fn disabled(&self) -> &[Entry] {
        &self.disabled
    }

    /// Contributions to hooks that no linked feature declares.
    pub fn inactive(&self) -> &[Contribution] {
        &self.inactive
    }

    /// One line per hook: `hook: name(priority, feature[, replaced]) ...`,
    /// the Rust counterpart of Sylius' `debug:twig-hooks` listing.
    pub fn describe(&self) -> String {
        let mut out = String::new();
        for (hook, list) in &self.hooks {
            out.push_str(hook);
            out.push(':');
            for e in list {
                out.push_str(&format!(
                    " {}({}, {}{})",
                    e.name,
                    e.priority,
                    e.feature,
                    if e.replaced { ", replaced by app" } else { "" }
                ));
            }
            out.push('\n');
        }
        out
    }
}

const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const MSG_CAP: usize = 256;

const fn push_str(buf: &mut [u8; MSG_CAP], mut len: usize, s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && len < MSG_CAP {
        buf[len] = bytes[i];
        len += 1;
        i += 1;
    }
    len
}

/// Const panics accept one `&str` argument and no formatting, so the message
/// is assembled into a fixed buffer first.
const fn duplicate_panic(a: &Contribution, b: &Contribution) -> ! {
    let mut buf = [0u8; MSG_CAP];
    let mut len = push_str(&mut buf, 0, "duplicate contribution \"");
    len = push_str(&mut buf, len, a.hook);
    len = push_str(&mut buf, len, "/");
    len = push_str(&mut buf, len, a.name);
    len = push_str(&mut buf, len, "\" in features ");
    len = push_str(&mut buf, len, a.feature);
    len = push_str(&mut buf, len, " and ");
    len = push_str(&mut buf, len, b.feature);
    let (message, _) = buf.split_at(len);
    match std::str::from_utf8(message) {
        Ok(message) => panic!("{}", message),
        Err(_) => panic!("duplicate contribution (message truncated)"),
    }
}

/// Panics if two entries of `tables` share (hook, name). Called from a
/// `const` item, the panic is a compile error:
///
/// ```ignore
/// const _: () = hooks_core::assert_unique(&[
///     feature_blog::FEATURE.contributions,
///     feature_comments::FEATURE.contributions,
/// ]);
/// ```
///
/// This works only for tables the app lists by name; a link-time slice is
/// assembled by the linker after const evaluation, so for `linkme` the same
/// rule can only run at startup ([`Registry::build`]).
pub const fn assert_unique(tables: &[&[Contribution]]) {
    let mut t1 = 0;
    while t1 < tables.len() {
        let mut i1 = 0;
        while i1 < tables[t1].len() {
            let a = &tables[t1][i1];
            let mut t2 = t1;
            while t2 < tables.len() {
                let mut i2 = if t2 == t1 { i1 + 1 } else { 0 };
                while i2 < tables[t2].len() {
                    let b = &tables[t2][i2];
                    if str_eq(a.hook, b.hook) && str_eq(a.name, b.name) {
                        duplicate_panic(a, b);
                    }
                    i2 += 1;
                }
                t2 += 1;
            }
            i1 += 1;
        }
        t1 += 1;
    }
}
