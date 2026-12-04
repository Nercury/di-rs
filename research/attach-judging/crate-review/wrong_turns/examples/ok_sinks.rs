//! The fixes the docs name for a closure that may not capture an `Rc`: "A sink that the
//! closures write to is shared through an Arc, with a lock or an atomic inside, or the closure
//! is given plain data. State belongs in the child". Plus two the docs do not name: a channel
//! sender, and thread-bound state that is not captured at all (a thread-local).
//!
//! One registry, two threads, each with its own windows. Has to compile and run.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use di::{Builder, Scope};
use wrong_turns::{Render, Window};

thread_local! {
    /// Thread-bound state a hook reaches without capturing it.
    static RENDERED_HERE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The child holds an `Rc`: built per window from plain data the constructor captured.
struct Label {
    text: Rc<str>,
}

fn main() {
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let count = Arc::new(AtomicU32::new(0));
    let (sender, receiver) = mpsc::channel::<String>();
    let prefix = String::from("label of ");

    let mut builder = Builder::new();
    let (to_lines, to_count) = (Arc::clone(&lines), Arc::clone(&count));
    builder
        .attach(move |_, window: &mut Window| Label {
            text: Rc::from(format!("{prefix}{}", window.title)),
        })
        .on::<Render>(move |_, window, label, out| {
            out.push_str(&label.text);
            to_lines.lock().unwrap().push(window.title.clone());
            to_count.fetch_add(1, Ordering::Relaxed);
            sender.send(window.title.clone()).unwrap();
            RENDERED_HERE.with(|here| here.borrow_mut().push(window.title.clone()));
        });
    let registry = builder.build();

    thread::scope(|threads| {
        for name in ["left", "right"] {
            let cx = registry.cx();
            threads.spawn(move || {
                let window = cx.create(Window::new(name));
                let mut out = String::new();
                cx.emit::<Render>(&window, &mut &mut out);
                assert_eq!(out, format!("label of {name}"));
                assert_eq!(
                    Rc::strong_count(&Scope::child::<Label>(&window).unwrap().text),
                    1
                );
                // The thread-local saw this thread's window alone.
                RENDERED_HERE.with(|here| assert_eq!(*here.borrow(), [name]));
            });
        }
    });
    drop(registry);

    let mut sent: Vec<String> = receiver.iter().collect();
    sent.sort();
    let mut locked = lines.lock().unwrap().clone();
    locked.sort();
    assert_eq!(sent, ["left", "right"]);
    assert_eq!(locked, ["left", "right"]);
    assert_eq!(count.load(Ordering::Relaxed), 2);
    println!("ok");
}
