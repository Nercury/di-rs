//! include_bytes! of the blog's three files; plus one never-used static to
//! show unused embedded data is stripped (pay only for what is referenced).
const FILES: [&[u8]; 3] = [
    include_bytes!("../../../feature-blog/templates/post.html"),
    include_bytes!("../../../feature-blog/templates/_byline.html"),
    include_bytes!("../../../feature-blog/static/blog.css"),
];

#[allow(dead_code)]
static UNUSED: &[u8] = include_bytes!("../../../feature-theme/static/theme.css");

fn main() {
    let files = std::hint::black_box(&FILES);
    println!(
        "{}",
        files
            .iter()
            .map(|f| size_probe::checksum(f))
            .fold(0, u32::wrapping_add)
    );
}
