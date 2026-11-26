//! Size: feature A through linkme only, reading only the linkme slice.
use feature_a_linkme as _;

fn main() {
    println!("SIZE linkme [{}]", kernel::names(&kernel::linkme_items()));
}
