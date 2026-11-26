//! A duplicate provider reached through a nested chain, as in froodi's `registry!`
//! (o_froodi_duplicate_provider): `build` requires `Registry<..>: IntoRegistry<P>`, whose impl
//! needs `Needs<u32>: Link<Tree, P>`, whose impl needs `Tree: ProviderPath<u32, P>`, and two tree
//! positions provide `u32`. Stable 1.100 reports E0283 with the two matching impls and the
//! "required for" chain. Nightly 1.102's next-generation solver reports a bare E0282 "type
//! annotations needed" without either; `-Znext-solver=coherence` restores E0283. A duplicate in a
//! direct bound stays E0283 on nightly (h_provides_tuple_snippet_duplicate).
//@ type: lib
//@ stable: error[E0283] "cannot infer type for type parameter `P` declared on the function `build`" "multiple `impl`s satisfying `Node<u32, Node<u32, ()>>: ProviderPath<u32, _>` found" "required for `Needs<u32>` to implement `Link<Node<u32, Node<u32, ()>>, _>`" "aborting due to 1 previous error"
//@ nightly: error[E0282] "cannot infer type for type parameter `P` declared on the function `build`" "aborting due to 1 previous error" !"multiple `impl`s" !"required for"
//@ nightly[-Znext-solver=coherence]: error[E0283] "multiple `impl`s satisfying `Node<u32, Node<u32, ()>>: ProviderPath<u32, _>` found" "aborting due to 1 previous error"

pub struct Here;
pub struct There<P>(P);

/// The provider tree: a cons list of provided types.
pub struct Node<H, R>(H, R);

#[diagnostic::on_unimplemented(message = "no registration provides `{T}`")]
pub trait ProviderPath<T, P> {}

impl<T, R> ProviderPath<T, Here> for Node<T, R> {}

impl<T, H, R: ProviderPath<T, P>, P> ProviderPath<T, There<P>> for Node<H, R> {}

/// A registration whose factory needs a `T`.
pub struct Needs<T>(T);

pub trait Link<Tree, P> {}

impl<Tree: ProviderPath<T, P>, T, P> Link<Tree, P> for Needs<T> {}

pub struct Registry<Tree, R>(Tree, R);

pub trait IntoRegistry<P> {}

impl<Tree, R: Link<Tree, P>, P> IntoRegistry<P> for Registry<Tree, R> {}

pub fn build<P>(_registry: impl IntoRegistry<P>) {}

pub fn single() {
    build(Registry(Node(7u32, Node(true, ())), Needs(0u32)));
}

pub fn duplicate() {
    build(Registry(Node(7u32, Node(3u32, ())), Needs(0u32)));
}
