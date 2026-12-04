//! The calls of `../../paths.rs` in the call forms of the `di` crate at the repository root.

include!("../../paths.rs");

paths!(
    |cx, scope, args| emit: cx.emit::<Sum>(scope, args),
    emit_mut: cx.emit_mut::<SumMut>(scope, args),
    unheard: cx.emit::<Unheard>(scope, args),
    child: Scope::child::<Part<2>>(scope),
    child_mut: Scope::child_mut::<Part<3>>(scope),
    count: Scope::child_count(scope),
    into: Scope::into_parent(scope),
);
