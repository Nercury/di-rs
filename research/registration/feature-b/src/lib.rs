//! Feature B: provides the kernel's `Audit` contract (an in-memory event log). Discoverable
//! through `kernel::auto::FEATURES` and addable explicitly as [`FeatureB`].
#![forbid(unsafe_code)]

use kernel::auto::{FEATURES, FeatureDecl};
use kernel::container::Container;
use kernel::contracts::Audit;
use kernel::explicit::{App, Cons, Nil, Plugin, TypedPlugin};
use linkme::distributed_slice;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct MemoryAudit {
    events: Mutex<Vec<String>>,
}

impl Audit for MemoryAudit {
    fn record(&self, event: String) {
        self.events.lock().unwrap().push(event);
    }
    fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }
}

pub fn register(container: &mut Container) {
    container.provide::<dyn Audit>(Arc::new(MemoryAudit::default()));
}

#[distributed_slice(FEATURES)]
static FEATURE_B: FeatureDecl = FeatureDecl { name: "feature-b", register };

pub struct FeatureB;

impl Plugin for FeatureB {
    fn name(&self) -> &'static str {
        "feature-b"
    }
    fn build(&self, app: &mut App) {
        register(&mut app.container);
    }
}

impl TypedPlugin for FeatureB {
    type Provides = Cons<dyn Audit, Nil>;
    type Requires = Nil;
}
