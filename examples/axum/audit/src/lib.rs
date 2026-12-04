//! An audit log of operations: who did what to which subject, what changed, and how it ended.
//!
//! Two mods:
//!
//! - Of every [`Op`]: a [`Record`] child that collects the operation's [`Changed`] events and,
//!   when it is [`Finished`], sends an [`Entry`] to the writer. The feature that runs the
//!   operation does not know this crate.
//! - Of the [`App`]: the writer, a task that stores entries in the [`AuditLog`], kept as the
//!   app's child for as long as the app runs; and the `GET /audit` route. On [`Shutdown`] the
//!   writer stores what is queued and stops.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use app_core::{App, Changed, Finished, Op, Shutdown};
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use tokio::sync::mpsc::{self, UnboundedReceiver};
use tokio::task::JoinHandle;

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub actor: Option<String>,
    pub action: &'static str,
    pub subject: String,
    pub status: u16,
    pub changes: Vec<String>,
}

/// Where entries are stored; stands for a table or a file.
#[derive(Clone, Default)]
pub struct AuditLog(Arc<Mutex<Vec<Entry>>>);

impl AuditLog {
    pub fn entries(&self) -> Vec<Entry> {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Entry>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

enum Message {
    Entry(Entry),
    Stop,
}

/// What this crate attaches to every operation.
pub struct Record {
    changes: Vec<String>,
}

/// What this crate attaches to the app: the task that writes entries.
pub struct Writer {
    task: Option<JoinHandle<()>>,
}

impl Drop for Writer {
    /// An app dropped without [`Shutdown`] loses what is still queued.
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

pub struct AuditPlugin {
    /// Where the writer stores entries.
    pub log: AuditLog,
}

impl di::Plugin for AuditPlugin {
    fn register(self, builder: &mut di::Builder) {
        let AuditPlugin { log } = self;
        let (sender, receiver) = mpsc::unbounded_channel();
        // The receiver belongs to the writer of the one app. A constructor is `Fn` and runs for
        // every app this registry creates, so it cannot move the receiver out of what it captured:
        // it takes it out of a lock, and a second app gets none.
        let receiver = Arc::new(Mutex::new(Some(receiver)));
        let stop = sender.clone();
        builder
            .attach(move |_, app: &mut App| {
                let receiver = receiver
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take()
                    .expect("audit: one app per registry");
                let routes = Router::new()
                    .route("/audit", get(list))
                    .with_state(log.clone());
                app.router = std::mem::take(&mut app.router).merge(routes);
                Writer {
                    task: Some(tokio::spawn(write(receiver, log.clone()))),
                }
            })
            .on_mut::<Shutdown>(move |_, _, writer, shutdown| {
                // The senders live in the registry's closures, which outlive the app: the writer
                // cannot wait for the channel to close, it is told to stop.
                let _ = stop.send(Message::Stop);
                if let Some(task) = writer.task.take() {
                    shutdown.wait_for(async move {
                        let _ = task.await;
                    });
                }
            });

        builder
            .attach(|_, _: &mut Op| Record {
                changes: Vec::new(),
            })
            .on_mut::<Changed>(|_, _, record, change| record.changes.push(change.what.clone()))
            .on_mut::<Finished>(move |_, op, record, outcome| {
                let _ = sender.send(Message::Entry(Entry {
                    actor: op.actor.clone(),
                    action: op.action,
                    subject: op.subject.clone(),
                    status: outcome.status.as_u16(),
                    changes: std::mem::take(&mut record.changes),
                }));
            });
    }
}

async fn write(mut receiver: UnboundedReceiver<Message>, log: AuditLog) {
    while let Some(Message::Entry(entry)) = receiver.recv().await {
        log.lock().push(entry);
    }
}

async fn list(State(log): State<AuditLog>) -> Json<Vec<Entry>> {
    Json(log.entries())
}
