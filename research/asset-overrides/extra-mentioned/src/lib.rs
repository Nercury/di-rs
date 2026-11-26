//! A feature that only registers an asset at link time. The app names this
//! crate once (`use extra_mentioned as _;`), so it is linked.
#![forbid(unsafe_code)]

#[linkme::distributed_slice(asset_core::ASSETS)]
static REG: asset_core::Asset = asset_core::Asset {
    feature: "extra-mentioned",
    path: "@extra/mentioned.txt",
    bytes: b"registered by a crate the app names in code",
};
