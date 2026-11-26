//! Probe: an app without audit that compiles whether or not `users/audit` is on. It only reports
//! what it got, which shows that the feature set of a binary depends on which other packages
//! were selected in the same cargo invocation.

fn main() {
    println!(
        "RESULT app-plain-additive: users/audit compiled in = {}",
        users::bridge_feature::AUDIT_COMPILED_IN
    );
}
