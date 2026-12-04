//! Rejected: a scope whose child holds an `Rc` is moved to another thread. `di` has no `Send`
//! bound and no `unsafe impl`: a scope is `Send` exactly when the parent and every child are.
//! Control: the child holds an `Arc`.

use di::{Create, Mod};

#[cfg(not(feature = "control"))]
type Shared = std::rc::Rc<u32>;
#[cfg(feature = "control")]
type Shared = std::sync::Arc<u32>;

struct Job;

struct Share(Shared);

impl<C> Mod<Job, C> for Share {
    type Child = Shared;

    fn attach(&self, _job: &mut Job, _cx: &C) -> Shared {
        self.0.clone()
    }
}

fn main() {
    let registry = di::Registry::new().with(di::parent::<Job>()).with(di::attach::<Job, _>(Share(Shared::new(7))));
    let job = registry.create(Job);
    std::thread::spawn(move || drop(job)).join().unwrap();
}
