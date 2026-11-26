//! Typed explicit registration: the bridge is added before the features that satisfy it,
//! and `build` still compiles because all required contracts are provided by the end.
use bridge_ab::BridgeAB;
use feature_a::FeatureA;
use feature_b::FeatureB;
use kernel::explicit::TypedApp;

fn main() {
    let app = TypedApp::new().add(BridgeAB).add(FeatureB).add(FeatureA).build();
    app.report("typed_full");
}
