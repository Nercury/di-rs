//! "If a second destructor panics during that unwind the process aborts, as it does anywhere in
//! Rust." Runs src/bin/abort.rs and expects it to die after both destructors ran.

use std::process::Command;

#[test]
fn a_second_destructor_panic_during_the_unwind_aborts_the_process() {
    let output = Command::new(env!("CARGO_BIN_EXE_abort"))
        .output()
        .expect("the program starts");
    let printed = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "it died: {:?}", output.status);
    assert!(!printed.contains("survived"), "{printed}");
    // Newest first, and the second panic is what ends it.
    let newer = errors
        .find("drop newer")
        .expect("the newer child was dropped");
    let older = errors
        .find("drop older")
        .expect("the older child was dropped");
    assert!(newer < older, "{errors}");
}
