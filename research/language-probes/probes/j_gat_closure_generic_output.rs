//! Limitation that makes GATs necessary: a registry signature with a plain output type parameter,
//! `F: for<'req> Fn(&'req Request) -> T`, cannot accept a constructor returning a borrow of the
//! request, because one `T` cannot depend on the higher-ranked lifetime.
//@ type: lib
//@ stable: error "lifetime may not live long enough"
//@ nightly: error "lifetime may not live long enough"

pub struct Request {
    pub user: String,
}

pub fn register<T, F>(_ctor: F)
where
    F: for<'req> Fn(&'req Request) -> T,
{
}

pub fn demo() {
    register(|req: &Request| req.user.as_str());
}
