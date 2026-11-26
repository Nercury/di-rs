//! Control for h_missing_dep_projection_bound, differing only in how the provider bound is
//! written: binding the projection to a parameter (`R: Link<Tree, P, Provider = X>`,
//! `X: SyncProvider`) instead of bounding `R::Provider` directly. The meaning is the same, and
//! the nested `on_unimplemented` text "no registration provides `u32`" survives on nightly 1.102
//! with the next-generation solver as well, so a registry can keep custom missing-dependency
//! errors by writing provider checks this way.
//@ type: lib
//@ stable: error[E0277] "no registration provides `u32`" "`u32` is requested here" "aborting due to 1 previous error"
//@ nightly: error[E0277] "no registration provides `u32`" "`u32` is requested here" "aborting due to 1 previous error"
//@ nightly[-Znext-solver=coherence]: error[E0277] "no registration provides `u32`" "aborting due to 1 previous error"

pub struct Here;
pub struct There<P>(P);

/// The provider tree: a cons list of provided types.
pub struct Node<H, R>(H, R);

#[diagnostic::on_unimplemented(message = "no registration provides `{T}`", label = "`{T}` is requested here")]
pub trait ProviderPath<T, P> {
    type Provider;
}

impl<T, R> ProviderPath<T, Here> for Node<T, R> {
    type Provider = T;
}

impl<T, H, R: ProviderPath<T, P>, P> ProviderPath<T, There<P>> for Node<H, R> {
    type Provider = R::Provider;
}

/// A registration whose factory needs a `T`.
pub struct Needs<T>(T);

pub trait Link<Tree, P> {
    type Provider;
}

impl<Tree: ProviderPath<T, P>, T, P> Link<Tree, P> for Needs<T> {
    type Provider = Tree::Provider;
}

/// A property of the selected provider (froodi checks sync vs async here); every type has it.
pub trait SyncProvider {}

impl<T> SyncProvider for T {}

pub struct Registry<Tree, R>(Tree, R);

pub trait IntoRegistry<P> {}

impl<Tree, R: Link<Tree, P, Provider = X>, P, X: SyncProvider> IntoRegistry<P> for Registry<Tree, R> {}

pub fn build<P>(_registry: impl IntoRegistry<P>) {}

pub fn present() {
    build(Registry(Node(7u32, ()), Needs(0u32)));
}

pub fn missing() {
    build(Registry(Node(true, ()), Needs(0u32)));
}
