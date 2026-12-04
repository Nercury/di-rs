//! The registration trait (fallible/registrar): what a mod author sees when it goes wrong.

use trait_core::{Render, Window};

struct Panel;
struct Badge;

/// A hook for an event of another parent type, through the trait's handle.
fn registrar_wrong_parent_hook(registrar: &mut impl registrar::Registrar) {
    use registrar::Attach;
    #[cfg(not(feature = "registrar_wrong_parent_hook"))]
    registrar.attach(|_, _: &mut Window| Badge).on::<Render>(|_, _, _, _| {});
    #[cfg(feature = "registrar_wrong_parent_hook")]
    registrar.attach(|_, _: &mut Panel| Badge).on::<Render>(|_, _, _, _| {});
}

/// The hooks of a mod are methods of a second trait, which the mod crate has to import.
fn registrar_handle_trait_not_imported(registrar: &mut impl registrar::Registrar) {
    #[cfg(not(feature = "registrar_handle_trait_not_imported"))]
    use registrar::Attach;
    registrar.attach(|_, _: &mut Window| Badge).on::<Render>(|_, _, _, _| {});
}

/// A portable mod has no infallible `create`: the context it gets may belong to a registry
/// whose constructors fail. The control uses the fallible pair.
fn registrar_create_in_portable_mod(registrar: &mut impl registrar::Registrar) {
    use registrar::Context;
    #[cfg(not(feature = "registrar_create_in_portable_mod"))]
    registrar.try_attach(|cx, _: &mut Window| cx.try_create(Panel));
    #[cfg(feature = "registrar_create_in_portable_mod")]
    registrar.attach(|cx, _: &mut Window| registrar::Infallible::create(cx, Panel));
}
