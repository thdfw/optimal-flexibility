//! A hash of this crate's sources, taken by `build.rs` and again by the binary when it runs, so
//! that a binary left behind by a `git pull` refuses to answer instead of solving with old code
//! under the new commit's name.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

fn rust_files(dir: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            rust_files(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}

/// The hash of `Cargo.toml`, `Cargo.lock`, `build.rs` and every Rust file in `src`.
pub fn source_hash(crate_dir: &Path) -> io::Result<String> {
    let mut files = ["Cargo.toml", "Cargo.lock", "build.rs"]
        .map(|name| crate_dir.join(name))
        .to_vec();
    rust_files(&crate_dir.join("src"), &mut files)?;
    files.sort();
    let mut hasher = Sha256::new();
    for path in files {
        let contents = fs::read(&path)?;
        let name = path.strip_prefix(crate_dir).unwrap().to_string_lossy();
        hasher.update(format!("{name} {}\n", contents.len()));
        hasher.update(contents);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
