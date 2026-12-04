// Check 4, the problem: a thread-safe-variant scope cannot be shared between threads through `Arc`,
// because its `Box<dyn Any + Send>` children are not `Sync`. Rejected build: `Arc<send::Scope<u64>>`
// read from two threads. Control (`--cfg control`): the same with the mutex-wrapped scope.
#![allow(dead_code)]

use std::sync::Arc;
use std::thread;

#[path = "../src/send.rs"]
mod send;
#[path = "../src/sync_via_mutex.rs"]
mod sync_via_mutex;

#[cfg(not(control))]
type SharedScope = send::Scope<u64>;
#[cfg(control)]
type SharedScope = sync_via_mutex::MutexScope<u64>;

pub fn share(deps: &send::Dependencies) -> u64 {
    let scope: Arc<SharedScope> = Arc::new(deps.create_dependencies(7u64).into());
    let reader = {
        let scope = Arc::clone(&scope);
        thread::spawn(move || scope.obj)
    };
    reader.join().unwrap() + scope.obj
}
