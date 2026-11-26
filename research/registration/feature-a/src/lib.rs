//! Feature A: provides the kernel's `Greeter` contract. It is discoverable through
//! `kernel::auto::FEATURES` (linkme) and addable explicitly as [`FeatureA`]; both routes call
//! the same [`register`], so the only difference between them is discovery.
#![forbid(unsafe_code)]

use kernel::auto::{FEATURES, FeatureDecl};
use kernel::container::Container;
use kernel::contracts::Greeter;
use kernel::explicit::{App, Cons, Nil, Plugin, TypedPlugin};
use linkme::distributed_slice;
use std::sync::Arc;

struct PlainGreeter;

impl Greeter for PlainGreeter {
    fn greet(&self, who: &str) -> String {
        format!("hello, {who}")
    }
}

pub fn register(container: &mut Container) {
    container.provide::<dyn Greeter>(Arc::new(PlainGreeter));
}

#[distributed_slice(FEATURES)]
static FEATURE_A: FeatureDecl = FeatureDecl { name: "feature-a", register };

pub struct FeatureA;

impl Plugin for FeatureA {
    fn name(&self) -> &'static str {
        "feature-a"
    }
    fn build(&self, app: &mut App) {
        register(&mut app.container);
    }
}

impl TypedPlugin for FeatureA {
    type Provides = Cons<dyn Greeter, Nil>;
    type Requires = Nil;
}
