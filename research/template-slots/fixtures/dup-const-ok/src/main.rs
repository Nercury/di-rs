//! Control for dup-const-fail (check 3): the app lists the feature tables it
//! registers explicitly and asserts in a `const` item that no two entries
//! share (hook, name). Without a duplicate this compiles.
#![forbid(unsafe_code)]

const _: () = hooks_core::assert_unique(&[
    feature_blog::FEATURE.contributions,
    feature_comments::FEATURE.contributions,
    feature_related::FEATURE.contributions,
]);

fn main() {
    println!("dup-const-ok: compiled, no duplicate contribution names");
}
