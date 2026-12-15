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
    assert_eq!(text("command").as_deref(), Some("cosmic-ext-applet-sundog"));
}

// The program's name stands in four places of the manifest: the command that
// flatpak runs, the name of the module, the line that installs the binary,
// and the folder of Cargo's downloads, which lies in the build folder that
// flatpak-builder names after the module. Each is compared whole, because a
// command that differs from the installed binary is found only when someone
// starts the bundle, and a Cargo folder under another name lies outside the
// module's build folder. The last check finds the program under another
// prefix on any other line.
#[test]
fn manifest_gives_the_program_one_name_in_every_place() {
    let manifest = manifest();
    let module = &manifest["modules"][0];
    assert_eq!(manifest["command"], "cosmic-ext-applet-sundog");
    assert_eq!(module["name"], "cosmic-ext-applet-sundog");
    assert_eq!(
        manifest["build-options"]["env"]["CARGO_HOME"],
        "/run/build/cosmic-ext-applet-sundog/cargo"
    );
    let installed: Vec<&str> = strings(&module["build-commands"])
        .into_iter()
        .filter(|command| command.contains("/app/bin"))
        .collect();
    assert_eq!(
        installed,
        ["install -Dm755 target/release/cosmic-ext-applet-sundog \
          /app/bin/cosmic-ext-applet-sundog"]
    );
    let text = serde_json::to_string(&manifest).unwrap();
    assert_eq!(
        text.matches("applet-sundog").count(),
        text.matches("cosmic-ext-applet-sundog").count(),
        "a line of the manifest gives the program another name"
    );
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
        ("target/release/cosmic-ext-applet-sundog", "/app/bin/"),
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

// The module also installs, each readable by all and not executable, the
// source offer beside the two licence files, since the bundle carries code
// whose licence asks for an offer of its source; the metainfo file, by
// which a store lists the applet; and the app icon in its three sizes. The
// weather icons are in the binary and need no install. Each command is
// compared whole, so a wrong mode or a wrong place fails here.
#[test]
fn the_module_installs_source_offer_metainfo_and_app_icons() {
    let manifest = manifest();
    let commands = strings(&manifest["modules"][0]["build-commands"]);
    let licences = format!("/app/share/licenses/{APP_ID}");
    let mut expected = vec![
        format!("install -Dm644 SOURCE-OFFER {licences}/SOURCE-OFFER"),
        format!(
            "install -Dm644 data/{APP_ID}.metainfo.xml /app/share/metainfo/{APP_ID}.metainfo.xml"
        ),
    ];
    for size in ["scalable", "16x16", "24x24"] {
        let icon = format!("icons/hicolor/{size}/apps/{APP_ID}.svg");
        expected.push(format!("install -Dm644 data/{icon} /app/share/{icon}"));
    }
    for command in &expected {
        assert!(
            commands.contains(&command.as_str()),
            "the module does not run: {command}"
        );
    }
    assert!(
        !commands
            .iter()
            .any(|command| command.contains("icons/weather")),
        "the weather icons are installed as files"
    );
}

// The module sets SUNDOG_PACKAGE to flatpak for its build, so that the
// About page of the bundle says that it is the Flatpak, and the manifest
// sets it nowhere else.
#[test]
fn the_module_builds_with_the_package_set_to_flatpak() {
    let manifest = manifest();
    let env = &manifest["modules"][0]["build-options"]["env"];
    assert_eq!(env["SUNDOG_PACKAGE"], "flatpak");
    let text = serde_json::to_string(&manifest).unwrap();
    assert_eq!(text.matches("SUNDOG_PACKAGE").count(), 1);
}
