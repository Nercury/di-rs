//! 1 MiB through include_dir.
static BIG: include_dir::Dir<'static> = include_dir::include_dir!("$OUT_DIR/big");

fn main() {
    let name = std::hint::black_box("big.bin");
    println!(
        "{}",
        BIG.get_file(name)
            .map_or(0, |f| size_probe::checksum(f.contents()))
    );
}
