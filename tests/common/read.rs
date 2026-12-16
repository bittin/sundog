//! The text of a file of the product.

use crate::common::product_path;

/// The text of the file `name` of the product.
#[track_caller]
pub fn read(name: &str) -> String {
    std::fs::read_to_string(product_path(name))
        .unwrap_or_else(|error| panic!("cannot read {name}: {error}"))
}
