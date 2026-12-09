//! How the running binary was packaged, as the About page of the popup
//! says it. The packaging sets the environment variable `SUNDOG_PACKAGE`
//! when it builds the binary, and the value is read at compile time, so it
//! costs nothing when the applet runs and needs no file beside the binary.

/// The value of `SUNDOG_PACKAGE` that this binary was built with, when the
/// build set one.
pub const VALUE: Option<&str> = option_env!("SUNDOG_PACKAGE");

/// The text for a value of `SUNDOG_PACKAGE`. The Flatpak build sets
/// `flatpak`; `deb` is for a Debian package. A build that sets nothing, an
/// empty value or any other value is a build from source, so that a typo in
/// a packaging script never claims a package that does not exist.
// It takes the value as an argument, rather than reading it, so that a test
// can check each value without a build of its own.
pub fn text(value: Option<&str>) -> String {
    match value {
        // A product name, which stays as it is in every language.
        Some("flatpak") => "Flatpak".to_owned(),
        Some("deb") => crate::i18n::fl!("about-package-debian"),
        _ => crate::i18n::fl!("about-package-source"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each value of the variable gives its text: the two packages by name,
    // and no value, an empty one or one of a package that this project does
    // not build, such as snap, the text of a build from source. Nothing is
    // matched by case or by a part of the word.
    #[test]
    fn each_value_of_the_package_variable_gives_its_text() {
        crate::i18n::testing::english();
        let cases = [
            (Some("flatpak"), "Flatpak"),
            (Some("deb"), "Debian package"),
            (None, "Built from source"),
            (Some(""), "Built from source"),
            (Some("snap"), "Built from source"),
            (Some("Flatpak"), "Built from source"),
            (Some("flatpak "), "Built from source"),
        ];
        for (value, expected) in cases {
            assert_eq!(text(value), expected, "{value:?}");
        }
    }
}
