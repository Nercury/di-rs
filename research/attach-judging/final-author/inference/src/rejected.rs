//! The forms the compiler rejects, one feature each. Without the feature each item is in the
//! nearest form that compiles.

use di::Builder;

use crate::borrowing::{Edit, Paint, Panel};
use crate::nested::{Gutter, Widen};

/// Arguments can collect borrows that live as long as the arguments, but not borrows of the
/// parent or of the child: the hook gets those for the length of its own call only. Control: the
/// hook collects a copy.
pub fn collect(builder: &mut Builder) {
    #[cfg(not(feature = "collect_borrow_of_parent"))]
    builder.on_mut::<Edit>(|_, panel, edit| edit.notes.extend(panel.lines.first().cloned()));
    #[cfg(feature = "collect_borrow_of_parent")]
    builder.on_mut::<Edit>(|_, panel, edit| edit.seen.extend(panel.lines.first().map(|line| line.as_str())));
}

/// A hook returns nothing. Control: the statement ends in a semicolon.
pub fn returns(builder: &mut Builder) {
    let attached = builder.attach(|_, _: &mut Gutter| std::cell::Cell::new(0u32));
    #[cfg(not(feature = "hook_returns_value"))]
    attached.on_mut::<Widen>(|_, _, widened, _| {
        widened.replace(1);
    });
    #[cfg(feature = "hook_returns_value")]
    attached.on_mut::<Widen>(|_, _, widened, _| widened.replace(1));
}

pub struct Config {
    pub prefix: String,
}

/// A hook is kept in the registry, so it cannot borrow the configuration its registration
/// function was given. Control: it takes a copy of what it needs.
pub fn configured(builder: &mut Builder, config: &Config) {
    #[cfg(not(feature = "hook_borrows_config"))]
    {
        let prefix = config.prefix.clone();
        builder.on::<Paint>(move |_, _, out| out.push_str(&prefix));
    }
    #[cfg(feature = "hook_borrows_config")]
    builder.on::<Paint>(|_, _, out| out.push_str(&config.prefix));
}

/// A hook handed through a helper of the mod author's own (here one that does nothing but pass
/// it on). Control: the helper's signature repeats the hook's.
#[cfg(not(feature = "closure_through_helper"))]
fn traced(
    hook: impl Fn(di::Cx<'_>, &Panel, &mut &mut String) + 'static,
) -> impl Fn(di::Cx<'_>, &Panel, &mut &mut String) {
    hook
}

#[cfg(feature = "closure_through_helper")]
fn traced<F>(hook: F) -> F {
    hook
}

pub fn through_helper(builder: &mut Builder) {
    builder.on::<Paint>(traced(|_, panel, out| out.push_str(&panel.lines.len().to_string())));
}

/// A function used as a hook of a shared event that asks for its child mutably. Control: `&`.
pub struct Ticks(pub u32);

#[cfg(not(feature = "fn_item_wrong_mutability"))]
fn ticked(_: di::Cx<'_>, _: &Panel, ticks: &Ticks, out: &mut &mut String) {
    out.push_str(&ticks.0.to_string());
}

#[cfg(feature = "fn_item_wrong_mutability")]
fn ticked(_: di::Cx<'_>, _: &Panel, ticks: &mut Ticks, out: &mut &mut String) {
    ticks.0 += 1;
    out.push_str(&ticks.0.to_string());
}

pub fn function_hook(builder: &mut Builder) {
    builder.attach(|_, _: &mut Panel| Ticks(0)).on::<Paint>(ticked);
}
