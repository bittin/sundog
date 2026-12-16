//! Values of Cargo.toml and Cargo.lock, read line by line.

/// The value of `key = "..."` in the first line of `text` that sets it.
pub fn toml_string(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim().trim_matches('"').to_string())
    })
}

/// What Cargo.toml asks for the dependency `name`, as it is written after
/// the `=`: a version in quotes, or an inline table such as
/// `{ version = "1.1", features = ["std"] }`. The crate has one line in the
/// whole file, and that line is in the main list of dependencies.
#[track_caller]
pub fn dependency(manifest: &str, name: &str) -> String {
    let start = format!("{name} = ");
    let count = manifest
        .lines()
        .filter(|line| line.starts_with(&start))
        .count();
    assert_eq!(count, 1, "Cargo.toml has not one line for {name}");
    let section = manifest
        .split("[dependencies]")
        .nth(1)
        .expect("Cargo.toml has no [dependencies]");
    let section = section.split("\n[").next().unwrap();
    section
        .lines()
        .find_map(|line| line.strip_prefix(&start))
        .unwrap_or_else(|| panic!("the line for {name} is not in [dependencies]"))
        .to_string()
}

/// The `[[package]]` blocks of Cargo.lock whose name is `name`.
pub fn lock_packages(lock: &str, name: &str) -> Vec<String> {
    lock.split("[[package]]")
        .filter(|block| toml_string(block, "name").as_deref() == Some(name))
        .map(str::to_string)
        .collect()
}

/// The version of each locked package named `name`.
pub fn lock_versions(lock: &str, name: &str) -> Vec<String> {
    lock_packages(lock, name)
        .iter()
        .filter_map(|block| toml_string(block, "version"))
        .collect()
}
