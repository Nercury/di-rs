//! Contracts owned by the kernel, so features integrate without depending on each other:
//! feature-a provides [`Greeter`], feature-b provides [`Audit`], bridge-ab needs both.

use crate::container::{Container, ServiceKey};

pub trait Greeter: Send + Sync {
    fn greet(&self, who: &str) -> String;
}

pub trait Audit: Send + Sync {
    fn record(&self, event: String);
    fn events(&self) -> Vec<String>;
}

pub const GREETER: ServiceKey = ServiceKey::of::<dyn Greeter>("Greeter");
pub const AUDIT: ServiceKey = ServiceKey::of::<dyn Audit>("Audit");

/// Uses whatever is present: greets once, then reads the audit log. When bridge-ab is active
/// the greeting shows up in the log.
pub fn exercise(container: &Container) -> String {
    let greeting = container.get::<dyn Greeter>().map(|g| g.greet("world"));
    let audit = container.get::<dyn Audit>().map(|a| a.events());
    format!("greeting={greeting:?} audit={audit:?}")
}
