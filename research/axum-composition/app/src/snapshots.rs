//! Compiler errors captured by the trybuild test (`app/tests/ui/*.stderr`). The check binaries
//! print each snapshot's `error` lines next to the runtime results; `cargo test --test
//! compile_fail` is what verifies the snapshots against the current compiler.

use crate::report::Report;

pub fn report(report: &mut Report, check: &str, probe: &str) {
    let path = format!("{}/tests/ui/{probe}.stderr", env!("CARGO_MANIFEST_DIR"));
    let id = format!("{check}.compile_error.{probe}");
    match std::fs::read_to_string(&path) {
        Ok(stderr) => report.result(&id, summarize(&stderr).join(" | ")),
        Err(err) => report.check(&id, false, format_args!("cannot read {path}: {err}")),
    }
}

/// Each `error` header with its primary label (the text after the first `^^^` marker), e.g.
/// "error[E0308]: mismatched types [expected `UsersState`, found `AppState`]".
fn summarize(stderr: &str) -> Vec<String> {
    let mut errors: Vec<(String, Option<String>)> = Vec::new();
    for line in stderr.lines() {
        if line.starts_with("error") {
            errors.push((line.to_owned(), None));
        } else if let Some((_, label @ None)) = errors.last_mut()
            && let Some(caret) = line.find('^')
        {
            let text = line[caret..].trim_start_matches('^').trim();
            if !text.is_empty() {
                *label = Some(text.to_owned());
            }
        }
    }
    errors
        .into_iter()
        .map(|(header, label)| match label {
            Some(label) => format!("{header} [{label}]"),
            None => header,
        })
        .collect()
}
