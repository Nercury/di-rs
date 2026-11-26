//! The two-layer form of h_missing_dep_projection_bound, shaped like froodi's linking chain:
//! `IntoRegistry` for `Registry` needs `Registration<D>: Link<..>` (froodi 1.0.0-beta.20 bounds
//! `<Root<Tree> as Link<..>>::Linked: Collect` there, src/registry/frontend.rs:256), and that
//! `Link` impl bounds the selected provider of the dependency (froodi:
//! `Deps::Providers: SupportsExecution<SyncExecution, Deps>`, src/registry/registration.rs:115).
//! Here the outer bound is already written as an equality (`Linked = L`, `L: Collect`) and only
//! the inner one bounds a projection (`D::Provider: SyncProvider`). Nightly 1.102 still drops
//! the `on_unimplemented` text and now names the inner bound ("the trait bound
//! `Registration<Needs<u32>>: Link<Node<bool, ()>, _>` is not satisfied"); with projections at
//! both layers (froodi, o_froodi_missing_provider) it names the outer one. So nightly reports the
//! trait of the outermost impl that bounds a projection, and every layer between the request and
//! the `on_unimplemented` trait has to avoid them. Stable 1.100 and `-Znext-solver=coherence`
//! print the text. h_missing_dep_projection_bound_inner_eq rewrites the inner bound too.
//@ type: lib
//@ stable: error[E0277] "no registration provides `u32`" "`u32` is requested here" "aborting due to 1 previous error"
//@ nightly: error[E0277] "the trait bound `Registration<Needs<u32>>: Link<Node<bool, ()>, _>` is not satisfied" "aborting due to 1 previous error" !"no registration provides"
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

// Inner layer: a bound on a projection.
impl<Tree, D: LinkDependency<Tree, P>, P> Link<Tree, P> for Registration<D>
where
    D::Provider: SyncProvider,
{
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
