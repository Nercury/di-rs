//! Plugins: the unit in which a mod crate registers, identified by its type.
//!
//! The builder keeps which plugin types ran, which are disabled or replaced, and which are
//! required, and [`Builder::build`] reports what does not add up. While a plugin registers, the
//! builder knows its type name and puts it next to the place of every registration.

use std::any::{TypeId, type_name};
use std::collections::hash_map::Entry;

use crate::Builder;
use crate::error::Place;

/// What a mod crate exports: a value whose type registers the crate's mods, its hooks and the
/// plugins it builds on. The app adds it with [`Builder::add`]; its type identifies it for
/// [`Builder::add`], [`Builder::require`], [`Builder::disable`] and [`Builder::replace`].
///
/// ```
/// # struct Window;
/// # struct Logger { sink: Option<std::sync::Arc<str>> }
/// // In the mod crate:
/// pub struct LoggerPlugin {
///     pub sink: Option<std::sync::Arc<str>>,
/// }
///
/// impl di::Plugin for LoggerPlugin {
///     fn register(self, builder: &mut di::Builder) {
///         let LoggerPlugin { sink } = self;
///         builder.attach(move |_, _: &mut Window| Logger { sink: sink.clone() });
///     }
/// }
///
/// // In the main crate:
/// let mut builder = di::Builder::new();
/// builder.add(LoggerPlugin { sink: None });
/// let registry = builder.build();
/// ```
///
/// `register` takes the plugin by value, so that its fields move into the closures it
/// registers. Everything registered while it runs is reported with the plugin's type name next
/// to the place of the call: in panics, in what [`Builder::build`] reports and in
/// [`Error::registered_by`](crate::Error::registered_by).
///
/// A plugin is a type of its own. A closure or a registration function is not a plugin: the
/// type is what `require`, `disable` and `replace` name.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a plugin",
    label = "`add`, `require`, `disable` and `replace` take a plugin: a type that implements \
             `di::Plugin`",
    note = "a mod crate exports its registration as `pub struct MyPlugin {{ .. }}` with `impl \
            di::Plugin for MyPlugin {{ fn register(self, builder: &mut di::Builder) {{ .. }} }}`"
)]
pub trait Plugin: 'static {
    /// Registers what the plugin brings: mods, hooks, and the plugins it builds on through
    /// [`Builder::add`] or [`Builder::require`]. Called by [`Builder::add`], at most once per
    /// plugin type.
    ///
    /// Called directly instead, it registers like any other code that holds the builder: the
    /// builder does not record that the plugin ran, and a later `add` of it runs it again.
    fn register(self, builder: &mut Builder);
}

/// What the builder keeps about plugins.
#[derive(Default)]
pub(crate) struct Plugins {
    /// The plugins that ran, by their type.
    ran: crate::Map<Ran>,
    /// The plugins that will not run, by their type.
    disabled: crate::Map<Disabled>,
    /// What plugins declared they need, checked by [`Builder::build`].
    required: Vec<Required>,
    /// The plugin registering now, if any: named next to the place of what it registers.
    pub(crate) running: Option<&'static str>,
}

/// A plugin that ran.
struct Ran {
    name: &'static str,
    site: Place,
    /// Whether the plugin type is zero-sized, so that running it again would do the same: then
    /// a second `add` is skipped, otherwise it panics.
    interchangeable: bool,
}

/// A plugin that will not run, where that was said, and whether something tried to run it
/// since.
struct Disabled {
    name: &'static str,
    site: Place,
    /// What runs in its place, from `replace`.
    by: Option<TypeId>,
    skipped: bool,
}

/// A plugin that another one, or the app, needs.
struct Required {
    key: TypeId,
    name: &'static str,
    site: Place,
}

/// Puts back the plugin that was registering when another one started.
struct Restore<'b> {
    builder: &'b mut Builder,
    running: Option<&'static str>,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        self.builder.plugins.running = self.running;
    }
}

impl Builder {
    /// Runs the registration of `plugin` unless a plugin of its type ran already or is
    /// disabled.
    ///
    /// The type identifies the plugin: `builder.add(PalettePlugin)` from every crate that builds
    /// on it registers it once. A plugin type with fields, configuration, runs once and panics
    /// when it is added again, since two values of it cannot be compared: a crate that needs a
    /// configured plugin declares that with [`Builder::require`] and leaves adding it to the app.
    ///
    /// # Panics
    ///
    /// If a plugin type that is not zero-sized is added a second time. The message names both
    /// places. Also whatever the plugin's registrations panic with: a child type that is
    /// attached twice, for one.
    #[track_caller]
    pub fn add<T: Plugin>(&mut self, plugin: T) {
        let interchangeable = size_of::<T>() == 0;
        if !self.claim::<T>(interchangeable) {
            return;
        }
        let outer = self.plugins.running.replace(type_name::<T>());
        // Restores the plugin that was registering before, also when `register` panics and the
        // caller catches the panic and goes on registering.
        let restore = Restore {
            builder: self,
            running: outer,
        };
        plugin.register(restore.builder);
    }

    /// Declares that a plugin of type `T` has to be added: [`Builder::build`] reports it if none
    /// was, or if it is disabled and not replaced.
    ///
    /// A plugin that builds on a plugin with configuration requires it and leaves adding it to
    /// the app; one that builds on a plugin without configuration can add it itself.
    #[track_caller]
    pub fn require<T: Plugin>(&mut self) {
        let site = self.place();
        self.plugins.required.push(Required {
            key: TypeId::of::<T>(),
            name: type_name::<T>(),
            site,
        });
    }

    /// Keeps plugins of type `T` from running: later `add`s of one do nothing.
    /// [`Builder::build`] reports a disabled plugin that nothing tried to add.
    ///
    /// # Panics
    ///
    /// If one ran already: disable plugins before adding what adds them.
    #[track_caller]
    pub fn disable<T: Plugin>(&mut self) {
        self.disable_key::<T>(None);
    }

    /// Runs `with` in place of the plugin of type `T`: `T` is disabled, `with` is added, and
    /// what requires `T` is satisfied by it.
    ///
    /// # Panics
    ///
    /// As [`Builder::disable`] and [`Builder::add`].
    #[track_caller]
    pub fn replace<T: Plugin, U: Plugin>(&mut self, with: U) {
        self.disable_key::<T>(Some(TypeId::of::<U>()));
        self.add(with);
    }

    /// Records that the plugin of type `K` runs now. Returns `false` if it is not to run:
    /// it is disabled, or it ran and is interchangeable with the one that ran.
    #[track_caller]
    fn claim<K: 'static>(&mut self, interchangeable: bool) -> bool {
        let key = TypeId::of::<K>();
        if let Some(disabled) = self.plugins.disabled.get_mut(&key) {
            disabled.skipped = true;
            return false;
        }
        let site = self.place();
        match self.plugins.ran.entry(key) {
            Entry::Occupied(first) => {
                let first = first.get();
                if interchangeable && first.interchangeable {
                    return false;
                }
                ran_twice(first.name, first.site, site)
            }
            Entry::Vacant(free) => free.insert(Ran {
                name: type_name::<K>(),
                site,
                interchangeable,
            }),
        };
        true
    }

    #[track_caller]
    fn disable_key<K: 'static>(&mut self, by: Option<TypeId>) {
        let site = self.place();
        if let Some(ran) = self.plugins.ran.get(&TypeId::of::<K>()) {
            disabled_too_late(ran.name, ran.site, site);
        }
        self.plugins
            .disabled
            .entry(TypeId::of::<K>())
            .or_insert(Disabled {
                name: type_name::<K>(),
                site,
                by,
                skipped: false,
            });
    }
}

impl Plugins {
    /// What [`Builder::build`] reports about `require` and `disable`.
    pub(crate) fn check(&self, problems: &mut Vec<String>) {
        for required in &self.required {
            let disabled = self.disabled.get(&required.key);
            let replaced = disabled.and_then(|disabled| disabled.by);
            if self.ran.contains_key(&required.key)
                || replaced.is_some_and(|by| self.ran.contains_key(&by))
            {
                continue;
            }
            let why = match disabled {
                Some(disabled) => format!("it is disabled at {}", disabled.site),
                None => "it was never added".to_string(),
            };
            problems.push(format!(
                "`{}` is required at {}, but {why}",
                required.name, required.site
            ));
        }
        for disabled in self.disabled.values() {
            if !disabled.skipped && disabled.by.is_none() {
                problems.push(format!(
                    "`{}` is disabled at {}, but nothing tried to add it",
                    disabled.name, disabled.site
                ));
            }
        }
    }
}

#[cold]
#[inline(never)]
#[track_caller]
fn ran_twice(name: &str, first: Place, again: Place) -> ! {
    panic!(
        "di: `{name}` was added at {first} and is added again at {again}; it has fields, \
         configuration that cannot be compared with the first, so the second cannot be skipped: \
         a plugin that builds on it declares that with `Builder::require` and leaves adding it \
         to the app"
    )
}

#[cold]
#[inline(never)]
#[track_caller]
fn disabled_too_late(name: &str, ran: Place, disable: Place) -> ! {
    panic!(
        "di: `{name}` is disabled at {disable}, but it was added already at {ran}; disable it \
         before what adds it"
    )
}
