//! Counts glue lines in a composition module: lines with code followed by a `glue:<tag>`
//! marker comment. Comment-only lines are ignored, so prose cannot inflate the count.

use std::collections::BTreeMap;

pub fn count(source: &str) -> BTreeMap<String, usize> {
    let marker = concat!("//", " glue:");
    let mut counts = BTreeMap::new();
    for line in source.lines() {
        let Some((code, tag)) = line.split_once(marker) else {
            continue;
        };
        let code = code.trim();
        if code.is_empty() || code.starts_with("//") {
            continue;
        }
        *counts.entry(tag.trim().to_owned()).or_insert(0) += 1;
    }
    counts
}

pub fn get(counts: &BTreeMap<String, usize>, tag: &str) -> usize {
    counts.get(tag).copied().unwrap_or(0)
}
