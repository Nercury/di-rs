//! di-modes: where the mode parameter shows.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use di_modes::{Builder, Cx, Islands, Local, Mode, Registry, Scope, Sendable};
use modes_core::Window;

struct Panel {
    title: String,
}

/// A mod that is generic over the mode cannot call `attach`: whether its closure fits depends on
/// the mode, and the bound cannot be written for a closure. The control names one mode.
#[cfg(not(feature = "modes_generic_mod"))]
fn modes_generic_mod(builder: &mut Builder<Islands>) {
    builder.attach(|_, panel: &mut Panel| panel.title.push('*'));
}
#[cfg(feature = "modes_generic_mod")]
fn modes_generic_mod<M: Mode>(builder: &mut Builder<M>) {
    builder.attach(|_, panel: &mut Panel| panel.title.push('*'));
}

/// The scenario's mod crates are written as `fn register(builder: &mut di::Builder)`: the default
/// mode. An app in `Islands` mode cannot run them.
fn modes_unchanged_mod_in_islands() {
    #[cfg(not(feature = "modes_unchanged_mod_in_islands"))]
    let mut builder = Builder::new();
    #[cfg(feature = "modes_unchanged_mod_in_islands")]
    let mut builder = Builder::<Islands>::in_mode();
    modes_mod_theme::register(&mut builder);
}

/// The same for the base crate: `open_window(cx: Cx<'_>, ..)` takes the `Cx` of the default mode.
fn modes_unchanged_core_in_islands() {
    #[cfg(not(feature = "modes_unchanged_core_in_islands"))]
    let registry = Builder::new().build();
    #[cfg(feature = "modes_unchanged_core_in_islands")]
    let registry = Builder::<Islands>::in_mode().build();
    let window = modes_core::open_window(registry.cx(), "main");
}

/// `Islands` rejects a registered closure that captures an `Rc`; the default mode takes it.
fn modes_rc_capture_in_islands() {
    #[cfg(not(feature = "modes_rc_capture_in_islands"))]
    let mut builder = Builder::<Local>::in_mode();
    #[cfg(feature = "modes_rc_capture_in_islands")]
    let mut builder = Builder::<Islands>::in_mode();
    let seen = Rc::new(Cell::new(0u32));
    builder.attach(move |_, _: &mut Panel| seen.set(seen.get() + 1));
}

/// `Sendable` rejects a child that holds an `Rc`; `Islands` takes it.
fn modes_rc_child_in_sendable() {
    #[cfg(not(feature = "modes_rc_child_in_sendable"))]
    let mut builder = Builder::<Islands>::in_mode();
    #[cfg(feature = "modes_rc_child_in_sendable")]
    let mut builder = Builder::<Sendable>::in_mode();
    builder.attach(|_, _: &mut Panel| Rc::new(Cell::new(0u32)));
}

/// A registration trait with the strictest bounds (`Send + Sync` closures, `Send` children)
/// still cannot be implemented for every mode at once: inside a generic impl nothing says that
/// such a closure fits the mode. The control implements it for one mode; the probe's library
/// (modes/probe/src/lib.rs) does that for each of the three.
trait Portable {
    fn attach_portable<P: 'static, C: Send + 'static>(
        &mut self,
        constructor: impl Fn(&mut P) -> C + Send + Sync + 'static,
    );
}

#[cfg(not(feature = "modes_blanket_registrar"))]
impl Portable for Builder<Sendable> {
    fn attach_portable<P: 'static, C: Send + 'static>(
        &mut self,
        constructor: impl Fn(&mut P) -> C + Send + Sync + 'static,
    ) {
        self.attach(move |_, parent: &mut P| constructor(parent));
    }
}
#[cfg(feature = "modes_blanket_registrar")]
impl<M: Mode> Portable for Builder<M> {
    fn attach_portable<P: 'static, C: Send + 'static>(
        &mut self,
        constructor: impl Fn(&mut P) -> C + Send + Sync + 'static,
    ) {
        self.attach(move |_, parent: &mut P| constructor(parent));
    }
}
