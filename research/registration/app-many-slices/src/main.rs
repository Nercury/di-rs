//! Links 64 linkme slices (128+ PE sections) and reads them all. If the Windows loader
//! enforced the 96-section limit stated in the PE format documentation, this process would
//! not start at all.
#![forbid(unsafe_code)]

/// NumberOfSections from this executable's own COFF header.
fn pe_section_count() -> std::io::Result<u16> {
    let image = std::fs::read(std::env::current_exe()?)?;
    let pe = u32::from_le_bytes(image[0x3c..0x40].try_into().expect("4 bytes")) as usize;
    assert_eq!(&image[pe..pe + 4], b"PE\0\0", "PE signature");
    Ok(u16::from_le_bytes([image[pe + 6], image[pe + 7]]))
}

fn main() {
    let sections = pe_section_count().expect("read own image");
    println!(
        "SECTIONS slices={} elements={} pe_sections={sections}",
        many_slices::SLICES,
        many_slices::total()
    );
}
