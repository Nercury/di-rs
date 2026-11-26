//! Links many-slices and slice-name-clash, which both declare a slice named `S00`. linkme
//! derives section names from the identifier alone, so the two declarations share sections
//! and the duplicate check fires when either slice is read.
#![forbid(unsafe_code)]

fn describe(result: std::thread::Result<usize>) -> String {
    match result {
        Ok(n) => n.to_string(),
        Err(payload) => format!("panic({})", payload.downcast_ref::<String>().cloned().unwrap_or_default()),
    }
}

fn main() {
    let many = std::panic::catch_unwind(many_slices::total);
    let clash = std::panic::catch_unwind(slice_name_clash::total);
    println!("CLASH many_slices_total={} slice_name_clash_total={}", describe(many), describe(clash));
}
