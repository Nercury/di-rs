//! The same three files registered into a linkme distributed slice.
use linkme::distributed_slice;

#[distributed_slice]
static FILES: [&'static [u8]];

#[distributed_slice(FILES)]
static POST: &[u8] = include_bytes!("../../../feature-blog/templates/post.html");
#[distributed_slice(FILES)]
static BYLINE: &[u8] = include_bytes!("../../../feature-blog/templates/_byline.html");
#[distributed_slice(FILES)]
static CSS: &[u8] = include_bytes!("../../../feature-blog/static/blog.css");

fn main() {
    println!(
        "{}",
        FILES
            .iter()
            .map(|f| size_probe::checksum(f))
            .fold(0, u32::wrapping_add)
    );
}
