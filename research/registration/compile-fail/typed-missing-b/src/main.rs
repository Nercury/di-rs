//! Must not compile: bridge-ab requires `Audit`, and no plugin added to the TypedApp
//! provides it (feature B was forgotten).
use bridge_ab::BridgeAB;
use feature_a::FeatureA;
use kernel::explicit::TypedApp;

fn main() {
    let app = TypedApp::new().add(FeatureA).add(BridgeAB).build();
    app.report("typed_missing_b");
}
