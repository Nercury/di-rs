//! include_dir over the blog's templates dir.
static TEMPLATES: include_dir::Dir<'static> =
    include_dir::include_dir!("$CARGO_MANIFEST_DIR/../feature-blog/templates");

fn main() {
    let name = std::hint::black_box("post.html");
    println!(
        "{}",
        TEMPLATES
            .get_file(name)
            .map_or(0, |f| size_probe::checksum(f.contents()))
    );
}
