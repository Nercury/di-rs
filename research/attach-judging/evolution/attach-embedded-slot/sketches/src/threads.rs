//! Cross-thread use: a parent can go to another thread when its contract requires `Send`.
//!
//! Nothing in `di` changes for this and no other parent pays for it. A `Slot<M>` owns `M`
//! values, so a slot of `dyn Job` with `Job: Send` is `Send`, and so is the parent around it, by
//! the compiler's own rules and without an `unsafe impl`. A parent whose contract does not ask
//! for `Send` stays on its thread (the `not_send` fixture shows the rejection).
//!
//! What the sketch leaves out is the registry. It is made and used on one thread here, and only
//! what it builds leaves. Sharing the registry itself needs `Send + Sync` constructors, and that
//! has to become a choice of the registry's user.

use std::any::Any;

use di::{Host, Slot};

pub trait Job: Any + Send {
    fn run(&mut self) -> u64;
}

di::contract!(Job);

pub struct Worker {
    mods: Slot<dyn Job>,
    pub name: String,
}

impl Host for Worker {
    type Mod = dyn Job;

    fn slot(&mut self) -> &mut Slot<dyn Job> {
        &mut self.mods
    }
}

impl Worker {
    pub fn new(mods: Slot<dyn Job>, name: &str) -> Self {
        Worker { mods, name: name.to_owned() }
    }

    /// Runs every job and adds up what they return.
    pub fn run(&mut self) -> u64 {
        self.mods.iter_mut().map(|job| job.run()).sum()
    }
}

#[cfg(test)]
mod tests {
    use di::Registry;

    use super::{Job, Worker};

    /// Returns one more on every run.
    struct Counter(u64);

    impl Job for Counter {
        fn run(&mut self) -> u64 {
            self.0 += 1;
            self.0
        }
    }

    #[test]
    fn a_parent_with_a_send_contract_is_used_and_dropped_on_another_thread() {
        fn assert_send<T: Send>() {}
        assert_send::<Worker>();

        let mut registry = Registry::new();
        registry.attach(|_, _: &mut Worker| Counter(10));
        registry.attach(|_, worker: &mut Worker| {
            worker.name.push('!');
            Counter(100)
        });
        let worker = registry.build(|mods| Worker::new(mods, "w"));

        let handle = std::thread::spawn(move || {
            let mut worker = worker;
            let totals = (worker.run(), worker.run());
            (worker.name.clone(), totals)
        });
        let (name, totals) = handle.join().expect("the worker thread");
        assert_eq!(name, "w!");
        assert_eq!(totals, (11 + 101, 12 + 102));
    }
}
