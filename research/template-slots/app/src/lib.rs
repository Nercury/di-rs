//! Helpers shared by the app's binaries: rendering, the check-2 report and
//! PASS/FAIL output. The hook configuration itself lives in `app-config`
//! (re-exported here) so that size-probe renders the same page.
//!
//! This library names no feature crate. Each binary names the features it
//! links, in its own order, which is what check 2 varies.
#![forbid(unsafe_code)]

use std::fmt::Display;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

pub use app_config::{APP_TEMPLATES, HEAD, SIDEBAR, edits, page_context};
use hooks_core::{Contribution, Feature, Registry, Sources};
use minijinja::Environment;

/// Renders a template with [`page_context`]; errors come back as text with
/// their whole source chain.
pub fn render(env: &Environment<'_>, name: &str) -> Result<String, String> {
    env.get_template(name)
        .and_then(|t| t.render(page_context()))
        .map_err(|e| error_chain(&e))
}

/// An error and all its sources, joined by ` <- `.
pub fn error_chain(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        out.push_str(" <- ");
        out.push_str(&s.to_string());
        source = s.source();
    }
    out
}

pub fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// FNV-1a, to compare rendered pages across processes by a short value.
pub fn fnv64(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

static FAILURES: AtomicU32 = AtomicU32::new(0);

pub fn check(id: &str, ok: bool, detail: impl Display) {
    if !ok {
        FAILURES.fetch_add(1, Ordering::Relaxed);
    }
    println!("{} {id}: {detail}", if ok { "PASS" } else { "FAIL" });
}

pub fn result(id: &str, detail: impl Display) {
    println!("RESULT {id}: {detail}");
}

pub fn failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

/// `hook/name` of each contribution, in the order given.
pub fn keys(contributions: &[Contribution]) -> String {
    contributions
        .iter()
        .map(|c| format!("{}/{}", c.hook, c.name))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `feature/name` of each contribution, in the order given.
pub fn feature_keys(contributions: &[Contribution]) -> String {
    contributions
        .iter()
        .map(|c| format!("{}/{}", c.feature, c.name))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Check 2: registers the same features through the linkme slices and
/// explicitly (in `explicit_order`), applies the app's edits, renders the
/// page, and prints `ORDER <bin> <key>=<value>` lines for the runner.
pub fn order_report(bin: &str, explicit_order: &[&Feature]) {
    let linked = Sources::linked().app_templates(APP_TEMPLATES);
    let explicit = explicit_order
        .iter()
        .fold(Sources::new(), |s, f| s.feature(f))
        .app_templates(APP_TEMPLATES);
    for (mode, sources) in [("linked", linked), ("explicit", explicit)] {
        println!(
            "ORDER {bin} {mode}.raw={}",
            feature_keys(sources.contributions())
        );
        let registry = match Registry::build(&sources, &edits()) {
            Ok(r) => Arc::new(r),
            Err(e) => {
                println!("ORDER {bin} {mode}.error={}", one_line(&e.to_string()));
                continue;
            }
        };
        let sorted = registry.describe();
        println!(
            "ORDER {bin} {mode}.sorted={}",
            sorted.trim_end().replace('\n', " | ")
        );
        let env = hooks_core::jinja::environment(Arc::clone(&registry), None);
        match render(&env, "@blog/post.html") {
            Ok(html) => {
                println!(
                    "ORDER {bin} {mode}.html={:016x}/{}",
                    fnv64(&html),
                    html.len()
                );
                println!("ORDER {bin} {mode}.sidebar={}", sidebar_sections(&html));
            }
            Err(e) => println!("ORDER {bin} {mode}.error={}", one_line(&e)),
        }
    }
}

/// The first `class` of each `<section>` inside `<aside>`, in page order.
pub fn sidebar_sections(html: &str) -> String {
    let aside = html
        .split_once("<aside>")
        .and_then(|(_, rest)| rest.split_once("</aside>"))
        .map_or("", |(inner, _)| inner);
    aside
        .split("<section class=\"")
        .skip(1)
        .filter_map(|s| s.split([' ', '"']).next())
        .collect::<Vec<_>>()
        .join(",")
}
