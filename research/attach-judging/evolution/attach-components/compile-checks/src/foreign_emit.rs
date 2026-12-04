//! An event type that is `non_exhaustive` can be constructed only by the crate that defines it,
//! so no other crate can emit it. Control: the same call with an event type of this crate.

use di::Scope;
use editor_core::Window;

struct Own {
    out: String,
}

fn probe(window: &mut Scope<Window>) {
    #[cfg(not(feature = "foreign_emit"))]
    window.emit(&mut Own { out: String::new() });
    #[cfg(feature = "foreign_emit")]
    window.emit(&mut editor_core::Render { out: String::new() });
}
