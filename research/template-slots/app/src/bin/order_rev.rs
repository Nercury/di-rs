//! Check 2, one of two binaries that differ only in the order they name the
//! feature crates: related, comments, blog. See `app::order_report`.
#![forbid(unsafe_code)]

// One group per line, so rustfmt's import sorting cannot change the order
// under test.
use feature_related as _;

use feature_comments as _;

use feature_blog as _;

fn main() {
    app::order_report(
        "order_rev",
        &[
            &feature_related::FEATURE,
            &feature_comments::FEATURE,
            &feature_blog::FEATURE,
        ],
    );
}
