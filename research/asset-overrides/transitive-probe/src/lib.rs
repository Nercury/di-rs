//! Check 5, transitive case: what this crate's build script saw. The app
//! prints these values; `cargo +stable run -p app` covers check 5 in one run.
#![forbid(unsafe_code)]

// Names the dependency so it is linked and not reported as unused.
use feature_theme as _;

/// DEP_BLOG_TEMPLATES as seen by this build script (empty = absent).
pub const SAW_DEP_BLOG_TEMPLATES: &str = env!("PROBE_DEP_BLOG_TEMPLATES");
/// DEP_THEME_BLOG_TEMPLATES: feature-theme re-publishing the blog's path.
pub const SAW_DEP_THEME_BLOG_TEMPLATES: &str = env!("PROBE_DEP_THEME_BLOG_TEMPLATES");
/// Every DEP_* variable name this build script received.
pub const DEP_VARS: &str = env!("PROBE_DEP_VARS");
