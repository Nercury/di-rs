//! Limitation: a trait with a generic associated type is not dyn compatible, so GAT-based
//! providers of borrowed values cannot be type-erased into a runtime registry
//! (`Box<dyn for<'a> Provider<Out<'a> = &'a str>>` is rejected).
//@ type: lib
//@ stable: error[E0038] "because it contains generic associated type `Out`"
//@ nightly: error[E0038] "because it contains generic associated type `Out`"

pub struct Request {
    pub user: String,
}

pub trait Provider {
    type Out<'req>;
    fn provide<'req>(&self, req: &'req Request) -> Self::Out<'req>;
}

pub type ErasedProvider = Box<dyn for<'a> Provider<Out<'a> = &'a str>>;

pub fn provide_erased<'req>(provider: &ErasedProvider, req: &'req Request) -> &'req str {
    provider.provide(req)
}
