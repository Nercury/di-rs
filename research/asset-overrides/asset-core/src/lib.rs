//! Shared vocabulary for feature crates that ship resources (templates,
//! static files) and for the application that layers them.
//!
//! This crate plays the role of Symfony's FrameworkBundle/TwigBundle: every
//! feature depends on it, so it is where the resource type, the link-time
//! registry and the resolver live.
//!
//! * [`Asset`]: one resource, addressed by a logical path `@<namespace>/<path>`.
//! * [`ASSETS`]: a `linkme` distributed slice; each linked feature adds its
//!   assets at link time, the app enumerates them without file IO (check 3).
//! * [`Resolver`]: an ordered list of layers (index 0 wins). Each layer is an
//!   [`AssetSource`]: a compile-time array, a filtered view of [`ASSETS`], or a
//!   directory read at runtime. Precedence is the app's explicit layer order,
//!   never link order (check 1).
//! * Template names: `@blog/post.html` (top-most layer), `@!blog/post.html`
//!   (the lowest layer, Twig's "original bundle template") and
//!   `@blog/post.html#2` (pinned to layer 2, produced by
//!   [`Resolver::join_template`] so a template can extend the next lower
//!   version of itself, Shopware's multi-level `sw_extends`) (check 4).
//!
//! `#![forbid(unsafe_code)]` below covers code written in this crate, not
//! what `linkme` expands to: the registry compiles under `forbid` although
//! linkme emits `unsafe extern` blocks and `#[unsafe(link_section)]` statics
//! (lints are not reported inside external macro expansions). The unsafety
//! lives in linkme and the linker contract. The same attribute written by
//! hand is rejected ("usage of the unsafe `link_section` attribute"):
//!
//! ```compile_fail
//! #![forbid(unsafe_code)]
//! #[unsafe(link_section = ".linkme_ASSETS$b")]
//! #[used]
//! static BY_HAND: u8 = 0;
//! fn main() {}
//! ```
#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

/// One resource shipped by a feature.
#[derive(Debug, Clone, Copy)]
pub struct Asset {
    /// Feature that registered the asset. Link-time registrations are grouped
    /// into layers by this name.
    pub feature: &'static str,
    /// Logical path, `@<namespace>/<relative path>`. A feature overriding
    /// another feature's resource registers it under the other namespace.
    pub path: &'static str,
    /// Contents, embedded at compile time (`include_bytes!`).
    pub bytes: &'static [u8],
}

/// Link-time registry of every asset of every linked feature crate.
#[linkme::distributed_slice]
pub static ASSETS: [Asset];

/// A place assets can come from. Implementations decide whether a lookup
/// touches the file system.
pub trait AssetSource: Send + Sync {
    /// Returns the bytes stored under `path`, if this source has it.
    fn get(&self, path: &str) -> Option<Cow<'static, [u8]>>;
    /// Whether this source has `path`, without reading it. Template
    /// up-to-date checks call this on every lookup.
    fn contains(&self, path: &str) -> bool {
        self.get(path).is_some()
    }
    /// Logical paths this source can serve.
    fn paths(&self) -> Vec<String>;
    /// A change stamp for `path`. Embedded sources never change and return
    /// `None`; disk sources return the modification time.
    fn stamp(&self, _path: &str) -> Option<SystemTime> {
        None
    }
}

/// A compile-time array of assets (the plain `include_bytes!` approach).
pub struct StaticSource(pub &'static [Asset]);

impl AssetSource for StaticSource {
    fn get(&self, path: &str) -> Option<Cow<'static, [u8]>> {
        self.0
            .iter()
            .find(|a| a.path == path)
            .map(|a| Cow::Borrowed(a.bytes))
    }

    fn paths(&self) -> Vec<String> {
        self.0.iter().map(|a| a.path.to_owned()).collect()
    }
}

/// The link-time registry restricted to one feature's registrations.
pub struct LinkedSource {
    pub feature: &'static str,
}

impl AssetSource for LinkedSource {
    fn get(&self, path: &str) -> Option<Cow<'static, [u8]>> {
        ASSETS
            .iter()
            .find(|a| a.feature == self.feature && a.path == path)
            .map(|a| Cow::Borrowed(a.bytes))
    }

    fn paths(&self) -> Vec<String> {
        ASSETS
            .iter()
            .filter(|a| a.feature == self.feature)
            .map(|a| a.path.to_owned())
            .collect()
    }
}

/// A directory read at runtime: `<root>/<namespace>/<path>` serves
/// `@<namespace>/<path>`. This is the Symfony `templates/bundles/...`
/// override directory: edits are visible without recompiling.
pub struct DirSource {
    pub root: PathBuf,
}

impl DirSource {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        DirSource { root: root.into() }
    }

    /// Maps a logical path to a file below `root`, rejecting anything that
    /// could escape it (`..`, absolute paths, drive prefixes).
    fn file_path(&self, logical: &str) -> Option<PathBuf> {
        let (namespace, rel) = logical.strip_prefix('@')?.split_once('/')?;
        let rel = Path::new(rel);
        let safe = !namespace.is_empty()
            && !namespace.contains(['/', '\\', '.'])
            && rel.components().all(|c| matches!(c, Component::Normal(_)));
        safe.then(|| self.root.join(namespace).join(rel))
    }
}

impl AssetSource for DirSource {
    fn get(&self, path: &str) -> Option<Cow<'static, [u8]>> {
        std::fs::read(self.file_path(path)?).ok().map(Cow::Owned)
    }

    fn contains(&self, path: &str) -> bool {
        self.file_path(path).is_some_and(|p| p.is_file())
    }

    fn paths(&self) -> Vec<String> {
        fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, &format!("{prefix}{name}/"), out);
                } else {
                    out.push(format!("{prefix}{name}"));
                }
            }
        }
        let mut out = Vec::new();
        if let Ok(namespaces) = std::fs::read_dir(&self.root) {
            for ns in namespaces.flatten().filter(|e| e.path().is_dir()) {
                let ns_name = ns.file_name().to_string_lossy().into_owned();
                walk(&ns.path(), &format!("@{ns_name}/"), &mut out);
            }
        }
        out.sort();
        out
    }

    fn stamp(&self, path: &str) -> Option<SystemTime> {
        std::fs::metadata(self.file_path(path)?)
            .ok()?
            .modified()
            .ok()
    }
}

struct Layer {
    name: String,
    source: Box<dyn AssetSource>,
}

/// Ordered layers; index 0 has the highest precedence.
#[derive(Default)]
pub struct Resolver {
    layers: Vec<Layer>,
}

/// The result of a lookup: which layer answered, and the bytes.
#[derive(Debug)]
pub struct Resolved<'r> {
    pub layer: usize,
    pub layer_name: &'r str,
    pub bytes: Cow<'static, [u8]>,
}

impl Resolved<'_> {
    pub fn text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.bytes)
    }
}

impl Resolver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a layer with lower precedence than every layer added before it.
    pub fn layer(mut self, name: impl Into<String>, source: impl AssetSource + 'static) -> Self {
        self.layers.push(Layer {
            name: name.into(),
            source: Box::new(source),
        });
        self
    }

    /// The highest-precedence layer that has `path`.
    pub fn resolve(&self, path: &str) -> Option<Resolved<'_>> {
        self.resolve_from(path, 0)
    }

    /// The first layer at index `first_layer` or lower precedence that has `path`.
    pub fn resolve_from(&self, path: &str, first_layer: usize) -> Option<Resolved<'_>> {
        self.layers
            .iter()
            .enumerate()
            .skip(first_layer)
            .find_map(|(i, l)| {
                l.source.get(path).map(|bytes| Resolved {
                    layer: i,
                    layer_name: &l.name,
                    bytes,
                })
            })
    }

    /// The lowest-precedence layer that has `path`: the original resource of
    /// the feature that introduced it (Twig's `@!Bundle/...`).
    pub fn resolve_original(&self, path: &str) -> Option<Resolved<'_>> {
        self.layers.iter().enumerate().rev().find_map(|(i, l)| {
            l.source.get(path).map(|bytes| Resolved {
                layer: i,
                layer_name: &l.name,
                bytes,
            })
        })
    }

    /// Names of every layer that has `path`, highest precedence first.
    pub fn layers_having(&self, path: &str) -> Vec<&str> {
        self.layers
            .iter()
            .filter(|l| l.source.contains(path))
            .map(|l| l.name.as_str())
            .collect()
    }

    /// Index of the first layer at `from` or lower precedence that has `path`.
    fn layer_with(&self, path: &str, from: usize) -> Option<usize> {
        (from..self.layers.len()).find(|&i| self.layers[i].source.contains(path))
    }

    /// Union of the logical paths of all layers.
    pub fn logical_paths(&self) -> BTreeSet<String> {
        self.layers.iter().flat_map(|l| l.source.paths()).collect()
    }

    fn effective_layer(&self, name: &TemplateName<'_>) -> Option<usize> {
        match name.select {
            Select::Top => self.layer_with(&name.logical, 0),
            Select::Original => {
                (0..self.layers.len()).rfind(|&i| self.layers[i].source.contains(&name.logical))
            }
            Select::Pinned(layer) => Some(layer),
        }
    }

    /// Loads a template by (possibly pinned) name: returns the answering
    /// layer and the source text.
    pub fn load_template(&self, name: &str) -> Option<(usize, String)> {
        let name = TemplateName::parse(name);
        let found = match name.select {
            Select::Top => self.resolve(&name.logical),
            Select::Original => self.resolve_original(&name.logical),
            Select::Pinned(layer) => self.layers.get(layer).and_then(|l| {
                l.source.get(&name.logical).map(|bytes| Resolved {
                    layer,
                    layer_name: &l.name,
                    bytes,
                })
            }),
        }?;
        Some((found.layer, found.text().into_owned()))
    }

    /// A value that changes whenever `name` would load something different:
    /// a higher layer gained or lost the file, or a disk file was modified.
    /// Costs one existence check per layer above the answering one plus one
    /// stamp; for disk layers that is a few `stat` calls, no reads.
    pub fn template_stamp(&self, name: &str) -> Option<(usize, Option<SystemTime>)> {
        let name = TemplateName::parse(name);
        let layer = self.effective_layer(&name)?;
        Some((layer, self.layers[layer].source.stamp(&name.logical)))
    }

    /// Resolves a template reference `name` written inside template `parent`.
    ///
    /// A template that names its own logical path (`{% extends
    /// "@blog/post.html" %}` inside a `@blog/post.html` override) gets the
    /// next lower layer that has that path, so every layer can extend the one
    /// below it without knowing who that is. Any other name is returned
    /// unchanged and therefore resolves top-most, which is what makes an app
    /// override of `@blog/_byline.html` apply inside the blog's own template.
    pub fn join_template(&self, name: &str, parent: &str) -> String {
        let parent = TemplateName::parse(parent);
        let wanted = TemplateName::parse(name);
        if wanted.select != Select::Top || wanted.logical != parent.logical {
            return name.to_owned();
        }
        let below = self
            .effective_layer(&parent)
            .map_or(usize::MAX, |layer| layer + 1);
        match self.layer_with(&wanted.logical, below) {
            Some(layer) => format!("{}#{layer}", wanted.logical),
            // Nothing below: an unresolvable pinned name gives a clear
            // "template not found" instead of an inheritance cycle.
            None => format!("{}#{}", wanted.logical, self.layers.len()),
        }
    }
}

/// Which layer a template name selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Select {
    /// `@ns/path`: the highest-precedence layer.
    Top,
    /// `@!ns/path`: the lowest layer (the original resource).
    Original,
    /// `@ns/path#N`: exactly layer `N`.
    Pinned(usize),
}

/// A parsed template name: the logical path plus the layer selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateName<'a> {
    /// Always in `@ns/path` form, also for `@!ns/path` input.
    pub logical: Cow<'a, str>,
    pub select: Select,
}

impl<'a> TemplateName<'a> {
    pub fn parse(name: &'a str) -> Self {
        if let Some((path, layer)) = name.rsplit_once('#')
            && let Ok(layer) = layer.parse()
        {
            return TemplateName {
                logical: Cow::Borrowed(path),
                select: Select::Pinned(layer),
            };
        }
        match name.strip_prefix("@!") {
            Some(rest) => TemplateName {
                logical: Cow::Owned(format!("@{rest}")),
                select: Select::Original,
            },
            None => TemplateName {
                logical: Cow::Borrowed(name),
                select: Select::Top,
            },
        }
    }
}

#[cfg(feature = "minijinja")]
pub mod jinja;
