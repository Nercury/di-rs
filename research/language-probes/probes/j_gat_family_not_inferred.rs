//! Ergonomic cost of the GAT family workaround from j_gat_request_scoped: the family cannot be
//! inferred from the closure (a projection `Fam::Out<'req>` is not injective), so every closure
//! provider needs an explicit `from_fn::<StrFamily, _>(...)`.
//@ type: lib
//@ stable: error[E0283]
//@ nightly: error[E0283]

use std::marker::PhantomData;

pub struct Request {
    pub user: String,
}

pub trait Family {
    type Out<'req>;
}

pub struct StrFamily;

impl Family for StrFamily {
    type Out<'req> = &'req str;
}

pub struct FnProvider<Fam, F> {
    f: F,
    family: PhantomData<Fam>,
}

pub fn from_fn<Fam: Family, F>(f: F) -> FnProvider<Fam, F>
where
    F: for<'req> Fn(&'req Request) -> Fam::Out<'req>,
{
    FnProvider { f, family: PhantomData }
}

pub fn demo() {
    let _provider = from_fn(|req: &Request| req.user.as_str());
}
