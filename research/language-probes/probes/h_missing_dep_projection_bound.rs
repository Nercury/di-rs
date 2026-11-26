//! Reproduces without froodi why its missing-provider text disappears on nightly
//! (o_froodi_missing_provider). A type-level registry links a registration to its provider
//! through an inferred path `P` and puts a trait bound on an associated-type projection of that
//! link, `where R::Provider: SyncProvider` (froodi's `IntoRegistry` impl has
//! `<Root<Tree> as Link<Index<Tree>, Links>>::Linked: Collect`, which nightly names as the
//! unsatisfied requirement). The bound itself always holds. Stable 1.100 prints the
//! `on_unimplemented` text of the nested `ProviderPath` trait. Nightly 1.102's next-generation
//! trait solver reports only the root bound ("the trait bound `Registry<..>: IntoRegistry<_>` is
//! not satisfied"); `-Znext-solver=coherence` brings the text back.
//! h_missing_dep_projection_bound_eq writes the same bound without a projection and keeps it;
//! froodi has a second projection bound one layer down (h_missing_dep_projection_bound_inner).
//@ type: lib
//@ stable: error[E0277] "no registration provides `u32`" "`u32` is requested here" "required for `Registry<Node<bool, ()>, Needs<u32>>` to implement `IntoRegistry<There<_>>`" "aborting due to 1 previous error"
//@ nightly: error[E0277] "the trait bound `Registry<Node<bool, ()>, Needs<u32>>: IntoRegistry<_>` is not satisfied" "aborting due to 1 previous error" !"no registration provides"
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

impl<Tree, R: Link<Tree, P>, P> IntoRegistry<P> for Registry<Tree, R> where R::Provider: SyncProvider {}

pub fn build<P>(_registry: impl IntoRegistry<P>) {}

pub fn present() {
    build(Registry(Node(7u32, ()), Needs(0u32)));
}

pub fn missing() {
    build(Registry(Node(true, ()), Needs(0u32)));
}
