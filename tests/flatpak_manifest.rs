//! Checks of the Flatpak manifest. The bundle is built only by `make flatpak`,
//! which is slow, so these tests pin the manifest in `make check`: a
//! permission added or dropped by mistake is found on every commit, and not
//! only when someone builds the bundle.

use serde_json::Value;
use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const APP_ID: &str = "io.github.elalonde.sundog";

fn manifest() -> Value {
    let path = Path::new(ROOT).join(format!("flatpak/{APP_ID}.json"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    serde_json::from_str(&text).expect("the manifest is not JSON")
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("{value} is not a list"))
        .iter()
        .map(|item| item.as_str().expect("an item of the list is not text"))
        .collect()
}

// The manifest names the app ID, the runtime and SDK of the freedesktop 25.08
// line with the Rust extension, the COSMIC base app, and the binary as its
// command.
#[test]
fn manifest_names_its_app_runtime_base_and_command() {
    let manifest = manifest();
    let text = |key: &str| manifest[key].as_str().map(str::to_string);
    assert_eq!(text("id").as_deref(), Some(APP_ID));
    assert_eq!(text("runtime").as_deref(), Some("org.freedesktop.Platform"));
    assert_eq!(text("runtime-version").as_deref(), Some("25.08"));
    assert_eq!(text("sdk").as_deref(), Some("org.freedesktop.Sdk"));
    assert_eq!(
        strings(&manifest["sdk-extensions"]),
        ["org.freedesktop.Sdk.Extension.rust-stable"]
    );
    assert_eq!(text("base").as_deref(), Some("com.system76.Cosmic.BaseApp"));
    assert_eq!(text("base-version").as_deref(), Some("stable"));
    assert_eq!(text("command").as_deref(), Some("cosmic-applet-sundog"));
}

// The sandbox gets exactly these five permissions: the Wayland socket and
// IPC to draw, the network for the weather service, the COSMIC config folder
// for the theme and the applet's settings, and the settings daemon's bus
// name. One more, such as the whole home folder, or one fewer fails here.
#[test]
fn manifest_has_exactly_its_permissions() {
    let manifest = manifest();
    let mut granted = strings(&manifest["finish-args"]);
    granted.sort_unstable();
    let mut expected = vec![
        "--socket=wayland",
        "--share=ipc",
        "--share=network",
        "--filesystem=xdg-config/cosmic:rw",
        "--talk-name=com.system76.CosmicSettingsDaemon",
    ];
    expected.sort_unstable();
    assert_eq!(granted, expected);
}

// One module builds the product tree with the locked dependencies, which it
// fetches with the network open for that step only, and installs the binary,
// the desktop entry and both licence files where the bundle needs them.
#[test]
fn the_module_builds_locked_and_installs_binary_entry_and_licences() {
    let manifest = manifest();
    let modules = manifest["modules"].as_array().expect("no list of modules");
    assert_eq!(modules.len(), 1, "the manifest has more than one module");
    let module = &modules[0];

    let sources = module["sources"].as_array().expect("no list of sources");
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0]["type"], "dir");
    assert_eq!(sources[0]["path"], "..");
    // The build output, the bundles of earlier runs in dist/ and the git data
    // are not copied into the build, which would otherwise grow with each run.
    let mut skipped = strings(&sources[0]["skip"]);
    skipped.sort_unstable();
    assert_eq!(skipped, [".git", "dist", "target"]);

    assert_eq!(
        strings(&module["build-options"]["build-args"]),
        ["--share=network"]
    );

    let commands = strings(&module["build-commands"]);
    assert!(
        commands.contains(&"cargo build --release --locked"),
        "the module does not build with cargo build --release --locked"
    );
    let installs = [
        ("target/release/cosmic-applet-sundog", "/app/bin/"),
        (
            "data/io.github.elalonde.sundog.desktop",
            "/app/share/applications/",
        ),
        ("LICENSE", "/app/share/licenses/io.github.elalonde.sundog/"),
        (
            "THIRD-PARTY.md",
            "/app/share/licenses/io.github.elalonde.sundog/",
        ),
    ];
    for (file, folder) in installs {
        assert!(
            commands.iter().any(|command| {
                let words: Vec<&str> = command.split_whitespace().collect();
                words.first() == Some(&"install")
                    && words.contains(&file)
                    && words.iter().any(|word| word.starts_with(folder))
            }),
            "no build command installs {file} into {folder}"
        );
    }
}
