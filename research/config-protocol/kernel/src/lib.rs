//! Symfony's configuration protocol rebuilt from figment, serde, garde and schemars.
//!
//! A feature registers one section type under a root key ([`Feature`]). Loading
//! ([`Registry::load`]) builds one figment from, in rising precedence:
//!
//! 1. the features' defaults (joined last, so they only fill gaps),
//! 2. prepends from other features, where the first registered feature wins,
//! 3. the app file, the profile file, then environment variables.
//!
//! Per-node merge rules ([`NodeRule`]) are applied by splitting each source into
//! several figment calls (see `layering`). Then every registered section is
//! deserialized and validated, sections that no registered feature owns are
//! rejected, cross-section rules run, and all errors come back together in one
//! [`Report`], each with its key path and the source that set the value.
//! [`Registry::reference`] renders every registered section as a TOML template.

#![forbid(unsafe_code)]

mod layering;
mod reference;

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use figment::providers::{Env, Format, Toml};
use figment::value::{Dict, Value};
use figment::{Figment, Source};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

pub use layering::{MergeMode, NodeRule};

/// A feature's part in the configuration protocol, like a Symfony bundle extension.
pub trait Feature: 'static {
    /// Root key of the section, like an extension alias (`mailer`).
    const KEY: &'static str;

    /// The section: serde loads it (with `#[serde(default)]` and the `Default`
    /// impl as the defaults), garde validates it, schemars describes it for the
    /// reference.
    type Config: Serialize
        + DeserializeOwned
        + Default
        + garde::Validate<Context = ()>
        + schemars::JsonSchema;

    /// Merge rules for nodes inside the section, as paths relative to the section.
    /// Nodes without a rule use figment's merge: a later scalar or list replaces
    /// an earlier one, maps merge key by key.
    const MERGE_RULES: &'static [(&'static str, NodeRule)] = &[];

    /// Values this feature pushes into other features' sections.
    fn prepend(_prepends: &mut Prepends) {}

    /// Rules spanning sections. Runs after every section deserialized.
    fn check(_sections: &Sections, _errors: &mut Errors) {}
}

/// Collects the values one feature prepends into other sections.
pub struct Prepends {
    from: &'static str,
    entries: Vec<Prepend>,
}

pub(crate) struct Prepend {
    pub from: &'static str,
    pub target: &'static str,
    pub value: Result<Dict, String>,
}

impl Prepends {
    /// Prepends `value` (anything serializing to a map) into section `target`.
    /// Targets are named by key, so the prepending crate needs no dependency on
    /// the target feature; a prepend into an unregistered section is skipped.
    pub fn section(&mut self, target: &'static str, value: impl Serialize) {
        let value = Value::serialize(value)
            .map_err(|e| e.to_string())
            .and_then(|v| {
                v.into_dict()
                    .ok_or_else(|| "a prepended value must serialize to a map".to_string())
            });
        self.entries.push(Prepend {
            from: self.from,
            target,
            value,
        });
    }
}

/// One problem found while loading, with the source that set the value.
#[derive(Clone, Debug)]
pub struct ConfigError {
    /// Key path such as `mailer.timeout_secs` or `blog.allowed_tags[1]`.
    pub path: String,
    pub message: String,
    /// The layer that set the value, when known.
    pub origin: Option<String>,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)?;
        if let Some(origin) = &self.origin {
            write!(f, " [{origin}]")?;
        }
        Ok(())
    }
}

/// Errors reported by cross-section rules ([`Feature::check`]).
#[derive(Default)]
pub struct Errors(Vec<ConfigError>);

impl Errors {
    pub fn add(&mut self, path: impl Into<String>, message: impl Into<String>) {
        self.0.push(ConfigError {
            path: path.into(),
            message: message.into(),
            origin: None,
        });
    }
}

/// Everything that kept the configuration from loading.
#[derive(Debug)]
pub struct Report {
    pub errors: Vec<ConfigError>,
    pub notes: Vec<String>,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "configuration rejected with {} error(s):", self.errors.len())?;
        for error in &self.errors {
            writeln!(f, "  - {error}")?;
        }
        for note in &self.notes {
            writeln!(f, "  note: {note}")?;
        }
        Ok(())
    }
}

/// The validated sections, keyed by their Rust type like di's `Deps`.
pub struct Sections {
    values: HashMap<TypeId, Box<dyn Any>>,
    keys: Vec<&'static str>,
    figment: Figment,
}

impl Sections {
    /// The section of type `T`, if its feature is registered and it deserialized.
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.values.get(&TypeId::of::<T>())?.downcast_ref()
    }

    /// Whether a feature owns the section `key`.
    pub fn is_registered(&self, key: &str) -> bool {
        self.keys.contains(&key)
    }

    /// A merged value by path, for rules that read another feature's section
    /// without depending on its crate.
    pub fn raw(&self, path: &str) -> Option<Value> {
        self.figment.find_value(path).ok()
    }
}

/// A successful load.
pub struct Loaded {
    pub sections: Sections,
    /// The merged figment, for provenance queries.
    pub figment: Figment,
    pub notes: Vec<String>,
}

/// The merged figment of one [`MergeMode`], before deserialization.
pub struct Layered {
    pub figment: Figment,
    /// Layer labels from lowest to highest precedence; the defaults come first
    /// although [`MergeMode::NodeRules`] joins them last.
    pub layers: Vec<String>,
    pub notes: Vec<String>,
    env_prefix: Option<String>,
    root: PathBuf,
}

impl Layered {
    /// Describes which source set the value at `path` (`a.b`, `a.list[2]`).
    pub fn origin(&self, path: &str) -> Option<String> {
        origin_of(&self.figment, path, self.env_prefix.as_deref(), &self.root)
    }
}

/// Where the configuration comes from, in rising precedence; env goes last.
pub struct Sources {
    specs: Vec<SourceSpec>,
    env_prefix: Option<String>,
    root: PathBuf,
}

enum SourceSpec {
    File { path: PathBuf, required: bool },
    Inline { name: String, toml: String },
}

impl Sources {
    /// `app.toml` (required) and, for a profile, `app.<profile>.toml` (optional,
    /// like Symfony's `config/packages/<env>/`), both in `dir`.
    pub fn app_files(dir: impl AsRef<Path>, profile: Option<&str>) -> Self {
        let dir = dir.as_ref();
        let mut specs = vec![SourceSpec::File {
            path: dir.join("app.toml"),
            required: true,
        }];
        if let Some(profile) = profile {
            specs.push(SourceSpec::File {
                path: dir.join(format!("app.{profile}.toml")),
                required: false,
            });
        }
        Sources {
            specs,
            env_prefix: None,
            root: dir.to_path_buf(),
        }
    }

    /// One TOML document held in memory, named for messages.
    pub fn inline(name: &str, toml: &str) -> Self {
        Sources {
            specs: vec![SourceSpec::Inline {
                name: name.to_string(),
                toml: toml.to_string(),
            }],
            env_prefix: None,
            root: PathBuf::new(),
        }
    }

    /// Environment variables `<prefix><SECTION>__<KEY>`, above every file.
    pub fn env(mut self, prefix: &str) -> Self {
        self.env_prefix = Some(prefix.to_string());
        self
    }

    /// File paths in messages are shown relative to `root`.
    pub fn display_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.root = root.into();
        self
    }
}

/// Collects serde's ignored (unknown) keys instead of failing on the first one,
/// as `#[serde(deny_unknown_fields)]` would.
struct Collected<T> {
    value: T,
    unknown: Vec<String>,
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Collected<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut unknown = Vec::new();
        let value = serde_ignored::deserialize(deserializer, |path| {
            unknown.push(path.to_string().replace("?.", ""))
        })?;
        Ok(Collected { value, unknown })
    }
}

type LoadFn = fn(&Figment, &Dict, &mut Vec<ConfigError>) -> Option<Box<dyn Any>>;

struct Entry {
    key: &'static str,
    rules: &'static [(&'static str, NodeRule)],
    defaults: fn() -> Result<Dict, String>,
    prepend: fn(&mut Prepends),
    load: LoadFn,
    check: fn(&Sections, &mut Errors),
    schema: fn() -> schemars::Schema,
}

/// The features of one app, in registration order (Symfony's `bundles.php`).
#[derive(Default)]
pub struct Registry {
    entries: Vec<Entry>,
}

impl Registry {
    pub fn new() -> Self {
        Registry::default()
    }

    /// Registers a feature. Order matters for prepends: the first registered wins.
    pub fn add<F: Feature>(mut self) -> Self {
        assert!(
            self.entries.iter().all(|e| e.key != F::KEY),
            "two features use the config key `{}`",
            F::KEY
        );
        self.entries.push(Entry {
            key: F::KEY,
            rules: F::MERGE_RULES,
            defaults: defaults_of::<F>,
            prepend: F::prepend,
            load: load_section::<F>,
            check: F::check,
            schema: || schemars::schema_for!(F::Config),
        });
        self
    }

    pub fn keys(&self) -> Vec<&'static str> {
        self.entries.iter().map(|e| e.key).collect()
    }

    /// Merges all layers with the given strategy, without deserializing.
    pub fn layered(&self, sources: &Sources, mode: MergeMode) -> Result<Layered, Report> {
        let mut errors = Vec::new();
        let mut notes = Vec::new();
        let mut labels = Vec::new();

        let mut defaults = Vec::new();
        for entry in &self.entries {
            match (entry.defaults)() {
                Ok(dict) => {
                    let mut root = Dict::new();
                    root.insert(entry.key.to_string(), Value::from(dict));
                    let label = format!("defaults of `{}`", entry.key);
                    labels.push(label.clone());
                    defaults.push(layering::Snapshot::named(label, root));
                }
                Err(message) => errors.push(error(entry.key, message)),
            }
        }

        // Symfony calls prepend() in registration order and each call puts its
        // config in front of the list (`array_unshift`), so the merge order is
        // the reverse of registration and the first registered feature wins.
        let mut prepends = Vec::new();
        for entry in &self.entries {
            let mut collector = Prepends {
                from: entry.key,
                entries: Vec::new(),
            };
            (entry.prepend)(&mut collector);
            prepends.extend(collector.entries);
        }
        let mut layers = Vec::new();
        for prepend in prepends.into_iter().rev() {
            if !self.entries.iter().any(|e| e.key == prepend.target) {
                notes.push(format!(
                    "prepend from `{}` into `{}` skipped: no feature registered under `{}`",
                    prepend.from, prepend.target, prepend.target
                ));
                continue;
            }
            match prepend.value {
                Ok(dict) => {
                    let mut root = Dict::new();
                    root.insert(prepend.target.to_string(), Value::from(dict));
                    let label = format!("prepend from `{}`", prepend.from);
                    labels.push(label.clone());
                    layers.push(layering::Snapshot::named(label, root));
                }
                Err(message) => errors.push(error(
                    prepend.target,
                    format!("prepend from `{}` failed: {message}", prepend.from),
                )),
            }
        }

        for spec in &sources.specs {
            match spec {
                SourceSpec::File { path, required } => {
                    if !path.is_file() {
                        if *required {
                            errors.push(error("", format!("missing config file {}", path.display())));
                        } else {
                            notes.push(format!("optional file {} not found", relative(path, &sources.root)));
                        }
                        continue;
                    }
                    match layering::Snapshot::of(&Toml::file_exact(path)) {
                        Ok(snapshot) => {
                            labels.push(relative(path, &sources.root));
                            layers.push(snapshot);
                        }
                        Err(e) => errors.push(error("", e.to_string())),
                    }
                }
                SourceSpec::Inline { name, toml } => {
                    match layering::Snapshot::of(&Toml::string(toml)) {
                        Ok(snapshot) => {
                            labels.push(name.clone());
                            layers.push(snapshot.renamed(name.clone()));
                        }
                        Err(e) => errors.push(error("", format!("{name}: {e}"))),
                    }
                }
            }
        }
        if let Some(prefix) = &sources.env_prefix {
            match layering::Snapshot::of(&Env::prefixed(prefix).split("__")) {
                Ok(snapshot) => {
                    labels.push(format!("env `{prefix}*`"));
                    layers.push(snapshot);
                }
                Err(e) => errors.push(error("", e.to_string())),
            }
        }

        if !errors.is_empty() {
            return Err(Report { errors, notes });
        }

        let rules: Vec<(String, NodeRule)> = self
            .entries
            .iter()
            .flat_map(|e| e.rules.iter().map(|(path, rule)| (format!("{}.{path}", e.key), *rule)))
            .collect();
        let figment = layering::combine(&defaults, &layers, &rules, mode);
        Ok(Layered {
            figment,
            layers: labels,
            notes,
            env_prefix: sources.env_prefix.clone(),
            root: sources.root.clone(),
        })
    }

    /// Merges with the node rules, rejects unknown sections and keys, then
    /// deserializes, validates and cross-checks every section. All errors are
    /// returned together.
    pub fn load(&self, sources: &Sources) -> Result<Loaded, Report> {
        let layered = self.layered(sources, MergeMode::NodeRules)?;
        let figment = &layered.figment;
        let mut errors = Vec::new();

        // Symfony: "There is no extension able to load the configuration for ...".
        let root = figment.find_value("").ok().and_then(|v| v.into_dict()).unwrap_or_default();
        let keys = self.keys();
        for section in root.keys() {
            if !keys.contains(&section.as_str()) {
                let mut message = format!(
                    "there is no feature able to load the configuration for `{section}`"
                );
                if let Some(guess) = suggest(section, keys.iter().copied()) {
                    message.push_str(&format!("; did you mean `{guess}`?"));
                }
                message.push_str(&format!(" (registered: {})", quoted(keys.iter().copied())));
                errors.push(error(section, message));
            }
        }

        let mut values = HashMap::new();
        let mut complete = true;
        for entry in &self.entries {
            let defaults = (entry.defaults)().unwrap_or_default();
            match (entry.load)(figment, &defaults, &mut errors) {
                Some(value) => {
                    values.insert((*value).type_id(), value);
                }
                None => complete = false,
            }
        }

        let sections = Sections {
            values,
            keys: keys.clone(),
            figment: figment.clone(),
        };
        let mut notes = layered.notes.clone();
        if complete {
            let mut cross = Errors::default();
            for entry in &self.entries {
                (entry.check)(&sections, &mut cross);
            }
            errors.extend(cross.0);
        } else {
            notes.push("cross-section rules skipped: a section failed to deserialize".to_string());
        }

        for error in &mut errors {
            if error.origin.is_none() && !error.path.is_empty() {
                error.origin = layered.origin(&error.path);
            }
        }
        if errors.is_empty() {
            Ok(Loaded {
                sections,
                figment: layered.figment,
                notes,
            })
        } else {
            Err(Report { errors, notes })
        }
    }

    /// A TOML reference of every registered section: doc comments, defaults,
    /// garde constraints (read by schemars) and merge rules.
    pub fn reference(&self) -> String {
        let sections: Vec<reference::Section> = self
            .entries
            .iter()
            .map(|e| reference::Section {
                key: e.key,
                schema: (e.schema)(),
                rules: e.rules,
            })
            .collect();
        reference::render(&sections)
    }
}

fn defaults_of<F: Feature>() -> Result<Dict, String> {
    let value = Value::serialize(F::Config::default()).map_err(|e| e.to_string())?;
    value
        .into_dict()
        .ok_or_else(|| format!("the defaults of `{}` must serialize to a map", F::KEY))
}

fn load_section<F: Feature>(
    figment: &Figment,
    defaults: &Dict,
    errors: &mut Vec<ConfigError>,
) -> Option<Box<dyn Any>> {
    match figment.focus(F::KEY).extract::<Collected<F::Config>>() {
        Ok(Collected { value, unknown }) => {
            for path in unknown {
                errors.push(unknown_key(F::KEY, &path, defaults));
            }
            if let Err(report) = garde::Validate::validate(&value) {
                for (path, e) in report.iter() {
                    errors.push(error(&join(F::KEY, &path.to_string()), e.to_string()));
                }
            }
            Some(Box::new(value))
        }
        Err(e) => {
            // serde stops at the first error of a section, so this is one error;
            // figment chains several only for source parse failures. `focus` +
            // `extract` keeps the path in order: figment 0.10.19's
            // `extract_inner(key)` appends `key` after the field path.
            for e in e {
                errors.push(error(&join(F::KEY, &e.path.join(".")), e.kind.to_string()));
            }
            None
        }
    }
}

fn unknown_key(section: &str, path: &str, defaults: &Dict) -> ConfigError {
    let (parent, name) = match path.rsplit_once('.') {
        Some((parent, name)) => (Some(parent), name),
        None => (None, path),
    };
    let mut level = Some(defaults);
    if let Some(parent) = parent {
        for segment in parent.split('.') {
            level = level.and_then(|d| d.get(segment)).and_then(|v| v.as_dict());
        }
    }
    let known: Vec<&str> = level.map(|d| d.keys().map(String::as_str).collect()).unwrap_or_default();
    let mut message = "unknown key".to_string();
    match suggest(name, known.iter().copied()) {
        Some(guess) => message.push_str(&format!("; did you mean `{guess}`?")),
        None => message.push_str(&format!("; available: {}", quoted(known.iter().copied()))),
    }
    error(&join(section, path), message)
}

fn error(path: &str, message: impl Into<String>) -> ConfigError {
    ConfigError {
        path: path.to_string(),
        message: message.into(),
        origin: None,
    }
}

fn join(section: &str, path: &str) -> String {
    match path {
        "" => section.to_string(),
        p if p.starts_with('[') => format!("{section}{p}"),
        p => format!("{section}.{p}"),
    }
}

fn quoted<'a>(items: impl Iterator<Item = &'a str>) -> String {
    items.map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ")
}

/// The closest candidate within edit distance 2, the threshold Symfony uses for
/// "Did you mean" on unrecognized options (`levenshtein(...) < 3`).
fn suggest<'a>(word: &str, candidates: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    candidates
        .map(|c| (levenshtein(word, c), c))
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

fn relative(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/")
}

/// Finds the value at `path` (dict keys and `[index]` steps) and names the
/// layer whose figment tag it carries.
fn origin_of(figment: &Figment, path: &str, env_prefix: Option<&str>, root: &Path) -> Option<String> {
    let mut value = figment.find_value("").ok()?;
    let mut keys = Vec::new();
    for segment in path.split('.') {
        let (key, indices) = match segment.find('[') {
            Some(i) => (&segment[..i], &segment[i..]),
            None => (segment, ""),
        };
        if !key.is_empty() {
            value = value.into_dict()?.remove(key)?;
            keys.push(key.to_string());
        }
        for index in indices.split('[').filter(|s| !s.is_empty()) {
            let index: usize = index.trim_end_matches(']').parse().ok()?;
            value = match value {
                Value::Array(_, mut items) if index < items.len() => items.swap_remove(index),
                _ => return None,
            };
        }
    }
    let md = figment.get_metadata(value.tag())?;
    let described = match &md.source {
        Some(Source::File(file)) => relative(file, root),
        _ if md.name.contains("environment variable") => {
            let prefix = env_prefix.unwrap_or("");
            let mut leaf = keys.clone();
            let mut v = &value;
            while let Value::Dict(_, dict) = v {
                let Some((k, next)) = dict.iter().next() else { break };
                leaf.push(k.clone());
                v = next;
            }
            format!("env {prefix}{}", leaf.join("__").to_uppercase())
        }
        _ => md.name.to_string(),
    };
    Some(described)
}
