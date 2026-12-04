//! Mods that ride inside their parent: the embedded-slot candidate for step 1 of the DI core
//! (`plans/di-core.md`).
//!
//! The one problem this build takes on: a value that is created because its parent is created,
//! may patch the parent while being created, rides along with the parent and dies with it. One
//! parent, one thread, constructors that neither fail nor wait, and no `unsafe`.
//!
//! # The design
//!
//! There is no wrapper type. A parent type opts in by embedding a [`Slot`] and implementing
//! [`Host`], and its mods then live inside it. The parent's crate also says what a mod is: either
//! a contract trait, whose methods the parent calls on its mods from its own methods (a slot of
//! `dyn Trait`), or nothing, in which case values only ride along (a slot of `dyn Any`). Mod
//! crates register constructors in a [`Registry`]. The parent's crate asks the registry to build
//! the parent and does not know which mods there are.
//!
//! ```
//! use std::any::Any;
//!
//! use di::{Host, Registry, Slot};
//!
//! // A core crate: the parent, its contract, and the one call into the registry.
//! pub struct Window {
//!     mods: Slot<dyn WindowMod>, // the first field: mods are dropped before the fields below
//!     pub title: String,
//!     pub width: u32,
//! }
//!
//! pub trait WindowMod: Any {
//!     fn on_resize(&mut self, _title: &mut String, _width: u32) {}
//! }
//! di::contract!(WindowMod);
//!
//! impl Host for Window {
//!     type Mod = dyn WindowMod;
//!     fn slot(&mut self) -> &mut Slot<dyn WindowMod> {
//!         &mut self.mods
//!     }
//! }
//!
//! pub fn open_window(registry: &Registry, title: &str) -> Window {
//!     registry.build(|mods| Window { mods, title: title.to_owned(), width: 800 })
//! }
//!
//! impl Window {
//!     pub fn resize(&mut self, width: u32) {
//!         self.width = width;
//!         // The slot and the fields beside it are borrowed at the same time.
//!         for m in self.mods.iter_mut() {
//!             m.on_resize(&mut self.title, width);
//!         }
//!     }
//! }
//!
//! // A mod crate: it depends on the core crate and adds its own mods.
//! pub struct Resizes(u32);
//!
//! impl WindowMod for Resizes {
//!     fn on_resize(&mut self, title: &mut String, _width: u32) {
//!         self.0 += 1;
//!         *title = format!("resized {} times", self.0);
//!     }
//! }
//!
//! pub fn register(registry: &mut Registry) {
//!     registry.patch(|_, window: &mut Window| window.title.push('*'));
//!     registry.attach(|_, _: &mut Window| Resizes(0));
//! }
//!
//! // The app: it runs each crate's registration, then uses the core crate's own API.
//! let mut registry = Registry::new();
//! register(&mut registry);
//! let mut window = open_window(&registry, "main");
//! assert_eq!(window.title, "main*");
//! window.resize(1024);
//! window.resize(640);
//! assert_eq!(window.title, "resized 2 times");
//! ```
//!
//! # What the build demonstrates
//!
//! The scenario is an editor: `core` defines `Window`, four mod crates depend on it, and `app`
//! runs each crate's registration. `app` checks the behaviour, `measure` counts and times it,
//! `fixtures` holds what must not compile. The numbers are from `measure` on 2026-11-26 (stable
//! 1.100.0, x86_64-pc-windows-msvc), where one small allocation and its free take 19 ns. How
//! they were taken, and why not more simply, is in `measure/src/timing.rs`.
//!
//! - **The parent is the handle.** `open_window` returns a `Window`, and its fields and methods
//!   are used directly. A mod with state, like the logger's resize count, needs no `Rc`: the
//!   window's `resize` borrows the slot and its other fields side by side and calls the contract.
//! - **Costs.** A slot is 16 bytes in the parent. A mod without a value allocates nothing. A mod
//!   with a value is one allocation, which also holds the link to the next mod. Creating and
//!   dropping a window with all four mods takes 5 allocations and about 127 ns, where the same
//!   behaviour written by hand takes 2 and about 59 ns. A window nobody mods takes no allocation
//!   and 8.5 ns, against 2.4 ns for a bare struct: one lookup of its type and a call that is not
//!   inlined. Calling the contract is one indirect call per mod, whether or not the mod overrides
//!   the method: a resize with two mods in the slot takes 3.2 ns, against 0.6 ns by hand.
//! - **Typed and erased slots.** With a contract the parent's behaviour reaches the mods, and
//!   only types that implement the contract can be attached. Without one, values ride along and
//!   are found by type; behaviour then changes through what a mod patched, or through hooks the
//!   parent keeps, which look their state up in the slot (`x5` in `app`).
//! - **Drop order comes from field order.** The slot is the parent's first field, and each mod's
//!   allocation holds the mods seated after it before its own value. A parent with a `Drop` impl
//!   of its own runs it while its mods are alive, unless it clears the slot there (`x2`).
//! - **Construction.** [`Registry::build`] is the only source of a slot, so a parent is not
//!   built without its mods and does not get them twice. A constructor gets `&mut` to a complete
//!   parent that already carries the earlier mods. If it panics, the parent is dropped like any
//!   value. A constructor may build other parents; a mod that always builds its own parent type
//!   is stopped after 128 nested builds.
//! - **The price of the direction.** The parent's crate depends on `di` in its type's layout and
//!   in its API, and it decides where mods can change behaviour. A type that was not written for
//!   mods gets the wrapper back: [`Hosted`], an ordinary host around the value, without a
//!   contract (`x1`).
//!
//! # Commands
//!
//! ```text
//! cargo +stable run -p app                 the scenario and the checks c1 to c11, x1 to x5
//! cargo +stable run --release -p measure   RESULT, DETAIL and VARIANT lines; about two minutes
//! cargo +stable run -p fixtures            what must not compile, with the compiler's output
//! cargo +stable test -p di                 the example above
//! cargo +stable test -p sketches           sketches for several parents and for threads
//! ```

#![forbid(unsafe_code)]

mod hosted;
mod registry;
mod slot;

pub use hosted::Hosted;
pub use registry::{Local, Mode, Registry, Shared};
pub use slot::{Admits, AsAny, Seat, Slot};

/// A parent type that carries its mods in a [`Slot`] it embeds.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no slot for mods",
    note = "a parent type embeds a `di::Slot` and implements `di::Host`",
    note = "a type that cannot do that is wrapped: register the mod for `di::Hosted<{Self}>` and build it with `Registry::host`"
)]
pub trait Host: Sized + 'static {
    /// The contract of this parent's mods: `dyn Trait` for a trait declared next to the parent,
    /// or `dyn Any` when values only ride along.
    type Mod: ?Sized + 'static;

    /// The embedded slot.
    fn slot(&mut self) -> &mut Slot<Self::Mod>;
}
