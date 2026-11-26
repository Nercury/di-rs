//! Check 3, duplicate names through the link-time slices: feature-dup
//! registers `blog.post.sidebar/comments`, which feature-comments also
//! registers. Linking both is not a compile or link error; `Registry::build`
//! reports it at startup, naming both features in sorted order.
#![forbid(unsafe_code)]

use app::{check, failures, feature_keys, result};
use hooks_core::{Registry, RegistryError, Sources};

use feature_blog as _;
use feature_comments as _;
use feature_dup as _;
use feature_related as _;

fn main() {
    let sources = Sources::linked().app_templates(app::APP_TEMPLATES);
    result("check3.linked.raw", feature_keys(sources.contributions()));
    match Registry::build(&sources, &app::edits()) {
        Ok(registry) => check(
            "check3.linked-duplicate",
            false,
            format!(
                "registry built despite the duplicate:\n{}",
                registry.describe()
            ),
        ),
        Err(errors) => {
            let expected = [RegistryError::DuplicateContribution {
                hook: "blog.post.sidebar",
                name: "comments",
                features: vec!["comments", "dup"],
            }];
            check(
                "check3.linked-duplicate",
                errors.0 == expected,
                format!("startup error: {errors}"),
            );
        }
    }
    println!("SUMMARY: {} failure(s)", failures());
    if failures() > 0 {
        std::process::exit(1);
    }
}
