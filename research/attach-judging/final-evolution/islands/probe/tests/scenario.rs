//! I8: the editor scenario of research/attach on islands. Its four mod crates are compiled
//! UNCHANGED against `di-islands`; the base crate differs in its test sink alone, which is
//! `Arc<Mutex<..>>` instead of `Rc<RefCell<..>>` (see ../scenario-sync/core/Cargo.toml).

use std::thread;

use di::{Builder, Registry, Scope};
use editor_core::{Log, Window, WindowOps, open_window};

fn registry(log: &Log) -> Registry {
    let mut builder = Builder::new();
    mod_theme::register(&mut builder);
    mod_logger::register(&mut builder, Some(log.clone()));
    mod_statusbar::register(&mut builder, Some(log.clone()));
    mod_clock::register(&mut builder, Some(log.clone()));
    builder.build()
}

#[test]
fn i8_eight_islands_run_the_scenario_on_one_registry() {
    let log = Log::new();
    let registry = registry(&log);
    let registry = &registry;
    let rendered: Vec<String> = thread::scope(|threads| {
        let islands: Vec<_> = (0..8u32)
            .map(|n| {
                threads.spawn(move || {
                    let cx = registry.cx();
                    let mut window: Scope<Window> = open_window(cx, &format!("island-{n}"));
                    for _ in 0..n {
                        window.resize(cx, 640, 480);
                    }
                    window.render(cx)
                })
            })
            .collect();
        islands.into_iter().map(|island| island.join().expect("the island finished")).collect()
    });
    for (n, line) in rendered.iter().enumerate() {
        let size = if n == 0 { "800x600" } else { "640x480" };
        assert_eq!(*line, format!("island-{n} {size} dark resizes={n} status[clock]"));
    }
    // Every island dropped its window on its own thread: 8 clocks, 8 status bars, 8 loggers.
    let dropped = log.take();
    assert_eq!(dropped.len(), 24);
    assert_eq!(dropped.iter().filter(|line| line.as_str() == "clock dropped").count(), 8);
}
