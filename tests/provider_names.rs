//! Only the provider layer knows which weather service the applet uses.
//!
//! Each provider lives in its own folder under `src/provider/`, and the
//! layer's common file `src/provider/mod.rs` makes the provider in use.
//! Every other source file reaches the weather only through the provider
//! interface, so that a second service can replace the first without
//! changes elsewhere. This test reads every other source file and fails on
//! any mention of the service, in any letter case, in code, strings or
//! comments.

use std::path::{Path, PathBuf};

/// The names of the service that no file outside the provider layer uses.
const NAMES: [&str; 4] = ["nws", "weather.gov", "noaa", "national weather service"];

fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            source_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// Whether a file may name a provider: the common file of the layer, or a
/// file inside a provider's own folder.
fn may_name_a_provider(relative: &Path) -> bool {
    let provider = Path::new("provider");
    relative == provider.join("mod.rs")
        || (relative.starts_with(provider) && relative.components().count() > 2)
}

fn names_in(text: &str) -> Vec<&'static str> {
    let text = text.to_lowercase();
    NAMES
        .into_iter()
        .filter(|name| text.contains(name))
        .collect()
}

// Every source file outside the provider layer is free of the service's
// names, and there are such files to check. The file of the alert model,
// which also orders the alert levels, is among them, since the code that
// holds and orders alerts must work the same for every service. So are
// the two files of the About page, which shows the service's name as the
// provider gives it.
#[test]
fn no_source_file_outside_the_provider_layer_names_a_provider() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    source_files(&src, &mut files);
    let mut checked = Vec::new();
    let mut found = Vec::new();
    for path in files {
        let relative = path.strip_prefix(&src).unwrap();
        if may_name_a_provider(relative) {
            continue;
        }
        checked.push(relative.to_path_buf());
        let text = std::fs::read_to_string(&path).unwrap();
        for name in names_in(&text) {
            found.push(format!("{}: {name}", relative.display()));
        }
    }
    assert!(checked.len() >= 4, "only {} files checked", checked.len());
    assert!(checked.contains(&Path::new("provider").join("alerts.rs")));
    assert!(checked.contains(&Path::new("about.rs").to_path_buf()));
    assert!(checked.contains(&Path::new("applet").join("about_ui.rs")));
    assert!(found.is_empty(), "{found:?}");
}

/// The names of the second forecast service, which shares its name with
/// the place search; the address of its forecast holds the first name.
const SECOND_SERVICE_NAMES: [&str; 3] = ["open-meteo", "open_meteo", "openmeteo"];

/// Whether a file may name the second service: any file of the provider
/// layer, or of the place search, whose service has the same name.
fn may_name_the_second_service(relative: &Path) -> bool {
    relative.starts_with("provider") || relative.starts_with("geocoder")
}

// Every source file outside the provider layer and the place search is
// free of the second service's names, in any letter case, and the check
// finds each name, the address of the forecast among them.
#[test]
fn no_source_file_outside_the_provider_layer_names_the_second_service() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    source_files(&src, &mut files);
    let mut checked = 0;
    let mut found = Vec::new();
    for path in files {
        let relative = path.strip_prefix(&src).unwrap();
        if may_name_the_second_service(relative) {
            continue;
        }
        checked += 1;
        let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
        for name in SECOND_SERVICE_NAMES {
            if text.contains(name) {
                found.push(format!("{}: {name}", relative.display()));
            }
        }
    }
    assert!(checked >= 4, "only {checked} files checked");
    assert!(found.is_empty(), "{found:?}");

    let named = |text: &str| {
        let text = text.to_lowercase();
        SECOND_SERVICE_NAMES.iter().any(|name| text.contains(name))
    };
    assert!(named(r#"let file = "Open-Meteo-forecast.json";"#));
    assert!(named("mod open_meteo;"));
    assert!(named("// OpenMeteo"));
    assert!(named("https://api.open-meteo.com/v1/forecast"));
    assert!(!named("let view = forecast.current;"));
    assert!(may_name_the_second_service(Path::new(
        "provider/open_meteo/request.rs"
    )));
    assert!(may_name_the_second_service(Path::new("geocoder/mod.rs")));
    assert!(!may_name_the_second_service(Path::new("cache.rs")));
    assert!(!may_name_the_second_service(Path::new("disk_cache.rs")));
}

// The check finds each name in any letter case, and lets only the common
// file and the providers' folders name a provider.
#[test]
fn the_check_finds_each_name_and_allows_only_the_provider_layer() {
    assert_eq!(names_in(r#"let id = "NWS";"#), ["nws"]);
    assert_eq!(names_in("https://API.Weather.gov/points"), ["weather.gov"]);
    assert_eq!(names_in("// from Noaa"), ["noaa"]);
    assert_eq!(
        names_in("the National Weather Service"),
        ["national weather service"]
    );
    assert!(names_in("let view = forecast.current;").is_empty());

    assert!(may_name_a_provider(Path::new("provider/mod.rs")));
    assert!(may_name_a_provider(Path::new("provider/nws/model.rs")));
    assert!(!may_name_a_provider(Path::new("provider/cache.rs")));
    assert!(!may_name_a_provider(Path::new("applet.rs")));
    assert!(!may_name_a_provider(Path::new("testing.rs")));
}
