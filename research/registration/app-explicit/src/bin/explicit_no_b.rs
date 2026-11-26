//! Explicit registration that forgets feature B: compiles; the bridge skips itself at runtime.
use bridge_ab::BridgeAB;
use feature_a::FeatureA;
use kernel::explicit::App;

fn main() {
    let mut app = App::new();
    app.add(FeatureA).add(BridgeAB).add(FeatureA).finish();
    app.report("explicit_no_b");
}
