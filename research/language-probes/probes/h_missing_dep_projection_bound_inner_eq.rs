//! Control for h_missing_dep_projection_bound_inner, differing only in the inner `Link` impl:
//! its provider bound binds the projection to a parameter (`D: LinkDependency<Tree, P,
//! Provider = X>`, `X: SyncProvider`) like the outer bound does, so no impl between `build` and
//! the `ProviderPath` bound bounds a projection, and nightly 1.102 prints the `on_unimplemented`
//! text "no registration provides `u32`" like stable 1.100.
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

/// A factory dependency on a `T`.
pub struct Needs<T>(T);

pub trait LinkDependency<Tree, P> {
    type Provider;
}

impl<Tree: ProviderPath<T, P>, T, P> LinkDependency<Tree, P> for Needs<T> {
    type Provider = Tree::Provider;
}

/// A property of the selected provider (froodi checks sync vs async here); every type has it.
pub trait SyncProvider {}

impl<T> SyncProvider for T {}

/// A registration whose factory has the dependency `D`.
pub struct Registration<D>(D);

pub trait Link<Tree, P> {
    type Linked;
}

// Inner layer: the projection bound to an impl parameter.
impl<Tree, D: LinkDependency<Tree, P, Provider = X>, P, X: SyncProvider> Link<Tree, P> for Registration<D> {
    type Linked = ();
}

pub trait Collect {}

impl Collect for () {}

pub struct Registry<Tree, R>(Tree, R);

pub trait IntoRegistry<P> {}

// Outer layer: the projection bound to an impl parameter.
impl<Tree, R: Link<Tree, P, Linked = L>, P, L: Collect> IntoRegistry<P> for Registry<Tree, R> {}

pub fn build<P>(_registry: impl IntoRegistry<P>) {}

pub fn present() {
    build(Registry(Node(7u32, ()), Registration(Needs(0u32))));
}

pub fn missing() {
    build(Registry(Node(true, ()), Registration(Needs(0u32))));
}
