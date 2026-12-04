//! Generated: N mods on one parent, static design.
#![recursion_limit = "512"]
use std::cell::Cell;
use std::time::Instant;

use di::{Create, Mod, Registry, attach, parent};

thread_local! {
    static DROPS: Cell<usize> = const { Cell::new(0) };
    static DEEPEST: Cell<usize> = const { Cell::new(usize::MAX) };
}

#[inline(never)]
fn stack_mark() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker) as *const u8 as usize
}

struct Big(#[allow(dead_code)] u8);
struct M<const K: usize>;
struct Ch<const K: usize>(#[allow(dead_code)] usize);

impl<const K: usize> Drop for Ch<K> {
    fn drop(&mut self) {
        DROPS.with(|drops| drops.set(drops.get() + 1));
    }
}

impl<const K: usize, C> Mod<Big, C> for M<K> {
    type Child = Ch<K>;

    fn attach(&self, _parent: &mut Big, _cx: &C) -> Ch<K> {
        DEEPEST.with(|deepest| deepest.set(deepest.get().min(stack_mark())));
        Ch(K)
    }
}

fn main() {
    let registry = Registry::new()
        .with(parent::<Big>())
        .with(attach::<Big, _>(M::<0>))
        .with(attach::<Big, _>(M::<1>))
        .with(attach::<Big, _>(M::<2>))
        .with(attach::<Big, _>(M::<3>))
        .with(attach::<Big, _>(M::<4>))
        .with(attach::<Big, _>(M::<5>))
        .with(attach::<Big, _>(M::<6>))
        .with(attach::<Big, _>(M::<7>))
        .with(attach::<Big, _>(M::<8>))
        .with(attach::<Big, _>(M::<9>))
        .with(attach::<Big, _>(M::<10>))
        .with(attach::<Big, _>(M::<11>))
        .with(attach::<Big, _>(M::<12>))
        .with(attach::<Big, _>(M::<13>))
        .with(attach::<Big, _>(M::<14>))
        .with(attach::<Big, _>(M::<15>))
        .with(attach::<Big, _>(M::<16>))
        .with(attach::<Big, _>(M::<17>))
        .with(attach::<Big, _>(M::<18>))
        .with(attach::<Big, _>(M::<19>))
        .with(attach::<Big, _>(M::<20>))
        .with(attach::<Big, _>(M::<21>))
        .with(attach::<Big, _>(M::<22>))
        .with(attach::<Big, _>(M::<23>))
        .with(attach::<Big, _>(M::<24>))
        .with(attach::<Big, _>(M::<25>))
        .with(attach::<Big, _>(M::<26>))
        .with(attach::<Big, _>(M::<27>))
        .with(attach::<Big, _>(M::<28>))
        .with(attach::<Big, _>(M::<29>))
        .with(attach::<Big, _>(M::<30>))
        .with(attach::<Big, _>(M::<31>))
        .with(attach::<Big, _>(M::<32>))
        .with(attach::<Big, _>(M::<33>))
        .with(attach::<Big, _>(M::<34>))
        .with(attach::<Big, _>(M::<35>))
        .with(attach::<Big, _>(M::<36>))
        .with(attach::<Big, _>(M::<37>))
        .with(attach::<Big, _>(M::<38>))
        .with(attach::<Big, _>(M::<39>))
        .with(attach::<Big, _>(M::<40>))
        .with(attach::<Big, _>(M::<41>))
        .with(attach::<Big, _>(M::<42>))
        .with(attach::<Big, _>(M::<43>))
        .with(attach::<Big, _>(M::<44>))
        .with(attach::<Big, _>(M::<45>))
        .with(attach::<Big, _>(M::<46>))
        .with(attach::<Big, _>(M::<47>))
        .with(attach::<Big, _>(M::<48>))
        .with(attach::<Big, _>(M::<49>))
        .with(attach::<Big, _>(M::<50>))
        .with(attach::<Big, _>(M::<51>))
        .with(attach::<Big, _>(M::<52>))
        .with(attach::<Big, _>(M::<53>))
        .with(attach::<Big, _>(M::<54>))
        .with(attach::<Big, _>(M::<55>))
        .with(attach::<Big, _>(M::<56>))
        .with(attach::<Big, _>(M::<57>))
        .with(attach::<Big, _>(M::<58>))
        .with(attach::<Big, _>(M::<59>))
        .with(attach::<Big, _>(M::<60>))
        .with(attach::<Big, _>(M::<61>))
        .with(attach::<Big, _>(M::<62>))
        .with(attach::<Big, _>(M::<63>))
        ;
    let top = stack_mark();
    println!("PROBE static many n=64: creating...");
    let start = Instant::now();
    let scope = registry.create(Big(0));
    let created = start.elapsed();
    let used = top.saturating_sub(DEEPEST.with(Cell::get));
    println!("PROBE static many n=64 created in {created:?}, handle {} bytes, stack used by create {used} bytes; dropping...", size_of_val(&scope));
    let start = Instant::now();
    drop(scope);
    println!("PROBE static many n=64 OK: dropped {} children in {:?}", DROPS.with(Cell::get), start.elapsed());
}
