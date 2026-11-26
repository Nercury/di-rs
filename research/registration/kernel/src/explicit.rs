//! Explicit registration (check 6): the app lists its features in code, Bevy style.
//!
//! [`App::add`] accepts any [`Plugin`] and stores it as `Box<dyn Plugin>`. A bridge looks for
//! its counterparts in [`Plugin::finish`], so a missing counterpart is found at runtime.
//!
//! [`TypedApp`] wraps the same `App` and accumulates each plugin's [`TypedPlugin::Provides`]
//! and [`TypedPlugin::Requires`] contract lists in its own type. [`TypedApp::build`] only
//! compiles when every required contract is provided by some added plugin, in any add order:
//!
//! ```
//! use kernel::explicit::{App, Cons, Nil, Plugin, TypedApp, TypedPlugin};
//! trait Audit {}
//! struct Bridge;
//! struct Auditor;
//! impl Plugin for Bridge { fn name(&self) -> &'static str { "bridge" } fn build(&self, _: &mut App) {} }
//! impl Plugin for Auditor { fn name(&self) -> &'static str { "auditor" } fn build(&self, _: &mut App) {} }
//! impl TypedPlugin for Bridge { type Provides = Nil; type Requires = Cons<dyn Audit, Nil>; }
//! impl TypedPlugin for Auditor { type Provides = Cons<dyn Audit, Nil>; type Requires = Nil; }
//! TypedApp::new().add(Bridge).add(Auditor).build(); // requirement added before its provider
//! ```
//!
//! Without a provider the same program is rejected:
//!
//! ```compile_fail,E0277
//! use kernel::explicit::{App, Cons, Nil, Plugin, TypedApp, TypedPlugin};
//! trait Audit {}
//! struct Bridge;
//! impl Plugin for Bridge { fn name(&self) -> &'static str { "bridge" } fn build(&self, _: &mut App) {} }
//! impl TypedPlugin for Bridge { type Provides = Nil; type Requires = Cons<dyn Audit, Nil>; }
//! TypedApp::new().add(Bridge).build(); // nobody provides `dyn Audit`
//! ```
//!
//! The typed list is also why the app cannot add plugins in a loop or behind a runtime `if`:
//! every `add` changes the type.
//!
//! ```compile_fail,E0308
//! use kernel::explicit::{App, Cons, Nil, Plugin, TypedApp, TypedPlugin};
//! trait Audit {}
//! struct Extra;
//! impl Plugin for Extra { fn name(&self) -> &'static str { "extra" } fn build(&self, _: &mut App) {} }
//! impl TypedPlugin for Extra { type Provides = Cons<dyn Audit, Nil>; type Requires = Nil; }
//! let enabled = std::env::args().count() > 1;
//! let mut app = TypedApp::new();
//! if enabled {
//!     app = app.add(Extra);
//! }
//! ```
//!
//! Two added plugins that provide the same contract (an app overriding a feature's service)
//! make the position witness ambiguous, so `build` fails with "type annotations needed"
//! (compile-fail/typed-duplicate-provider).

use crate::container::Container;
use std::marker::PhantomData;

pub trait Plugin: 'static {
    fn name(&self) -> &'static str;
    fn build(&self, app: &mut App);
    /// Runs after every plugin was built (Bevy's `Plugin::finish`); bridges look for their
    /// counterparts here.
    fn finish(&self, _app: &mut App) {}
}

#[derive(Default)]
pub struct App {
    pub container: Container,
    pub log: Vec<String>,
    plugins: Vec<Box<dyn Plugin>>,
}

impl App {
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds the plugin now; adding a plugin with the same name twice is ignored and logged.
    pub fn add(&mut self, plugin: impl Plugin) -> &mut Self {
        if self.plugins.iter().any(|p| p.name() == plugin.name()) {
            self.log.push(format!("duplicate {} ignored", plugin.name()));
            return self;
        }
        plugin.build(self);
        self.plugins.push(Box::new(plugin));
        self
    }

    pub fn plugin_names(&self) -> Vec<&'static str> {
        self.plugins.iter().map(|p| p.name()).collect()
    }

    /// Calls every plugin's `finish` in add order.
    pub fn finish(&mut self) -> &mut Self {
        let plugins = std::mem::take(&mut self.plugins);
        for plugin in &plugins {
            plugin.finish(self);
        }
        self.plugins = plugins;
        self
    }

    /// The line the runner checks.
    pub fn report(&self, bin: &str) {
        println!(
            "EXPLICIT bin={bin} plugins={:?} log={:?} {}",
            self.plugin_names(),
            self.log,
            crate::contracts::exercise(&self.container)
        );
    }
}

/// Type-level list, e.g. `Cons<dyn Greeter, Cons<dyn Audit, Nil>>`.
pub struct Nil;
pub struct Cons<H: ?Sized, T>(PhantomData<T>, PhantomData<H>);

/// Position witnesses that let the compiler locate an element in a list.
pub struct Here;
pub struct There<I>(PhantomData<I>);

#[diagnostic::on_unimplemented(
    message = "no plugin added to this TypedApp provides `{C}`",
    label = "`{C}` is required by an added plugin but provided by none",
    note = "add a plugin whose `TypedPlugin::Provides` contains `{C}`"
)]
pub trait Provides<C: ?Sized, I> {}
impl<C: ?Sized, T> Provides<C, Here> for Cons<C, T> {}
impl<C: ?Sized, H: ?Sized, T: Provides<C, I>, I> Provides<C, There<I>> for Cons<H, T> {}

/// Every contract in the list `R` is provided by `Self`.
#[diagnostic::on_unimplemented(
    message = "a plugin added to this TypedApp requires a contract no added plugin provides",
    label = "required contracts: `{R}`; provided: `{Self}`"
)]
pub trait ProvidesAll<R, I> {}
impl<L> ProvidesAll<Nil, Nil> for L {}
impl<L, H: ?Sized, T, IH, IT> ProvidesAll<Cons<H, T>, Cons<IH, IT>> for L where
    L: Provides<H, IH> + ProvidesAll<T, IT>
{
}

/// Type-level list concatenation.
pub trait Concat<R> {
    type Out;
}
impl<R> Concat<R> for Nil {
    type Out = R;
}
impl<H: ?Sized, T: Concat<R>, R> Concat<R> for Cons<H, T> {
    type Out = Cons<H, T::Out>;
}

pub trait TypedPlugin: Plugin {
    /// Contracts this plugin makes available, as a `Cons` list.
    type Provides;
    /// Contracts this plugin needs some other added plugin to provide.
    type Requires;
}

/// `P`: everything provided so far; `R`: everything required so far.
pub struct TypedApp<P, R> {
    app: App,
    _lists: PhantomData<(P, R)>,
}

impl TypedApp<Nil, Nil> {
    pub fn new() -> Self {
        TypedApp {
            app: App::new(),
            _lists: PhantomData,
        }
    }
}

impl Default for TypedApp<Nil, Nil> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P, R> TypedApp<P, R> {
    #[allow(clippy::should_implement_trait)]
    pub fn add<X>(
        mut self,
        plugin: X,
    ) -> TypedApp<<X::Provides as Concat<P>>::Out, <X::Requires as Concat<R>>::Out>
    where
        X: TypedPlugin,
        X::Provides: Concat<P>,
        X::Requires: Concat<R>,
    {
        self.app.add(plugin);
        TypedApp {
            app: self.app,
            _lists: PhantomData,
        }
    }

    /// Compiles only if `P` provides every contract in `R`; then runs `finish` as `App` does.
    pub fn build<I>(mut self) -> App
    where
        P: ProvidesAll<R, I>,
    {
        self.app.finish();
        self.app
    }
}
