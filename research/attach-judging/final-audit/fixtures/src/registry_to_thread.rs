//! The owner's hunch about threads: several single-threaded scope "islands" share one locked
//! registry. Control: two islands on one thread share the registry by reference. Rejected: the
//! second island lives on another thread and borrows the same registry.

use di::Builder;

pub struct Island(pub u32);

#[cfg(not(feature = "registry_to_thread"))]
pub fn islands() -> u32 {
    let mut builder = Builder::new();
    builder.attach(|_, island: &mut Island| island.0 += 1);
    let registry = builder.build();
    let here = registry.cx().create(Island(1));
    let there = registry.cx().create(Island(10));
    here.0 + there.0
}

#[cfg(feature = "registry_to_thread")]
pub fn islands() -> u32 {
    let mut builder = Builder::new();
    builder.attach(|_, island: &mut Island| island.0 += 1);
    let registry = builder.build();
    let here = registry.cx().create(Island(1));
    let there = std::thread::scope(|threads| threads.spawn(|| registry.cx().create(Island(10)).0).join().unwrap());
    here.0 + there
}
