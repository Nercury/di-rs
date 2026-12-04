//! Thread probes on unmodified attach-static.
use std::cell::Cell;
use std::rc::Rc;

use di::{Create, Mod, Registry};

fn assert_sync<T: Sync>(_: &T) {}

struct Job(u32);

/// A mod value that is `Sync` (it holds nothing) and builds a child that is NOT `Send`.
struct LocalCounter;
impl<C> Mod<Job, C> for LocalCounter {
    type Child = Rc<Cell<u32>>;
    fn attach(&self, job: &mut Job, _cx: &C) -> Rc<Cell<u32>> {
        Rc::new(Cell::new(job.0 * 10))
    }
}

/// The plan's first thread case: a registry shared across threads, each thread builds islands
/// whose children never leave it.
#[test]
fn t1_shared_registry_with_islands_that_are_not_send() {
    let registry = Registry::new().with(di::parent::<Job>()).with(di::attach::<Job, _>(LocalCounter));
    assert_sync(&registry);
    let results: Vec<u32> = std::thread::scope(|threads| {
        let workers: Vec<_> = (1..=4)
            .map(|n| {
                let registry = &registry;
                threads.spawn(move || {
                    let job = registry.create(Job(n));
                    job.child::<Rc<Cell<u32>>, _>().get()
                })
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().unwrap()).collect()
    });
    assert_eq!(results, [10, 20, 30, 40]);
}

/// The scenario's own mods, without sinks, in a registry: is it `Sync`? See the evo-fail bin
/// `scenario_registry_sync` for the compiler's answer (no: every mod holds an `Option<Rc<..>>`).
#[test]
fn t2_scenario_registry_is_usable_single_threaded() {
    use core::OpenWindow;
    let registry = Registry::new()
        .with(core::register())
        .with(mod_theme::register())
        .with(mod_logger::register(None))
        .with(mod_statusbar::register(None))
        .with(mod_clock::register(None));
    let window = core::open_window(&registry, "main");
    assert_eq!(window.render(), "main 800x600 dark resizes=0 status[clock]");
}
