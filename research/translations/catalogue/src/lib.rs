//! Shared vocabulary for feature crates that ship Fluent (`.ftl`)
//! translations, and the application-side merge that layers them per locale.
//!
//! This crate plays the role of Symfony's Translation component plus the
//! translator wiring in FrameworkBundle: every feature depends on it, so it is
//! where the catalogue type, the link-time registry and the merge live.
//!
//! * [`Catalogue`]: one feature's `.ftl` sources per locale. Features embed
//!   them with `include_str!`, so the text travels inside the feature's rlib.
//! * [`CATALOGUES`]: a `linkme` distributed slice; each linked feature adds its
//!   catalogue at link time (check 3). Slice order is whatever the linker
//!   produced, so nothing here derives precedence from it.
//! * [`Stack`]: the application's explicit precedence list, bottom-up. It
//!   builds one `FluentBundle` per locale. `base` layers go in with
//!   `FluentBundle::add_resource`: an id that is already in the bundle keeps
//!   its first definition and the new one is reported as a collision. `over`
//!   layers go in with `FluentBundle::add_resource_overriding`: the new
//!   definition replaces the old one. [`Report`] records which layer answers
//!   every id, which definitions were replaced, and message/term name clashes.
//! * [`Chain`]: per-message locale fallback across bundles, which fluent-bundle
//!   itself does not do (check 2). [`negotiate`] orders the locales with
//!   fluent-langneg.
//!
//! Bundles are built with `use_isolating` off so check output can be compared
//! as plain strings; fluent-bundle's default wraps every placeable in U+2068 /
//! U+2069 isolation marks.
#![forbid(unsafe_code)]

use std::borrow::{Borrow, Cow};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use fluent_bundle::{FluentArgs, FluentBundle, FluentError, FluentResource};
use fluent_langneg::NegotiationStrategy;
use fluent_syntax::ast;
use unic_langid::LanguageIdentifier;

/// One `.ftl` source for one locale.
#[derive(Debug, Clone, Copy)]
pub struct Ftl {
    pub locale: &'static str,
    pub source: &'static str,
}

/// Everything one feature ships for translation.
#[derive(Debug)]
pub struct Catalogue {
    /// Name the application uses in its layer list.
    pub feature: &'static str,
    pub files: &'static [Ftl],
}

/// Link-time registry of every linked feature's catalogue.
#[linkme::distributed_slice]
pub static CATALOGUES: [&'static Catalogue];

/// The catalogue a linked feature registered under `feature`.
pub fn linked(feature: &str) -> Option<&'static Catalogue> {
    CATALOGUES.iter().copied().find(|c| c.feature == feature)
}

/// How a layer's resources enter the bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `add_resource`: an id already in the bundle keeps its definition; the
    /// new one is dropped and `FluentError::Overriding` is reported.
    Base,
    /// `add_resource_overriding`: the new definition replaces the old one.
    Over,
}

/// Fluent keeps messages and terms in one map keyed by the bare name (a
/// term's `-` is syntax, not part of the name), so the two kinds can clash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Message,
    Term,
}

/// Where a definition came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub feature: &'static str,
    pub locale: LanguageIdentifier,
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.feature, self.locale)
    }
}

/// A catalogue file that did not parse, or named an invalid locale.
#[derive(Debug)]
pub struct ParseError {
    pub feature: &'static str,
    pub locale: &'static str,
    pub errors: Vec<String>,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}: {}", self.feature, self.locale, self.errors.join("; "))
    }
}

struct Layer {
    feature: &'static str,
    mode: Mode,
    resources: Vec<(LanguageIdentifier, FluentResource)>,
}

/// Parsed catalogues in precedence order, lowest first. Bundles borrow the
/// parsed resources from here, so one parse serves every bundle that needs a
/// resource (an `en` resource is shared by the `en` and flattened `en-GB`
/// bundles) without `Rc` or `Arc`.
#[derive(Default)]
pub struct Stack {
    layers: Vec<Layer>,
}

impl Stack {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `catalogue` as a base layer (see [`Mode::Base`]).
    pub fn base(self, catalogue: &'static Catalogue) -> Result<Self, ParseError> {
        self.push(catalogue, Mode::Base)
    }

    /// Adds `catalogue` above everything added so far (see [`Mode::Over`]).
    pub fn over(self, catalogue: &'static Catalogue) -> Result<Self, ParseError> {
        self.push(catalogue, Mode::Over)
    }

    /// Parses `catalogue` and adds it with higher precedence than every layer
    /// added before it.
    pub fn push(mut self, catalogue: &'static Catalogue, mode: Mode) -> Result<Self, ParseError> {
        let mut resources = Vec::with_capacity(catalogue.files.len());
        for file in catalogue.files {
            let fail = |errors: Vec<String>| ParseError {
                feature: catalogue.feature,
                locale: file.locale,
                errors,
            };
            let locale: LanguageIdentifier =
                file.locale.parse().map_err(|e| fail(vec![format!("{e}")]))?;
            // FluentResource owns its source text, so the embedded
            // `&'static str` is copied once here.
            let resource = FluentResource::try_new(file.source.to_owned())
                .map_err(|(_, errors)| fail(errors.iter().map(|e| format!("{e:?}")).collect()))?;
            resources.push((locale, resource));
        }
        self.layers.push(Layer {
            feature: catalogue.feature,
            mode,
            resources,
        });
        Ok(self)
    }

    /// Feature names, lowest precedence first.
    pub fn features(&self) -> Vec<&'static str> {
        self.layers.iter().map(|l| l.feature).collect()
    }

    /// Every locale some layer ships.
    pub fn locales(&self) -> BTreeSet<LanguageIdentifier> {
        self.layers
            .iter()
            .flat_map(|l| l.resources.iter().map(|(locale, _)| locale.clone()))
            .collect()
    }

    /// One bundle with exactly `locale`'s resources from every layer, added
    /// bottom-up in each layer's [`Mode`]. Other locales are not consulted:
    /// fallback is [`Chain`]'s job, or [`Stack::flattened`]'s.
    pub fn bundle(&self, locale: &LanguageIdentifier) -> Built<'_> {
        let mut b = Builder::new(locale.clone());
        for layer in &self.layers {
            for (l, res) in layer.resources.iter().filter(|(l, _)| l == locale) {
                b.add(layer.feature, layer.mode, l, res);
            }
        }
        b.finish()
    }

    /// One bundle for `chain[0]` that also contains every fallback locale's
    /// messages, so no runtime fallback is needed and references between
    /// messages resolve across locales. `chain` is most specific first
    /// (`[en-GB, en]`); resources are added least specific first, so a more
    /// specific locale replaces a fallback definition. [`Order`] decides
    /// whether locale specificity or layer precedence wins when both apply.
    /// Only the least specific locale's base layers use `add_resource`; every
    /// later resource overrides.
    pub fn flattened(&self, chain: &[LanguageIdentifier], order: Order) -> Built<'_> {
        let mut b = Builder::new(chain[0].clone());
        let least = chain.last();
        let steps: Vec<(&Layer, &LanguageIdentifier)> = match order {
            Order::LocaleMajor => chain
                .iter()
                .rev()
                .flat_map(|locale| self.layers.iter().map(move |layer| (layer, locale)))
                .collect(),
            Order::LayerMajor => self
                .layers
                .iter()
                .flat_map(|layer| chain.iter().rev().map(move |locale| (layer, locale)))
                .collect(),
        };
        for (layer, locale) in steps {
            let mode = if Some(locale) == least {
                layer.mode
            } else {
                Mode::Over
            };
            for (l, res) in layer.resources.iter().filter(|(l, _)| l == locale) {
                b.add(layer.feature, mode, l, res);
            }
        }
        b.finish()
    }
}

/// Merge order for [`Stack::flattened`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// All layers of the fallback locale, then all layers of the requested
    /// locale: any layer's `en-GB` beats every layer's `en`. This is what
    /// per-message fallback across per-locale bundles (and Symfony) does.
    LocaleMajor,
    /// Layer by layer, each with its fallback and specific locale: a higher
    /// layer's `en` beats a lower layer's `en-GB`.
    LayerMajor,
}

/// A built bundle plus what the merge did.
pub struct Built<'s> {
    pub bundle: FluentBundle<&'s FluentResource>,
    pub report: Report,
}

/// What a merge did, per id. Term ids carry their leading `-`.
#[derive(Debug, Default)]
pub struct Report {
    /// The definition that answers each id.
    pub winners: BTreeMap<String, Origin>,
    /// `(id, replaced, replacing)` for every definition an `over` step replaced.
    pub overrides: Vec<(String, Origin, Origin)>,
    /// Errors `add_resource` returned on `base` steps (duplicate ids), with
    /// the origin of the definition that was dropped.
    pub collisions: Vec<(Origin, FluentError)>,
    /// `(name, earlier, later)` where a message and a term share a name and
    /// therefore one bundle slot.
    pub kind_clashes: Vec<(String, Origin, Origin)>,
}

struct Builder<'s> {
    bundle: FluentBundle<&'s FluentResource>,
    report: Report,
    slots: HashMap<&'s str, (Kind, Origin)>,
}

impl<'s> Builder<'s> {
    fn new(locale: LanguageIdentifier) -> Self {
        let mut bundle = FluentBundle::new(vec![locale]);
        bundle.set_use_isolating(false);
        Builder {
            bundle,
            report: Report::default(),
            slots: HashMap::new(),
        }
    }

    fn add(
        &mut self,
        feature: &'static str,
        mode: Mode,
        locale: &LanguageIdentifier,
        res: &'s FluentResource,
    ) {
        let origin = Origin {
            feature,
            locale: locale.clone(),
        };
        for (name, kind) in ids(res) {
            match self.slots.get(name) {
                Some((prev_kind, prev)) => {
                    if *prev_kind != kind {
                        self.report.kind_clashes.push((
                            name.to_owned(),
                            prev.clone(),
                            origin.clone(),
                        ));
                    }
                    if mode == Mode::Over {
                        self.report.overrides.push((
                            display_id(name, kind),
                            prev.clone(),
                            origin.clone(),
                        ));
                        self.slots.insert(name, (kind, origin.clone()));
                    }
                }
                None => {
                    self.slots.insert(name, (kind, origin.clone()));
                }
            }
        }
        match mode {
            Mode::Base => {
                if let Err(errors) = self.bundle.add_resource(res) {
                    self.report
                        .collisions
                        .extend(errors.into_iter().map(|e| (origin.clone(), e)));
                }
            }
            Mode::Over => self.bundle.add_resource_overriding(res),
        }
    }

    fn finish(mut self) -> Built<'s> {
        self.report.winners = self
            .slots
            .into_iter()
            .map(|(name, (kind, origin))| (display_id(name, kind), origin))
            .collect();
        Built {
            bundle: self.bundle,
            report: self.report,
        }
    }
}

/// Message and term names a resource defines, in source order.
pub fn ids(res: &FluentResource) -> impl Iterator<Item = (&str, Kind)> {
    res.entries().filter_map(|entry| match entry {
        ast::Entry::Message(m) => Some((m.id.name, Kind::Message)),
        ast::Entry::Term(t) => Some((t.id.name, Kind::Term)),
        _ => None,
    })
}

fn display_id(name: &str, kind: Kind) -> String {
    match kind {
        Kind::Message => name.to_owned(),
        Kind::Term => format!("-{name}"),
    }
}

/// fluent-langneg's `Filtering` strategy: every available locale that matches
/// any requested one, best match first, then `default` if it is not already
/// in the list.
pub fn negotiate<'a>(
    requested: &[LanguageIdentifier],
    available: &'a [LanguageIdentifier],
    default: &'a LanguageIdentifier,
) -> Vec<&'a LanguageIdentifier> {
    fluent_langneg::negotiate_languages(
        requested,
        available,
        Some(default),
        NegotiationStrategy::Filtering,
    )
}

/// Per-message locale fallback: the first bundle that has the message formats
/// it. A message found in a bundle is formatted there even if formatting
/// reports errors; references inside it resolve only within that bundle.
pub struct Chain<'b, R> {
    bundles: Vec<&'b FluentBundle<R>>,
}

/// A formatted message and the bundle locale that answered.
#[derive(Debug)]
pub struct Formatted<'b> {
    pub value: Cow<'b, str>,
    pub locale: &'b LanguageIdentifier,
    pub errors: Vec<FluentError>,
}

impl<'b, R: Borrow<FluentResource>> Chain<'b, R> {
    pub fn new(bundles: impl IntoIterator<Item = &'b FluentBundle<R>>) -> Self {
        Chain {
            bundles: bundles.into_iter().collect(),
        }
    }

    pub fn format(&self, id: &str, args: Option<&FluentArgs<'_>>) -> Option<Formatted<'b>> {
        self.bundles.iter().find_map(|bundle| {
            let pattern = bundle.get_message(id)?.value()?;
            let mut errors = Vec::new();
            let value = bundle.format_pattern(pattern, args, &mut errors);
            Some(Formatted {
                value,
                locale: &bundle.locales[0],
                errors,
            })
        })
    }
}
