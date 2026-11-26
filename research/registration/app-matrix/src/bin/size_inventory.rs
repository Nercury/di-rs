//! Size: feature A through inventory only, reading only the inventory registry.
use feature_a_inventory as _;

fn main() {
    println!("SIZE inventory [{}]", kernel::names(&kernel::inventory_items()));
}
