// Check 6: PoC constructors get `&P`, so a feature cannot register itself into its parent while it is
// constructed (here: add its route to a router). Rejected build: the PoC's `on_one`. Control
// (`--cfg control`): the identical call with the `revised` variant, whose constructors get `&mut P`,
// which must compile. The closure parameter type is left to inference so the same text fits both.
#![allow(dead_code)]

#[path = "../src/original.rs"]
mod original;
#[path = "../src/revised.rs"]
mod revised;

#[cfg(not(control))]
use original as variant;
#[cfg(control)]
use revised as variant;

pub struct Router {
    pub routes: Vec<&'static str>,
}

pub struct BlogFeature;

pub fn register(deps: &mut variant::Dependencies) {
    deps.on_one::<Router, _, _>(|_, router| {
        router.routes.push("/blog");
        BlogFeature
    });
}
