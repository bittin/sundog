//! Helpers for the tests: the recorded answers and expected results under
//! `tests/data/`, and the comparison of a model with an expected file.
//!
//! The tests never make a network request. A recorded answer is two files:
//! `<name>.json`, the body as received, and `<name>.meta`, lines of
//! `name: value` with the status, the URL asked and the headers.

use crate::http::{KEPT_HEADERS, Response, Transport, TransportError};
use crate::provider::Answer;
use crate::time::{Time, parse_http_date};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// The twelve conditions that may reach the view, written out here rather
/// than taken from the code, so that a thirteenth value in the code fails
/// the tests instead of joining the list.
pub const TWELVE_CONDITIONS: [&str; 12] = [
    "clear",
    "partly_cloudy",
    "cloudy",
    "fog",
    "showers",
    "rain",
    "snow",
    "sleet",
    "graupel",
    "thunderstorm",
    "severe",
    "unknown",
];

/// The path of a file under `tests/data/`.
pub fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

/// The folder under `tests/data/` that holds the files whose form changed
/// in version 0.2, at the same paths as their earlier form.
const OVERLAY: &str = "0.2";

/// The path of a file under `tests/data/` as a test of version 0.2 reads
/// it: the file of the same path under `tests/data/0.2/` when there is
/// one, else the file itself. The earlier forms stay at their own paths
/// for the tests that still compare them, so a test of 0.2 that read the
/// path directly would compare the wrong form.
pub fn overlay(name: &str) -> PathBuf {
    let newer = data(&format!("{OVERLAY}/{name}"));
    if newer.exists() { newer } else { data(name) }
}

/// The names in a folder under `tests/data/` as a test of version 0.2
/// lists it: the names in the folder and in the same folder under
/// `tests/data/0.2/`, each once and in order. A name in both is read from
/// the overlay by `overlay`. A folder that is in neither place gives no
/// names.
pub fn overlay_names(folder: &str) -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    for place in [data(folder), data(&format!("{OVERLAY}/{folder}"))] {
        let Ok(entries) = std::fs::read_dir(&place) else {
            continue;
        };
        for entry in entries {
            names.insert(entry.unwrap().file_name().into_string().unwrap());
        }
    }
    names.into_iter().collect()
}

/// Every file under a folder of `tests/data/` with the extension
/// `extension`, as a test of version 0.2 lists it: each name relative to
/// `tests/data/`, from the folder and its subfolders merged with the same
/// folders under `tests/data/0.2/`, in name order. Each name is read with
/// `overlay`.
pub fn overlay_files(folder: &str, extension: &str) -> Vec<String> {
    let mut out = Vec::new();
    for name in overlay_names(folder) {
        let path = format!("{folder}/{name}");
        if overlay(&path).is_dir() {
            out.extend(overlay_files(&path, extension));
        } else if name.ends_with(&format!(".{extension}")) {
            out.push(path);
        }
    }
    out
}

/// How a test finds a file under `tests/data/` by its name: `data` for the
/// tests of version 0.1, `overlay` for those of 0.2.
type Resolve = fn(&str) -> PathBuf;

/// A new, empty folder for one test, under the build's `target/tmp/`, so
/// that a test never writes the config or cache folders of the account. The
/// folder is found from the test binary, `target/<profile>/deps/<binary>`,
/// so that it follows a build with its own target folder.
pub fn scratch(name: &str) -> PathBuf {
    let binary = std::env::current_exe().unwrap();
    let target = binary.ancestors().nth(3).unwrap();
    let folder = target.join("tmp/unit-tests").join(name);
    if folder.exists() {
        std::fs::remove_dir_all(&folder).unwrap();
    }
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn read(resolve: Resolve, name: &str) -> Vec<u8> {
    std::fs::read(resolve(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The rows of a tab-separated file with a header line, each as a map from
/// column name to text. An empty last column is kept as an empty text.
pub fn read_tsv(name: &str) -> Vec<BTreeMap<String, String>> {
    read_tsv_in(data, name)
}

fn read_tsv_in(resolve: Resolve, name: &str) -> Vec<BTreeMap<String, String>> {
    let text = String::from_utf8(read(resolve, name)).unwrap();
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    lines
        .filter(|line| !line.is_empty())
        .map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            assert!(cells.len() <= header.len(), "{name}: {line}");
            header
                .iter()
                .enumerate()
                .map(|(i, column)| (column.to_string(), cells.get(i).unwrap_or(&"").to_string()))
                .collect()
        })
        .collect()
}

/// A number written so that it reads back to the same bits.
pub fn repr_f64(value: f64) -> String {
    format!("{value:?}")
}

/// Whether a number of the model equals an expected one: within 1e-9 of
/// it, relative to its size once that is above 1. Results that went
/// through other arithmetic, as the expected files did, may differ in the
/// last bits, and a fixed absolute bound would be too tight for large
/// values and too loose for small ones.
pub fn close(got: f64, expected: f64) -> bool {
    (got - expected).abs() <= 1e-9 * expected.abs().max(1.0)
}

/// A recorded answer: its body and the lines of its `.meta` file.
pub struct Recorded {
    pub body: Vec<u8>,
    pub meta: BTreeMap<String, String>,
}

/// Reads the recorded answer `<name>.json` and `<name>.meta`.
pub fn recorded(name: &str) -> Recorded {
    recorded_in(data, name)
}

fn recorded_in(resolve: Resolve, name: &str) -> Recorded {
    let body = read(resolve, &format!("{name}.json"));
    let meta = String::from_utf8(read(resolve, &format!("{name}.meta"))).unwrap();
    let meta = meta
        .lines()
        .filter_map(|line| line.split_once(": "))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    Recorded { body, meta }
}

/// The lifetime in seconds of a recorded answer, from the expected
/// freshness table of its folder: the alert answers have a table of their
/// own.
fn lifetime(resolve: Resolve, name: &str) -> i64 {
    let file = format!("{name}.json");
    let table = if name.starts_with("alerts/") {
        "expected/alerts/freshness.tsv"
    } else {
        "expected/freshness.tsv"
    };
    read_tsv_in(resolve, table)
        .into_iter()
        .find(|row| row["file"] == file)
        .unwrap_or_else(|| panic!("no lifetime for {file}"))["lifetime_s"]
        .parse()
        .unwrap()
}

/// A recorded answer as the cache gives it to the provider: fetched at the
/// time of its `Date` header, and fresh until then plus its lifetime, but
/// for at least a minute. The tests read it with `v02::answer`.
fn answer_in(resolve: Resolve, name: &str) -> Answer {
    let recorded = recorded_in(resolve, name);
    let fetched_at: Time = parse_http_date(&recorded.meta["date"]).unwrap();
    Answer {
        body: recorded.body,
        fetched_at,
        fresh_until: fetched_at.plus(lifetime(resolve, name).max(60)),
    }
}

/// An expected result file, as JSON.
pub fn expected(name: &str) -> Value {
    expected_in(data, name)
}

fn expected_in(resolve: Resolve, name: &str) -> Value {
    serde_json::from_slice(&read(resolve, name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// A part of the model in the form of the expected files.
pub fn to_json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap()
}

/// Collects every difference between `got` and `expected` under `path`:
/// numbers by `close`, every other value exactly, and `null` only with an
/// absent value.
pub fn differences(got: &Value, expected: &Value, path: &str, out: &mut Vec<String>) {
    match (got, expected) {
        (Value::Number(g), Value::Number(e)) => {
            let (g, e) = (g.as_f64().unwrap(), e.as_f64().unwrap());
            if !close(g, e) {
                out.push(format!(
                    "{path}: got {}, expected {}",
                    repr_f64(g),
                    repr_f64(e)
                ));
            }
        }
        (Value::Object(g), Value::Object(e)) => {
            for key in g.keys().chain(e.keys().filter(|k| !g.contains_key(*k))) {
                let sub = format!("{path}.{key}");
                match (g.get(key), e.get(key)) {
                    (Some(g), Some(e)) => differences(g, e, &sub, out),
                    (Some(_), None) => out.push(format!("{sub}: not in the expected file")),
                    (None, _) => out.push(format!("{sub}: missing")),
                }
            }
        }
        (Value::Array(g), Value::Array(e)) => {
            if g.len() != e.len() {
                out.push(format!("{path}: {} entries, expected {}", g.len(), e.len()));
            }
            for (i, (g, e)) in g.iter().zip(e).enumerate() {
                differences(g, e, &format!("{path}[{i}]"), out);
            }
        }
        (g, e) if g == e => {}
        (g, e) => out.push(format!("{path}: got {g}, expected {e}")),
    }
}

/// Fails, listing the differences, unless `got` matches `expected` field
/// by field.
pub fn assert_matches_expected(got: &Value, expected: &Value) {
    let mut out = Vec::new();
    differences(got, expected, "$", &mut out);
    assert!(
        out.is_empty(),
        "{} differences:\n{}",
        out.len(),
        out.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// A recorded answer as the transport gives it: the status, the headers of
/// its `.meta` and its body, arriving at the time of its `Date` header. A
/// recorded timeout has no answer, and gives none here.
///
/// An answer recorded without a `Date` arrives at the start of the Unix
/// epoch. Only error answers lack one, and the provider never keeps an
/// error answer, so that time is never read; a fixed time keeps the test
/// away from the local clock all the same.
pub fn response(name: &str) -> Option<Response> {
    response_in(data, name)
}

fn response_in(resolve: Resolve, name: &str) -> Option<Response> {
    let recorded = recorded_in(resolve, name);
    let status = recorded.meta["status"].parse().ok()?;
    let headers = KEPT_HEADERS
        .iter()
        .filter_map(|h| Some((h.to_string(), recorded.meta.get(*h)?.clone())))
        .collect();
    let received_at = match recorded.meta.get("date") {
        Some(date) => parse_http_date(date).unwrap(),
        None => Time::from_unix(0),
    };
    Some(Response {
        status,
        headers,
        body: recorded.body,
        received_at,
    })
}

/// One request as the transport received it.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

/// Named in a scenario in place of a recorded file, this makes the
/// transport refuse the body of that URL as too large, as the real
/// transport refuses a body over its limit. No recorded file is large
/// enough to be refused, and a test may not make up a body of its own.
pub const TOO_LARGE: &str = "<a body too large to read>";

/// A transport that serves recorded answers, so that a test can run a
/// provider without the network. A test names its scenario: the URLs it
/// expects, each with the recorded file that answers it, or `TOO_LARGE`.
/// The URL of the pair is the one served, whatever URL the file was
/// recorded at, so that a file can stand in for the answer of another URL.
/// A request for any URL outside the scenario fails the test at once, and
/// every request is kept so that the test can check which URLs were asked,
/// in which order, with which headers.
pub struct Scenario {
    pairs: Vec<(String, String)>,
    asked: Mutex<Vec<Asked>>,
    resolve: Resolve,
}

impl Scenario {
    pub fn new(pairs: &[(&str, &str)]) -> Scenario {
        Scenario::with(data, pairs)
    }

    fn with(resolve: Resolve, pairs: &[(&str, &str)]) -> Scenario {
        Scenario {
            pairs: pairs
                .iter()
                .map(|(url, file)| (url.to_string(), file.to_string()))
                .collect(),
            asked: Mutex::new(Vec::new()),
            resolve,
        }
    }

    /// Every request so far, in order.
    pub fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }

    /// The URLs of every request so far, in order.
    pub fn urls(&self) -> Vec<String> {
        self.asked().into_iter().map(|a| a.url).collect()
    }
}

impl Transport for Scenario {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response, TransportError> {
        self.asked.lock().unwrap().push(Asked {
            url: url.to_owned(),
            headers: headers
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
        });
        let Some((_, file)) = self.pairs.iter().find(|(u, _)| u == url) else {
            panic!("the test asked {url}, which is not in its scenario");
        };
        if file == TOO_LARGE {
            return Err(TransportError::TooLarge);
        }
        response_in(self.resolve, file)
            .ok_or_else(|| TransportError::Network(format!("{file}: timeout")))
    }
}

/// The same helpers for the tests of version 0.2, which read every file
/// under `tests/data/` through `overlay`, so that they compare the 0.2 form
/// of a file wherever it has one.
pub mod v02 {
    use super::*;

    pub fn read_tsv(name: &str) -> Vec<BTreeMap<String, String>> {
        read_tsv_in(overlay, name)
    }

    pub fn recorded(name: &str) -> Recorded {
        recorded_in(overlay, name)
    }

    pub fn answer(name: &str) -> Answer {
        answer_in(overlay, name)
    }

    pub fn expected(name: &str) -> Value {
        expected_in(overlay, name)
    }

    pub fn response(name: &str) -> Option<Response> {
        response_in(overlay, name)
    }

    /// A transport that serves the recorded answers of its scenario read
    /// through `overlay`.
    pub fn scenario(pairs: &[(&str, &str)]) -> Scenario {
        Scenario::with(overlay, pairs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // A file with a 0.2 form is read from the overlay, and one without from
    // its own path; the earlier form stays readable at its path. A listing
    // holds the names of the folder and of the same folder in the overlay,
    // each once, and a folder in neither place lists nothing. A listing of
    // files goes down into the subfolders of both places.
    #[test]
    fn the_overlay_gives_the_newer_form_where_there_is_one() {
        let model = "expected/denver/model.json";
        assert_eq!(overlay(model), data("0.2/expected/denver/model.json"));
        assert_ne!(
            std::fs::read(overlay(model)).unwrap(),
            std::fs::read(data(model)).unwrap()
        );
        let freshness = "expected/freshness.tsv";
        assert!(data(freshness).exists());
        assert!(!data(&format!("0.2/{freshness}")).exists());
        assert_eq!(overlay(freshness), data(freshness));

        // The answer of one line under the title is only in the overlay,
        // the answer of an ended alert only at its own path.
        let names = overlay_names("alerts/derived");
        assert!(!data("alerts/derived/what-line.json").exists());
        assert!(data("0.2/alerts/derived/what-line.json").exists());
        assert!(names.contains(&"what-line.json".to_owned()));
        assert!(data("alerts/derived/expired.json").exists());
        assert!(!data("0.2/alerts/derived/expired.json").exists());
        assert!(names.contains(&"expired.json".to_owned()));
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(names, sorted);
        assert!(overlay_names("no-such-folder").is_empty());

        let metas = overlay_files("alerts", "meta");
        for name in [
            "alerts/derived/what-line.meta",
            "alerts/live/dallas-one.meta",
        ] {
            assert!(metas.contains(&name.to_owned()), "{name}");
        }
        assert!(metas.iter().all(|name| name.ends_with(".meta")));
        assert!(overlay_files("no-such-folder", "meta").is_empty());
    }

    // A difference of 1e-9 times the size of the expected value, or 1e-9
    // below a size of 1, passes; twice that fails, whatever the sign.
    #[test]
    fn numbers_match_within_a_relative_bound() {
        assert!(close(1e-9, 0.0));
        assert!(!close(2e-9, 0.0));
        assert!(close(0.5 + 0.9e-9, 0.5));
        assert!(!close(0.5 + 2e-9, 0.5));
        let large = 1.0e6;
        assert!(close(large + 0.999e-3, large));
        assert!(close(-large - 0.999e-3, -large));
        assert!(!close(large + 2e-3, large));
        assert!(!close(-large + 2e-3, -large));
        // A difference far above 1e-9 itself still passes for a large value.
        assert!(close(large + 0.5e-3, large));
    }

    // In a comparison of files, a number within the bound matches, null
    // matches only an absent value, and texts match only exactly.
    #[test]
    fn files_match_numbers_by_the_bound_and_null_only_with_absent() {
        let expected = json!({"a": 1000.0, "b": null, "c": "2026-11-24T01:00:00Z"});
        let matches = |got: Value| {
            let mut out = Vec::new();
            differences(&got, &expected, "$", &mut out);
            out.is_empty()
        };
        assert!(matches(
            json!({"a": 1000.0 + 0.9e-6, "b": null, "c": "2026-11-24T01:00:00Z"})
        ));
        assert!(!matches(
            json!({"a": 1000.0 + 2e-6, "b": null, "c": "2026-11-24T01:00:00Z"})
        ));
        assert!(!matches(
            json!({"a": 1000.0, "b": 0.0, "c": "2026-11-24T01:00:00Z"})
        ));
        assert!(!matches(
            json!({"a": null, "b": null, "c": "2026-11-24T01:00:00Z"})
        ));
        assert!(!matches(json!({"a": 1000.0, "c": "2026-11-24T01:00:00Z"})));
        assert!(!matches(
            json!({"a": 1000.0, "b": null, "c": "2026-11-24T01:00:00z"})
        ));
    }

    // The expected Denver model matches itself, and a copy with one
    // temperature off by a tenth of a degree differs in that one field.
    #[test]
    fn the_comparison_finds_a_changed_field_of_the_model() {
        let expected = super::expected("expected/denver/model.json");
        assert_matches_expected(&expected, &expected);
        let mut changed = expected.clone();
        let temperature = &mut changed["hourly"]["entries"][10]["temperature_c"];
        *temperature = json!(temperature.as_f64().unwrap() + 0.1);
        let mut out = Vec::new();
        differences(&changed, &expected, "$", &mut out);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(
            out[0].starts_with("$.hourly.entries[10].temperature_c"),
            "{out:?}"
        );
    }
}
