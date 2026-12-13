//! Tests of the cache files that NWS rounds write and read back: the
//! recorded Denver answers through the provider-neutral disk cache.

use super::Nws;
use super::round::tests::{
    FORECAST, HOURLY, KAPA, KBJC, KBKF, POINTS, denver, denver_now, denver_with,
};
use crate::cache::MemoryCache;
use crate::disk_cache::{DiskCache, load_at_start};
use crate::provider::Provider;
use crate::provider::{Forecast, Place, ProviderError};
use crate::refresh::Refresh;
use crate::refresh::tests::{at, denver_settings};
use crate::testing::{Scenario, data, scratch};
use crate::time::{Time, parse_iso};
use crate::view;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::sync::Arc;

/// The place of the expected cache files under `expected/cache/`.
const DENVER_TEXT: &str = "39.74,-104.99";

fn nws(scenario: Scenario) -> Nws {
    Nws::new(Box::new(scenario))
}

/// A round that nothing abandons, as every round of these tests is.
fn round(
    provider: &dyn Provider,
    disk: Option<&DiskCache>,
    place: &Place,
    now: Time,
    cache: &mut MemoryCache,
) -> Result<Forecast, ProviderError> {
    let kept = std::sync::atomic::AtomicBool::new(false);
    crate::disk_cache::round(provider, disk, place, now, cache, &kept)
}

fn json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

// A cold Denver round writes one file for each kind, the observation being
// that of KAPA, the station that gives the current conditions. The hourly
// file has exactly the fields of the expected good file, the body as it
// arrived. A later round in which NWS no longer knows the grid point drops
// the point, and its file is removed with it.
#[test]
fn a_round_writes_each_kind_with_its_body_as_received_and_removes_a_dropped_one() {
    let folder = scratch("nws-cache-written");
    let disk = DiskCache::new(folder.clone(), "nws");
    let mut cache = MemoryCache::new();
    let provider = nws(denver_with(&[]));
    round(&provider, Some(&disk), &denver(), denver_now(), &mut cache).unwrap();

    assert_eq!(
        names(&folder),
        [
            "nws-forecast.json",
            "nws-griddata.json",
            "nws-hourly.json",
            "nws-observation.json",
            "nws-points.json",
            "nws-stations.json",
        ]
    );
    assert_eq!(
        json(&folder.join("nws-hourly.json")),
        json(&data("expected/cache/hourly-good.json"))
    );
    assert_eq!(json(&folder.join("nws-observation.json"))["url"], KAPA);
    assert_eq!(json(&folder.join("nws-points.json"))["url"], POINTS);

    let moved = nws(denver_with(&[(FORECAST, "nws/errors/gridpoint-unknown")]));
    let later = denver_now().plus(2 * 3600);
    round(&moved, Some(&disk), &denver(), later, &mut cache).unwrap_err();
    assert!(!folder.join("nws-points.json").exists());
    assert!(folder.join("nws-hourly.json").exists());
}

/// Copies one of the expected cache files into `folder` as the hourly file.
fn place_file(folder: &Path, name: &str) {
    fs::copy(
        data(&format!("expected/cache/{name}")),
        folder.join("nws-hourly.json"),
    )
    .unwrap();
}

// Half an hour after the good file was fetched, the good file is used, and
// so is a file fetched an instant ago. The cut file, the file of version 0
// and the file fetched 8 days ago are each ignored and removed; the good
// file is ignored for another place.
#[test]
fn refused_files_and_files_of_another_place_are_ignored_and_removed() {
    let folder = scratch("nws-cache-refused");
    let disk = DiskCache::new(folder.clone(), "nws");
    let provider = nws(Scenario::new(&[]));
    let reads_as = |kind: &str, body: &[u8]| provider.reads_as(kind, body);
    let now: Time = parse_iso("2026-11-24T02:00:00Z").unwrap().time;

    place_file(&folder, "hourly-good.json");
    let used = disk.load(DENVER_TEXT, now, &reads_as);
    assert_eq!(used.len(), 1);
    assert_eq!(used[0].url, HOURLY);
    assert_eq!(used[0].fetched_at.to_string(), "2026-11-24T01:31:47Z");
    assert_eq!(used[0].fresh_until.to_string(), "2026-11-24T02:31:47Z");
    assert!(folder.join("nws-hourly.json").exists());

    for refused in [
        "hourly-broken.json",
        "hourly-version-0.json",
        "hourly-old.json",
    ] {
        place_file(&folder, refused);
        assert!(
            disk.load(DENVER_TEXT, now, &reads_as).is_empty(),
            "{refused}"
        );
        assert!(!folder.join("nws-hourly.json").exists(), "{refused}");
    }

    place_file(&folder, "hourly-good.json");
    assert!(disk.load("48.85,2.35", now, &reads_as).is_empty());
    assert!(!folder.join("nws-hourly.json").exists());
}

// The store of read alerts, `viewed-alerts.json`, sits in the cache folder
// beside the cache files. At start the checks of the cache files neither
// use it nor remove it, beside the good hourly file and beside each of the
// refused ones, which are removed; and the store still reads as before.
#[test]
fn the_store_of_read_alerts_is_neither_used_nor_removed_at_start() {
    let folder = scratch("nws-cache-viewed");
    let store = crate::testing::overlay("expected/viewed/good.json");
    let viewed_file = folder.join(crate::viewed::FILE_NAME);
    fs::copy(&store, &viewed_file).unwrap();
    let before = crate::viewed::read(&folder);
    assert_eq!(before.entries().len(), 3);

    let disk = DiskCache::new(folder.clone(), "nws");
    let provider = nws(Scenario::new(&[]));
    let reads_as = |kind: &str, body: &[u8]| provider.reads_as(kind, body);
    let now: Time = parse_iso("2026-11-24T02:00:00Z").unwrap().time;
    for (name, used) in [
        ("hourly-good.json", 1),
        ("hourly-broken.json", 0),
        ("hourly-version-0.json", 0),
        ("hourly-old.json", 0),
    ] {
        place_file(&folder, name);
        crate::take_logged();
        let loaded = disk.load(DENVER_TEXT, now, &reads_as);
        assert_eq!(loaded.len(), used, "{name}");
        assert!(loaded.iter().all(|c| c.url == HOURLY), "{name}");
        let logged = crate::take_logged();
        assert!(
            logged.iter().all(|line| !line.contains("viewed-alerts")),
            "{name}: {logged:?}"
        );
        assert_eq!(fs::read(&viewed_file).unwrap(), fs::read(&store).unwrap());
    }
    assert_eq!(crate::viewed::read(&folder), before);
}

// A folder in the cache folder, and a link named `nws-hourly.json` to a
// copy of the good file outside it, are neither used nor removed: the link
// is not followed, so no hourly answer comes from the disk, although the
// file it points to would be used.
#[test]
fn a_folder_and_a_link_in_the_cache_folder_stay_and_are_not_read() {
    let base = scratch("nws-cache-link");
    let folder = base.join("cache");
    fs::create_dir(&folder).unwrap();
    let outside = base.join("hourly-good.json");
    fs::copy(data("expected/cache/hourly-good.json"), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, folder.join("nws-hourly.json")).unwrap();
    fs::create_dir(folder.join("nws-forecast.json")).unwrap();

    let disk = DiskCache::new(folder.clone(), "nws");
    let provider = nws(Scenario::new(&[]));
    let reads_as = |kind: &str, body: &[u8]| provider.reads_as(kind, body);
    let now: Time = parse_iso("2026-11-24T02:00:00Z").unwrap().time;
    assert!(disk.load(DENVER_TEXT, now, &reads_as).is_empty());
    assert_eq!(names(&folder), ["nws-forecast.json", "nws-hourly.json"]);
    assert!(folder.join("nws-hourly.json").is_symlink());
    assert!(folder.join("nws-forecast.json").is_dir());

    // The same file, in the folder itself, is used.
    let plain = DiskCache::new(base.clone(), "nws");
    fs::rename(&outside, base.join("nws-hourly.json")).unwrap();
    let used = plain.load(DENVER_TEXT, now, &reads_as);
    assert_eq!(used.len(), 1);
    assert_eq!(used[0].url, HOURLY);
}

// The files that one run of the applet writes are read back at the next
// start into a new memory cache and give a model before any request. The
// first round of the new run asks only for what is not kept: the two
// stations before KAPA, whose observations did not go to disk.
#[test]
fn the_files_of_one_run_give_the_model_at_the_next_start() {
    let folder = scratch("nws-cache-restart");
    let disk = DiskCache::new(folder.clone(), "nws");
    let first = nws(denver_with(&[]));
    let model = round(
        &first,
        Some(&disk),
        &denver(),
        denver_now(),
        &mut MemoryCache::new(),
    )
    .unwrap();

    let mut cache = MemoryCache::new();
    let next = nws(Scenario::new(&[]));
    let shown = load_at_start(&next, Some(&disk), &denver(), denver_now(), &mut cache).unwrap();
    assert_eq!(shown.hourly.fetched_at, model.hourly.fetched_at);
    assert_eq!(shown.current, model.current);
    let network = denver_with(&[]);
    super::round::round(&network, &mut cache, &denver(), denver_now()).unwrap();
    assert_eq!(network.urls(), [KBJC, KBKF]);
}

// At the next start, half an hour after the files of one run were written,
// with the hourly file replaced by the expected good file, the read of the
// disk alone gives the panel the Denver temperature and icon, and the
// tooltip the age of the observation. Nothing is asked: any request would
// fail the read. The first round is then due, but has not run. Two hours
// after the observation, the same model is marked with its age.
#[test]
fn at_start_the_panel_shows_the_model_of_the_disk_with_its_age() {
    crate::i18n::testing::english();
    let folder = scratch("nws-cache-panel");
    let disk = DiskCache::new(folder.clone(), "nws");
    round(
        &nws(denver_with(&[])),
        Some(&disk),
        &denver(),
        denver_now(),
        &mut MemoryCache::new(),
    )
    .unwrap();
    place_file(&folder, "hourly-good.json");

    let mut refresh = Refresh::new(Arc::new(nws(Scenario::new(&[]))), Some(disk));
    let load = refresh.settings_changed(denver_settings(), at(0)).unwrap();
    let started = denver_now().plus(1800);
    let first_round = refresh.finished(load.run_at(started), at(0));
    assert!(first_round.is_some());
    assert!(refresh.error().is_none());

    let shown = view::panel(&refresh.view_state(), started);
    assert_eq!(shown.icon, view::Icon::File("clear-night-full.svg"));
    assert_eq!(shown.text, "28°F");
    assert_eq!(shown.tooltip.first().unwrap(), "Denver, CO");
    assert_eq!(shown.tooltip.last().unwrap(), "Updated 30 min ago");
    let later = view::panel(&refresh.view_state(), denver_now().plus(7200));
    assert_eq!(later.text, "28°F \u{b7} 2h");
}

// With only the point and the hourly forecast on disk, there is no model
// at start: the 12-hour forecast is needed too.
#[test]
fn files_that_are_not_enough_give_no_model_at_start() {
    let folder = scratch("nws-cache-partial");
    let disk = DiskCache::new(folder.clone(), "nws");
    round(
        &nws(denver_with(&[])),
        Some(&disk),
        &denver(),
        denver_now(),
        &mut MemoryCache::new(),
    )
    .unwrap();
    fs::remove_file(folder.join("nws-forecast.json")).unwrap();
    let next = nws(Scenario::new(&[]));
    let mut cache = MemoryCache::new();
    assert!(load_at_start(&next, Some(&disk), &denver(), denver_now(), &mut cache).is_none());
}

// A cache folder that cannot be made leaves the round as it would be with
// no disk at all: the model is made, and the answers stay in memory.
#[test]
fn a_cache_folder_that_cannot_be_written_leaves_the_round_working() {
    let base = scratch("nws-cache-unwritable");
    fs::write(base.join("file"), "").unwrap();
    let disk = DiskCache::new(base.join("file/cache"), "nws");
    let mut cache = MemoryCache::new();
    let provider = nws(denver_with(&[]));
    let model = round(&provider, Some(&disk), &denver(), denver_now(), &mut cache);
    assert!(model.is_ok(), "{model:?}");
    assert!(cache.get(HOURLY).is_some());
    assert!(cache.get(KAPA).is_some());
}
