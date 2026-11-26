//! Combining layers with figment, and the per-node merge rules figment lacks.
//!
//! figment picks one strategy per combine call (`merge`, `join`, `admerge`,
//! `adjoin`) for a whole provider. Its coalesce rules: maps always merge
//! recursively, lists concatenate only under `admerge`/`adjoin`, other values
//! go to the incoming side (`merge`/`admerge`) or stay (`join`/`adjoin`). So a
//! source holding one list that must append and another that must be replaced
//! cannot be combined correctly by any single call, and no call replaces a map.
//! [`combine`] in [`MergeMode::NodeRules`] gets per-node rules anyway: it serves
//! each source through filtering providers and makes one call per rule class,
//! and it removes "replace" nodes from every layer below the topmost one that
//! sets them.

use figment::value::{Dict, Map, Value};
use figment::{Error, Figment, Metadata, Profile, Provider};

/// How a node merges when several sources set it (Symfony's array-node rules).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeRule {
    /// List entries from every source accumulate (Symfony prototyped list);
    /// the default list is used only when no source sets the node.
    Append,
    /// The topmost source that sets the node provides all of it; lower sources
    /// and the default are ignored (Symfony `performNoDeepMerging()`).
    Replace,
}

/// How [`combine`] calls figment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeMode {
    /// Defaults first, then one `merge` call per source, lowest precedence first.
    Merge,
    /// Defaults first, then one `admerge` call per source, lowest precedence first.
    Admerge,
    /// One `join` call per source, highest precedence first, defaults last.
    Join,
    /// One `adjoin` call per source, highest precedence first, defaults last.
    Adjoin,
    /// Each source split by node rule into `merge` + `admerge` calls, "replace"
    /// nodes pruned below their topmost source, defaults `join`ed last.
    NodeRules,
}

/// A source's data read once, served with the source's own metadata so figment
/// provenance still names the file, env prefix or feature.
pub(crate) struct Snapshot {
    metadata: Metadata,
    data: Dict,
}

impl Snapshot {
    // figment's own error type, passed on as it is.
    #[allow(clippy::result_large_err)]
    pub fn of(provider: &dyn Provider) -> Result<Snapshot, Error> {
        let mut data = provider.data()?;
        Ok(Snapshot {
            metadata: provider.metadata(),
            data: data.remove(&Profile::Default).unwrap_or_default(),
        })
    }

    pub fn named(name: String, data: Dict) -> Snapshot {
        Snapshot {
            metadata: Metadata::named(name),
            data,
        }
    }

    pub fn renamed(mut self, name: String) -> Snapshot {
        self.metadata.name = name.into();
        self
    }

    fn contains(&self, path: &str) -> bool {
        find(&self.data, path).is_some()
    }
}

impl Provider for Snapshot {
    fn metadata(&self) -> Metadata {
        self.metadata.clone()
    }

    fn data(&self) -> Result<Map<Profile, Dict>, Error> {
        Ok(Profile::Default.collect(self.data.clone()))
    }
}

/// Serves part of a snapshot: everything except some paths, or only some paths.
struct Filtered<'a> {
    inner: &'a Snapshot,
    keep: Keep<'a>,
}

enum Keep<'a> {
    Except(&'a [String]),
    Only(&'a [String]),
}

impl Provider for Filtered<'_> {
    fn metadata(&self) -> Metadata {
        self.inner.metadata.clone()
    }

    fn data(&self) -> Result<Map<Profile, Dict>, Error> {
        let dict = match self.keep {
            Keep::Except(paths) => {
                let mut dict = self.inner.data.clone();
                for path in paths {
                    remove(&mut dict, path);
                }
                dict
            }
            Keep::Only(paths) => {
                let mut dict = Dict::new();
                for path in paths {
                    if let Some(value) = find(&self.inner.data, path) {
                        insert(&mut dict, path, value.clone());
                    }
                }
                dict
            }
        };
        Ok(Profile::Default.collect(dict))
    }
}

pub(crate) fn combine(
    defaults: &[Snapshot],
    layers: &[Snapshot],
    rules: &[(String, NodeRule)],
    mode: MergeMode,
) -> Figment {
    match mode {
        MergeMode::Merge => {
            let figment = defaults.iter().fold(Figment::new(), |f, d| f.merge(d));
            layers.iter().fold(figment, |f, l| f.merge(l))
        }
        MergeMode::Admerge => {
            let figment = defaults.iter().fold(Figment::new(), |f, d| f.admerge(d));
            layers.iter().fold(figment, |f, l| f.admerge(l))
        }
        // `join` keeps what is already there, so the sources go in falling
        // precedence; the prepends then come in registration order and the
        // first registered wins, as with the other modes.
        MergeMode::Join => {
            let figment = layers.iter().rev().fold(Figment::new(), |f, l| f.join(l));
            defaults.iter().fold(figment, |f, d| f.join(d))
        }
        MergeMode::Adjoin => {
            let figment = layers.iter().rev().fold(Figment::new(), |f, l| f.adjoin(l));
            defaults.iter().fold(figment, |f, d| f.adjoin(d))
        }
        MergeMode::NodeRules => {
            let append: Vec<String> = rules
                .iter()
                .filter(|(_, r)| *r == NodeRule::Append)
                .map(|(p, _)| p.clone())
                .collect();
            // A "replace" node is dropped from every layer below the topmost
            // layer that sets it, and from the defaults; figment's map merge
            // then has nothing to merge it with.
            let mut dropped = vec![Vec::new(); layers.len()];
            let mut dropped_from_defaults = Vec::new();
            for (path, _) in rules.iter().filter(|(_, r)| *r == NodeRule::Replace) {
                if let Some(top) = layers.iter().rposition(|l| l.contains(path)) {
                    for below in &mut dropped[..top] {
                        below.push(path.clone());
                    }
                    dropped_from_defaults.push(path.clone());
                }
            }
            let mut figment = Figment::new();
            for (layer, dropped) in layers.iter().zip(&dropped) {
                let except: Vec<String> = append.iter().chain(dropped).cloned().collect();
                figment = figment
                    .merge(Filtered {
                        inner: layer,
                        keep: Keep::Except(&except),
                    })
                    .admerge(Filtered {
                        inner: layer,
                        keep: Keep::Only(&append),
                    });
            }
            // Defaults fill only what no source set: `join` keeps existing values
            // and does not concatenate lists, as Symfony's finalization does.
            for d in defaults {
                figment = figment.join(Filtered {
                    inner: d,
                    keep: Keep::Except(&dropped_from_defaults),
                });
            }
            figment
        }
    }
}

fn find<'a>(dict: &'a Dict, path: &str) -> Option<&'a Value> {
    match path.split_once('.') {
        None => dict.get(path),
        Some((head, rest)) => find(dict.get(head)?.as_dict()?, rest),
    }
}

fn remove(dict: &mut Dict, path: &str) {
    match path.split_once('.') {
        None => {
            dict.remove(path);
        }
        Some((head, rest)) => {
            if let Some(Value::Dict(_, inner)) = dict.get_mut(head) {
                remove(inner, rest);
            }
        }
    }
}

fn insert(dict: &mut Dict, path: &str, value: Value) {
    match path.split_once('.') {
        None => {
            dict.insert(path.to_string(), value);
        }
        Some((head, rest)) => {
            let entry = dict
                .entry(head.to_string())
                .or_insert_with(|| Value::from(Dict::new()));
            if let Value::Dict(_, inner) = entry {
                insert(inner, rest, value);
            }
        }
    }
}
