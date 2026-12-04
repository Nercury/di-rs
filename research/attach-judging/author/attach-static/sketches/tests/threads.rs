//! Cross-thread use needs no change to `di` and no bound in it: a registry is a struct of its
//! mods and a scope is a struct of the parent and its children, so the compiler derives `Send`
//! and `Sync` from what is stored. Single-threaded users pay nothing and may keep `Rc` in their
//! mods; the fixture `rc_scope_not_send` shows the error when such a scope is sent to a thread.
//!
//! Left open: nothing here makes a `!Sync` mod shareable. A registry is shared by `&`, so a mod
//! that holds an `Rc` makes the whole registry `!Sync`, and the fix is in that mod (`Arc`).

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use di::{Create, Mod, Registry};

struct Job(u32);

/// A mod whose state is shared across threads, so it uses `Arc` and an atomic.
struct CountJobs(Arc<AtomicU32>);

struct Counted(u32);

impl<C> Mod<Job, C> for CountJobs {
    type Child = Counted;

    fn attach(&self, job: &mut Job, _cx: &C) -> Counted {
        self.0.fetch_add(1, Ordering::Relaxed);
        Counted(job.0 * 10)
    }
}

fn assert_send<T: Send>(_: &T) {}
fn assert_sync<T: Sync>(_: &T) {}

#[test]
fn registry_shared_by_threads_and_scopes_sent_between_them() {
    let created = Arc::new(AtomicU32::new(0));
    let registry = Registry::new().with(di::parent::<Job>()).with(di::attach::<Job, _>(CountJobs(created.clone())));
    assert_sync(&registry);

    let results: Vec<u32> = thread::scope(|threads| {
        let workers: Vec<_> = (1..=4)
            .map(|n| {
                let registry = &registry;
                threads.spawn(move || {
                    let job = registry.create(Job(n));
                    assert_send(&job);
                    // The scope moves to yet another thread and dies there.
                    thread::spawn(move || job.child::<Counted, _>().0).join().unwrap()
                })
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().unwrap()).collect()
    });

    assert_eq!(results, [10, 20, 30, 40]);
    assert_eq!(created.load(Ordering::Relaxed), 4);
}
