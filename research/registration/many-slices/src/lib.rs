//! 64 linkme distributed slices with one element each. On Windows every slice is a
//! separate pair of PE sections (`.linkme_<NAME>` and the duplicate-check `.linkm2_<NAME>`),
//! so this crate alone adds 128 sections to any executable that links it.
// No `#![forbid(unsafe_code)]`: elements registered in the crate that declares their slice
// trip that lint (see compile-fail/linkme-same-crate-forbid).

use linkme::distributed_slice;

macro_rules! slices {
    ($($slice:ident $element:ident),* $(,)?) => {
        $(
            #[distributed_slice]
            pub static $slice: [u32];

            #[distributed_slice($slice)]
            static $element: u32 = 1;
        )*

        /// Sum of all slice lengths: 64 when every slice and element survived linking.
        pub fn total() -> usize {
            0 $(+ $slice.len())*
        }

        pub const SLICES: usize = [$(stringify!($slice)),*].len();
    };
}

slices!(
    S00 E00,
    S01 E01,
    S02 E02,
    S03 E03,
    S04 E04,
    S05 E05,
    S06 E06,
    S07 E07,
    S08 E08,
    S09 E09,
    S10 E10,
    S11 E11,
    S12 E12,
    S13 E13,
    S14 E14,
    S15 E15,
    S16 E16,
    S17 E17,
    S18 E18,
    S19 E19,
    S20 E20,
    S21 E21,
    S22 E22,
    S23 E23,
    S24 E24,
    S25 E25,
    S26 E26,
    S27 E27,
    S28 E28,
    S29 E29,
    S30 E30,
    S31 E31,
    S32 E32,
    S33 E33,
    S34 E34,
    S35 E35,
    S36 E36,
    S37 E37,
    S38 E38,
    S39 E39,
    S40 E40,
    S41 E41,
    S42 E42,
    S43 E43,
    S44 E44,
    S45 E45,
    S46 E46,
    S47 E47,
    S48 E48,
    S49 E49,
    S50 E50,
    S51 E51,
    S52 E52,
    S53 E53,
    S54 E54,
    S55 E55,
    S56 E56,
    S57 E57,
    S58 E58,
    S59 E59,
    S60 E60,
    S61 E61,
    S62 E62,
    S63 E63,
);
