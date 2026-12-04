//! A hook that rebuilds its child while an event is dispatched: the mod of `Host` attaches a
//! `Scope<Session>`, and its `Reload` hook creates a new session through the context and puts it
//! in the old one's place. The old scope dies inside the hook, children first; the new one has
//! the mods of `Session` applied; the mod's next hook of the same emit sees the new child.

use std::cell::RefCell;
use std::rc::Rc;

use di::{Builder, EventMut};

pub type Log = Rc<RefCell<Vec<String>>>;

pub struct Host {
    pub reloads: u32,
}

pub struct Session {
    pub id: u32,
    log: Log,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.log.borrow_mut().push(format!("session {} dropped", self.id));
    }
}

/// The child of the mod of `Session`.
pub struct Tracker(u32, Log);

impl Drop for Tracker {
    fn drop(&mut self) {
        self.1.borrow_mut().push(format!("tracker {} dropped", self.0));
    }
}

pub enum Reload {}

impl EventMut for Reload {
    type Parent = Host;
    type Args<'a> = ();
}

pub fn register(builder: &mut Builder, log: Log) {
    builder.attach(|_, session: &mut Session| Tracker(session.id, session.log.clone())); // ANNOTATION: the parent type
    builder
        .attach(move |cx, _: &mut Host| cx.create(Session { id: 1, log: log.clone() })) // ANNOTATION: the parent type
        .on_mut::<Reload>(|cx, host, session, _| {
            host.reloads += 1;
            let next = cx.create(Session { id: session.id + 1, log: session.log.clone() });
            // The old scope is dropped by this assignment: its tracker, then the session.
            *session = next;
        })
        .on_mut::<Reload>(|_, _, session, _| {
            let seen = format!("the next hook sees session {}", session.id);
            session.log.borrow_mut().push(seen);
        });
}

#[cfg(test)]
mod tests {
    use di::Scope;

    use super::*;

    #[test]
    fn a_hook_rebuilds_its_nested_scope() {
        let log = Log::default();
        let mut builder = Builder::new();
        register(&mut builder, log.clone());
        let registry = builder.build();
        let cx = registry.cx();
        let mut host = cx.create(Host { reloads: 0 });
        host.emit_mut::<Reload>(cx, &mut ());
        assert_eq!(log.take(), ["tracker 1 dropped", "session 1 dropped", "the next hook sees session 2"]);
        assert_eq!(host.reloads, 1);
        let session = host.child::<Scope<Session>>().expect("the session rides along");
        assert_eq!(session.child::<Tracker>().map(|tracker| tracker.0), Some(2));
        drop(host);
        assert_eq!(log.take(), ["tracker 2 dropped", "session 2 dropped"]);
    }
}
