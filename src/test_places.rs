//! Places and settings that the tests of several files share: the places
//! by their names, settings with one of them as the current place, and the
//! form in which the expected files write a place, a list and the files
//! that a sequence of actions starts from.

use crate::config::{PlaceEntry, Settings};
use crate::provider::Area;
use crate::testing::scratch;
use serde_json::{Value, json};

/// A place of the user's list as a new one enters it: no source chosen for
/// it, and its area not known yet.
pub fn entry(name: &str, latitude: f64, longitude: f64) -> PlaceEntry {
    PlaceEntry {
        name: Some(name.to_owned()),
        latitude,
        longitude,
        ..PlaceEntry::default()
    }
}

pub fn denver() -> PlaceEntry {
    entry("Denver, CO", 39.74, -104.99)
}

pub fn leadville() -> PlaceEntry {
    entry("Leadville", 39.25, -106.29)
}

/// The place that an expected file writes as the list of its name or
/// `null`, its latitude, its longitude, its source or `null`, and its area.
#[track_caller]
pub fn listed_place(value: &Value) -> PlaceEntry {
    PlaceEntry {
        name: value[0].as_str().map(str::to_owned),
        latitude: value[1].as_f64().unwrap(),
        longitude: value[2].as_f64().unwrap(),
        source: value[3].as_str().map(str::to_owned),
        area: serde_json::from_value(value[4].clone()).unwrap(),
    }
}

/// Settings that list `places`, the first of them the current place.
#[track_caller]
pub fn settings_listing(places: Vec<PlaceEntry>) -> Settings {
    let current = places.first().expect("the first place is the current one");
    Settings {
        latitude: Some(current.latitude),
        longitude: Some(current.longitude),
        place_name: current.name.clone(),
        places,
        ..Settings::default()
    }
}

/// A place as the expected files write it: its name or `null`, its
/// coordinates, and its source and area only when they are not at their
/// default.
pub fn entry_value(entry: &PlaceEntry) -> Value {
    let mut value = json!({
        "name": entry.name,
        "latitude": entry.latitude,
        "longitude": entry.longitude,
    });
    if let Some(source) = &entry.source {
        value["source"] = json!(source);
    }
    if entry.area != Area::Unknown {
        value["area"] = serde_json::to_value(entry.area).unwrap();
    }
    value
}

/// A list of places as the expected files write it.
pub fn list_value(list: &[PlaceEntry]) -> Value {
    Value::Array(list.iter().map(entry_value).collect())
}

/// The settings of a sequence's start: its files written in a test config
/// folder, the `places` and `new_place_source` files as the sequence gives
/// their text, then read as the applet reads them. Gives the problems of
/// the reading too.
///
/// `test` names the calling test and is part of the folder's name. Two
/// tests that run at the same time each need their own folder: with a
/// shared one, one test empties the folder while the other writes into
/// it, and the emptying fails because the folder is not empty.
#[track_caller]
pub fn start_of(test: &str, name: &str, start: &Value) -> (Settings, Vec<String>) {
    let folder = scratch(&format!("settings-start-{test}-{name}"));
    let write = |key: &str, text: &str| std::fs::write(folder.join(key), text).unwrap();
    if let Some(text) = start["places_file"].as_str() {
        write("places", text);
    }
    for key in ["latitude", "longitude"] {
        if let Some(value) = start[key].as_f64() {
            write(key, &ron::to_string(&Some(value)).unwrap());
        }
    }
    if let Some(text) = start["place_name"].as_str() {
        write("place_name", &ron::to_string(&Some(text)).unwrap());
    }
    if let Some(text) = start["new_place_source_file"].as_str() {
        write("new_place_source", text);
    }
    Settings::read(&folder)
}
