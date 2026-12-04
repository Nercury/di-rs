//! Nobody's mistake: two unrelated mod crates attach a value of the same type to `Window`. First
//! a type of the standard library, then two crates that each wrap the same third-party type.

use di::Builder;
use editor_core::Window;

mod crate_a {
    pub fn register(builder: &mut di::Builder) {
        builder.attach(|_, window: &mut super::Window| format!("a:{}", window.title));
    }
}

mod crate_b {
    pub fn register(builder: &mut di::Builder) {
        builder.attach(|_, window: &mut super::Window| format!("b:{}", window.title));
    }
}

fn main() {
    let mut builder = Builder::new();
    crate_a::register(&mut builder);
    println!("crate_a registered; crate_b follows");
    crate_b::register(&mut builder);
    println!("OUTCOME silent: not reached if the second value is rejected");
}
