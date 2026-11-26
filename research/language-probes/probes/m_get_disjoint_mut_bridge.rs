//! `HashMap::get_disjoint_mut` (stable since 1.86) returns several `&mut` into one map at once,
//! so a bridge closure `|&mut P1, &mut P2|` can run over a `TypeId`-keyed instance map without
//! storing bridged types as `Arc<Mutex<_>>`. It returns `None` for a missing key (bridge does not
//! fire) and panics if two keys are equal (P1 == P2), which a bridge API has to rule out.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::any::{Any, TypeId};
use std::collections::HashMap;

struct Router {
    routes: Vec<&'static str>,
}

struct Auth {
    protected: Vec<&'static str>,
}

struct Metrics;

type Instances = HashMap<TypeId, Box<dyn Any>>;

/// Runs `f` if both `P1` and `P2` instances exist; returns whether it ran.
fn bridge<P1: 'static, P2: 'static>(instances: &mut Instances, f: impl FnOnce(&mut P1, &mut P2)) -> bool {
    let [first, second] = instances.get_disjoint_mut([&TypeId::of::<P1>(), &TypeId::of::<P2>()]);
    match (first.and_then(|a| a.downcast_mut::<P1>()), second.and_then(|b| b.downcast_mut::<P2>())) {
        (Some(p1), Some(p2)) => {
            f(p1, p2);
            true
        }
        _ => false,
    }
}

fn main() {
    let mut instances: Instances = HashMap::new();
    instances.insert(TypeId::of::<Router>(), Box::new(Router { routes: vec!["/admin", "/health"] }));
    instances.insert(TypeId::of::<Auth>(), Box::new(Auth { protected: Vec::new() }));

    let ran = bridge::<Router, Auth>(&mut instances, |router, auth| {
        auth.protected.extend(router.routes.iter().filter(|r| r.starts_with("/admin")));
        router.routes.push("/login");
    });
    let skipped = !bridge::<Router, Metrics>(&mut instances, |_, _| unreachable!());

    let auth = instances[&TypeId::of::<Auth>()].downcast_ref::<Auth>().unwrap();
    let router = instances[&TypeId::of::<Router>()].downcast_ref::<Router>().unwrap();
    assert!(ran && skipped);
    assert_eq!(auth.protected, ["/admin"]);
    println!("RESULT bridge(Router, Auth) ran: {ran}; Auth.protected = {:?}; Router.routes = {:?}", auth.protected, router.routes);
    println!("RESULT bridge(Router, Metrics) skipped because Metrics is absent: {skipped}");
}
