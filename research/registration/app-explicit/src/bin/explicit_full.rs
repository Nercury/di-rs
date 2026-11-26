//! Bevy-style explicit registration of A, B and the bridge (trait objects, runtime checks).
use bridge_ab::BridgeAB;
use feature_a::FeatureA;
use feature_b::FeatureB;
use kernel::explicit::App;

fn main() {
    let mut app = App::new();
    app.add(FeatureA).add(FeatureB).add(BridgeAB).finish();
    app.report("explicit_full");
}
