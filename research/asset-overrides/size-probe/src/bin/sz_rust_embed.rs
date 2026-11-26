//! rust-embed over the blog's templates dir.
#[derive(rust_embed::RustEmbed)]
#[folder = "../feature-blog/templates/"]
struct Templates;

fn main() {
    let name = std::hint::black_box("post.html");
    println!(
        "{}",
        Templates::get(name).map_or(0, |f| size_probe::checksum(&f.data))
    );
}
