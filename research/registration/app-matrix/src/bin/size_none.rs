//! Size baseline: the same collect-and-print code as size_linkme / size_inventory, over a
//! plain static array instead of a registry.
use kernel::Item;

static ITEMS: [Item; 2] = [
    Item { feature: "a", name: "a.first", priority: 20 },
    Item { feature: "a", name: "a.second", priority: -5 },
];

fn main() {
    // black_box keeps the optimizer from folding the array away; a linker-assembled
    // registry is opaque to it in the same way.
    let items: Vec<Item> = std::hint::black_box(&ITEMS[..]).to_vec();
    println!("SIZE none [{}]", kernel::names(&items));
}
