//! Records the hash of the sources this build is made from (`src/source_hash.rs`).

use std::path::Path;

#[path = "src/source_hash.rs"]
mod source_hash;

fn main() {
    for path in ["src", "Cargo.toml", "Cargo.lock", "build.rs"] {
        println!("cargo:rerun-if-changed={path}");
    }
    let crate_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let hash = source_hash::source_hash(Path::new(&crate_dir)).unwrap();
    println!("cargo:rustc-env=BRUCE_SOURCE_HASH={hash}");
}
