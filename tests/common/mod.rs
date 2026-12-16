//! What the test files of `tests/` share. Cargo builds each of those files as
//! a program of its own, and the compiler warns of a helper that such a
//! program does not use. So this file holds only what all of them need, and
//! each other file of this folder holds one kind of helper, which a test file
//! takes in by its path when it uses it.

use std::path::{Path, PathBuf};

/// The top folder of the product.
pub const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// The path of the file or folder `name` of the product.
pub fn product_path(name: &str) -> PathBuf {
    Path::new(ROOT).join(name)
}
