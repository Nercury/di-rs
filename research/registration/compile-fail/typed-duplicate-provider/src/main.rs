//! Must not compile: an app-level plugin overrides `Greeter`, so two added plugins provide
//! it and the compiler cannot pick one position witness for bridge-ab's requirement.
use bridge_ab::BridgeAB;
use feature_a::FeatureA;
use feature_b::FeatureB;
use kernel::contracts::Greeter;
use kernel::explicit::{App, Cons, Nil, Plugin, TypedApp, TypedPlugin};
use std::sync::Arc;

struct Loud;

impl Greeter for Loud {
    fn greet(&self, who: &str) -> String {
        format!("HELLO, {who}")
    }
}

struct LoudGreeter;

impl Plugin for LoudGreeter {
    fn name(&self) -> &'static str {
        "loud-greeter"
    }
    fn build(&self, app: &mut App) {
        app.container.provide::<dyn Greeter>(Arc::new(Loud));
    }
}

impl TypedPlugin for LoudGreeter {
    type Provides = Cons<dyn Greeter, Nil>;
    type Requires = Nil;
}

fn main() {
    let app = TypedApp::new()
        .add(FeatureA)
        .add(FeatureB)
        .add(LoudGreeter)
        .add(BridgeAB)
        .build();
    app.report("typed_duplicate_provider");
}
