//! The calls of `../../paths.rs` in the call forms of the research build, research/attach/di.

include!("../../paths.rs");

paths!(
    |cx, scope, args| emit: scope.emit::<Sum>(cx, args),
    emit_mut: scope.emit_mut::<SumMut>(cx, args),
    unheard: scope.emit::<Unheard>(cx, args),
    child: scope.child::<Part<2>>(),
    child_mut: scope.child_mut::<Part<3>>(),
    count: scope.child_count(),
    into: scope.into_parent(),
);
