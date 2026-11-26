//! A feature that only registers an asset at link time. The app lists it in
//! Cargo.toml but never names it in code, so rustc never loads it and its
//! registration does not reach the binary.
#![forbid(unsafe_code)]

#[linkme::distributed_slice(asset_core::ASSETS)]
static REG: asset_core::Asset = asset_core::Asset {
    feature: "extra-unmentioned",
    path: "@extra/unmentioned.txt",
    bytes: b"registered by a crate the app never names",
};
