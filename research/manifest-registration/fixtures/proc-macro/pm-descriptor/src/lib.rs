//! `#[provides(Contract)]` tries to act as a descriptor source for an app's build script.
//! A proc macro's only sanctioned output is the token stream it returns, which goes into the
//! crate being compiled. It tries both side channels:
//!
//! * printing a `cargo::metadata=` line: the macro runs inside rustc, and Cargo interprets
//!   such lines only on a build script's stdout, so the line is echoed as plain text;
//! * writing a file into `DI_DESCRIPTOR_DIR` for the app's build script to read. Cargo does
//!   not track that file and orders nothing around it.
#![forbid(unsafe_code)]

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use proc_macro::{TokenStream, TokenTree};

#[proc_macro_attribute]
pub fn provides(attr: TokenStream, item: TokenStream) -> TokenStream {
    // Stands in for a feature crate that takes a few seconds to compile.
    std::thread::sleep(Duration::from_millis(3000));
    let krate = std::env::var("CARGO_CRATE_NAME").unwrap_or_default();
    let dir = std::env::var("DI_DESCRIPTOR_DIR").expect("DI_DESCRIPTOR_DIR comes from .cargo/config.toml");
    let written = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros()).unwrap_or(0);
    let text = format!("crate:{krate};ty:{};provides:{attr};written_us:{written}", type_name(&item));
    println!("cargo::metadata=source=proc-macro");
    std::fs::create_dir_all(&dir).expect("create the descriptor directory");
    std::fs::write(Path::new(&dir).join(format!("{krate}.txt")), text).expect("write the descriptor");
    item
}

/// The identifier after `struct`.
fn type_name(item: &TokenStream) -> String {
    let mut tokens = item.clone().into_iter();
    while let Some(token) = tokens.next() {
        if let TokenTree::Ident(ident) = &token
            && ident.to_string() == "struct"
            && let Some(TokenTree::Ident(name)) = tokens.next()
        {
            return name.to_string();
        }
    }
    "Unknown".to_owned()
}
