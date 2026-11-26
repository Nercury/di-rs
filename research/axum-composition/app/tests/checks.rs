//! Runs checks 1 to 5 (the same code as the `check*` binaries) and fails if any line is `FAIL`.
//! `cargo +stable test -p app --test checks -- --nocapture` shows the lines.

#[test]
fn all_checks_pass() {
    let mut report = app::report::Report::default();
    app::checks::check1::run(&mut report);
    app::checks::check2::run(&mut report);
    app::checks::check3::run(&mut report);
    app::checks::check4::run(&mut report);
    app::checks::check5::run(&mut report);
    assert!(
        report.failures().is_empty(),
        "failed checks: {:?}",
        report.failures()
    );
}
