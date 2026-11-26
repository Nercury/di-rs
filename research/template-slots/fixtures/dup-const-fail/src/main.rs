//! Must not compile (check 3): identical to dup-const-ok plus feature-dup's
//! table, whose `blog.post.sidebar/comments` repeats feature-comments' name.
//! The const assertion turns the duplicate into a compile error.
#![forbid(unsafe_code)]

const _: () = hooks_core::assert_unique(&[
    feature_blog::FEATURE.contributions,
    feature_comments::FEATURE.contributions,
    feature_related::FEATURE.contributions,
    feature_dup::FEATURE.contributions,
]);

fn main() {
    println!("dup-const-fail: compiled");
}
