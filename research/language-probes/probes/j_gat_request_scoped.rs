//! GATs carry request-scoped borrowed values through a generic constructor-registry signature
//! on stable: `trait Provider { type Out<'req>; fn provide<'req>(&self, req: &'req Request) ->
//! Self::Out<'req>; }`. A generic handler receives two providers' borrowed outputs, and handler
//! closures infer their higher-ranked signature from the GAT projections. Closure *providers*
//! need a "family" marker type that names the output for every lifetime (`StrFamily`), passed
//! explicitly (see j_gat_closure_generic_output and j_gat_family_not_inferred for why).
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::marker::PhantomData;

struct Request {
    user: String,
    path: String,
}

trait Provider {
    type Out<'req>;
    fn provide<'req>(&self, req: &'req Request) -> Self::Out<'req>;
}

struct CurrentUser;

impl Provider for CurrentUser {
    type Out<'req> = &'req str;
    fn provide<'req>(&self, req: &'req Request) -> &'req str {
        &req.user
    }
}

struct PathSegments;

impl Provider for PathSegments {
    type Out<'req> = Vec<&'req str>;
    fn provide<'req>(&self, req: &'req Request) -> Vec<&'req str> {
        req.path.split('/').filter(|segment| !segment.is_empty()).collect()
    }
}

/// Names a closure provider's output type for every borrow lifetime.
trait Family {
    type Out<'req>;
}

struct StrFamily;

impl Family for StrFamily {
    type Out<'req> = &'req str;
}

struct FnProvider<Fam, F> {
    f: F,
    family: PhantomData<Fam>,
}

impl<Fam: Family, F> Provider for FnProvider<Fam, F>
where
    F: for<'req> Fn(&'req Request) -> Fam::Out<'req>,
{
    type Out<'req> = Fam::Out<'req>;
    fn provide<'req>(&self, req: &'req Request) -> Fam::Out<'req> {
        (self.f)(req)
    }
}

/// The bound gives the closure its higher-ranked signature.
fn from_fn<Fam: Family, F>(f: F) -> FnProvider<Fam, F>
where
    F: for<'req> Fn(&'req Request) -> Fam::Out<'req>,
{
    FnProvider { f, family: PhantomData }
}

fn handle<A: Provider, B: Provider, R>(
    a: &A,
    b: &B,
    req: &Request,
    handler: impl for<'r> Fn(A::Out<'r>, B::Out<'r>) -> R,
) -> R {
    handler(a.provide(req), b.provide(req))
}

fn main() {
    let req = Request { user: "ada".into(), path: "/users/42/orders".into() };
    let out = handle(&CurrentUser, &PathSegments, &req, |user, segments| format!("{user} {segments:?}"));
    let first_segment = from_fn::<StrFamily, _>(|req: &Request| req.path.split('/').nth(1).unwrap_or(""));
    let out_fn = handle(&first_segment, &CurrentUser, &req, |segment, user| format!("{segment}/{user}"));
    assert_eq!(out, r#"ada ["users", "42", "orders"]"#);
    assert_eq!(out_fn, "users/ada");
    println!("RESULT handle(CurrentUser, PathSegments) with borrowed outputs -> {out}");
    println!("RESULT closure provider via from_fn::<StrFamily, _> -> {out_fn}");
}
