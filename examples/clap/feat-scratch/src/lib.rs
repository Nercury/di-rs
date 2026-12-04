//! A scratch directory per invocation: made on first use, removed when the invocation ends,
//! also when the command fails or panics.
//!
//! The directory belongs to the invocation, not to one command: every feature that runs
//! during it finds the same one with [`of`].

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use di::Scope;
use tool_core::Invocation;

/// The scratch directory of one invocation.
#[derive(Default)]
pub struct Scratch {
    dir: Option<PathBuf>,
}

impl Scratch {
    /// The directory, made on the first call: a run whose command needs no scratch space makes
    /// no directory.
    pub fn dir(&mut self) -> io::Result<&Path> {
        if self.dir.is_none() {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let name = format!(
                "tool-scratch-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&dir)?;
            self.dir = Some(dir);
        }
        Ok(self.dir.as_deref().expect("made above"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Some(dir) = &self.dir {
            // A destructor cannot report; a directory left behind is the temp dir's problem.
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// The scratch directory of `invocation`, if this feature is registered.
pub fn of(invocation: &mut Scope<Invocation>) -> Option<&mut Scratch> {
    Scope::child_mut(invocation)
}

/// Gives every invocation a [`Scratch`].
pub struct ScratchPlugin;

impl di::Plugin for ScratchPlugin {
    fn register(self, builder: &mut di::Builder) {
        builder.attach(|_, _: &mut Invocation| Scratch::default());
    }
}
