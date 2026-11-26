//! Integration of features A and B through kernel contracts only. This crate depends on
//! `kernel`, not on `feature-a` or `feature-b`, so an app can link it while either is absent.
//! It activates only when both `Greeter` and `Audit` are provided; then it decorates the
//! greeter so every greeting is recorded in the audit log.
#![forbid(unsafe_code)]

use kernel::auto::{BRIDGES, BridgeDecl};
use kernel::container::{Container, ServiceKey};
use kernel::contracts::{AUDIT, Audit, GREETER, Greeter};
use kernel::explicit::{App, Cons, Nil, Plugin, TypedPlugin};
use linkme::distributed_slice;
use std::sync::Arc;

struct AuditedGreeter {
    inner: Arc<dyn Greeter>,
    audit: Arc<dyn Audit>,
}

impl Greeter for AuditedGreeter {
    fn greet(&self, who: &str) -> String {
        self.audit.record(format!("greeted {who}"));
        self.inner.greet(who)
    }
}

pub const REQUIRES: &[ServiceKey] = &[GREETER, AUDIT];

pub fn missing(container: &Container) -> Vec<&'static str> {
    REQUIRES.iter().filter(|key| !container.has(**key)).map(|key| key.name).collect()
}

pub fn activate(container: &mut Container) {
    let (Some(inner), Some(audit)) = (container.get::<dyn Greeter>(), container.get::<dyn Audit>())
    else {
        return;
    };
    container.provide::<dyn Greeter>(Arc::new(AuditedGreeter { inner, audit }));
}

// Auto-discovered route: kernel::auto::boot checks REQUIRES before calling `activate`.
#[distributed_slice(BRIDGES)]
static BRIDGE_AB: BridgeDecl = BridgeDecl { name: "bridge-ab", requires: REQUIRES, activate };

/// Explicit route: the same check, done in `finish` after every plugin was built.
pub struct BridgeAB;

impl Plugin for BridgeAB {
    fn name(&self) -> &'static str {
        "bridge-ab"
    }
    fn build(&self, _app: &mut App) {}
    fn finish(&self, app: &mut App) {
        let missing = missing(&app.container);
        if missing.is_empty() {
            activate(&mut app.container);
            app.log.push("bridge-ab active".to_string());
        } else {
            app.log.push(format!("bridge-ab skipped, missing {missing:?}"));
        }
    }
}

impl TypedPlugin for BridgeAB {
    type Provides = Nil;
    type Requires = Cons<dyn Greeter, Cons<dyn Audit, Nil>>;
}
