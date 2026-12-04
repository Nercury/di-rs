//! Mod author: the first attempt at `mod-autosave`, ported from the components candidate, where
//! every hook got `&mut`. The render hook hands its child, a nested scope, to a function that
//! wants it mutable. Control: the function takes `&Scope`.

use di::{Cx, Scope};
use editor_core::{Render, Window};

pub struct Autosave {
    pub label: String,
}

#[cfg(not(feature = "shared_hook_wants_mut_scope"))]
fn render_into(_cx: Cx<'_>, autosave: &Scope<Autosave>, out: &mut String) {
    out.push_str(&autosave.label);
}

#[cfg(feature = "shared_hook_wants_mut_scope")]
fn render_into(_cx: Cx<'_>, autosave: &mut Scope<Autosave>, out: &mut String) {
    out.push_str(&autosave.label);
}

pub fn register(builder: &mut di::Builder) {
    builder
        .attach(|cx, _: &mut Window| cx.create(Autosave { label: "autosave".to_string() }))
        .on::<Render>(|cx, _, autosave, render| render_into(cx, autosave, render.out));
}
