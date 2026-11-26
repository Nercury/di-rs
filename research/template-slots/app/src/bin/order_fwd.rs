//! Check 2, one of two binaries that differ only in the order they name the
//! feature crates: blog, comments, related. See `app::order_report`.
#![forbid(unsafe_code)]

// One group per line, so rustfmt's import sorting cannot change the order
// under test.
use feature_blog as _;

use feature_comments as _;

use feature_related as _;

fn main() {
    app::order_report(
        "order_fwd",
        &[
            &feature_blog::FEATURE,
            &feature_comments::FEATURE,
            &feature_related::FEATURE,
        ],
    );
}
