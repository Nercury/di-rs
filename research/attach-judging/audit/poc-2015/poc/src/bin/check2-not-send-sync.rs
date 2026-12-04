//! Check 2: the PoC's `Dependencies` and `Scope<T>` are neither `Send` nor `Sync`, because their
//! type-erased parts (`Box<dyn Fn(..)>` constructors, `Box<dyn Any>` children) carry no marker bounds.
//! The same facts are asserted statically in `src/assertions.rs`, which compiled into this binary.

use poc2015::harness::{CompileCheck, Report};

fn main() {
    let mut report = Report::default();
    // The expected texts are the facts both stable 1.100 and nightly 1.102 print; their headline
    // differs (nightly names std's internal `BoxRaw` as the unsatisfied type).
    report.compile(&CompileCheck::new(
        "check2/not-send",
        "check2_not_send.rs",
        &[
            "error[E0277]",
            "cannot be sent between threads safely",
            "required because it appears within the type `Box<dyn Fn(&Dependencies, &dyn Any) -> Box<dyn Any>>`",
            "required because it appears within the type `original::Dependencies`",
            "the trait `Send` is not implemented for `(dyn Any + 'static)`",
            "required because it appears within the type `original::Scope<i32>`",
        ],
    ));
    report.compile(&CompileCheck::new(
        "check2/not-sync",
        "check2_not_sync.rs",
        &[
            "error[E0277]",
            "cannot be shared between threads safely",
            "required because it appears within the type `Box<dyn Fn(&Dependencies, &dyn Any) -> Box<dyn Any>>`",
            "required because it appears within the type `original::Dependencies`",
            "the trait `Sync` is not implemented for `(dyn Any + 'static)`",
            "required because it appears within the type `original::Scope<i32>`",
        ],
    ));
    report.compile(&CompileCheck::new(
        "check2/threads",
        "check2_threads.rs",
        &[
            "cannot be shared between threads safely",
            "required for `Arc<original::Dependencies>` to implement `Send`",
            "cannot be sent between threads safely",
            "required because it appears within the type `original::Scope<u32>`",
        ],
    ));
    report.result("check2/static", "assert_not_impl!(original::{Dependencies, Scope<i32>}: Send / Sync) in src/assertions.rs hold");
    report.finish();
}
