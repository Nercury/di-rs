// A mod crate registers one mod per configured segment, in a loop.
use mod_statusbar::StatusBar;

pub fn register(builder: &mut di::Builder, segments: &[&'static str]) {
    for &segment in segments {
        builder.attach(move |_, bar: &mut StatusBar| bar.segments.push(segment.to_string()));
    }
}

fn main() {
    let mut builder = di::Builder::new();
    register(&mut builder, &["ln", "col"]);
    println!("registered");
}
