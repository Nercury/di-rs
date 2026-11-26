//! String const generics as named keys (`Named<T, "primary">` vs `Named<T, "replica">`, two
//! registrations of the same type) are rejected on stable. Nightly needs the full
//! `adt_const_params` plus the incomplete `unsized_const_params`; `min_adt_const_params` (enough
//! for enums, k_adt_const_params) is not: "`unsized_const_params` requires `adt_const_params` to
//! be enabled".
//@ type: lib
//@ stable: error "`&'static str` is forbidden as the type of a const generic parameter"
//@ nightly: error "`&'static str` is forbidden as the type of a const generic parameter"
//@ nightly+gate: ok "the feature `unsized_const_params` is incomplete"

#![cfg_attr(nightly_probe, feature(adt_const_params, unsized_const_params))]

pub struct Named<T, const NAME: &'static str>(pub T);

pub type PrimaryDb = Named<u32, "primary">;
pub type ReplicaDb = Named<u32, "replica">;
