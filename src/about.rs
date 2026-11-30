//! The About page of the popup as plain data, apart from the toolkit: the
//! version and the package of the build, the two data sources with what
//! each is doing, the links, and the text that `Copy details` puts on the
//! clipboard.
//!
//! The page never names a service itself. The forecast's provider and the
//! place search each describe themselves with a `Source`, so that a change
//! of service changes no line here.

use serde::Serialize;

use crate::geocoder::{self, SearchError};
use crate::popup::age_words;
use crate::provider::ProviderError;
use crate::view;

/// The title of the page's first line.
pub const TITLE: &str = "Sundog";
/// The summary under the version, the same as in the metainfo file.
pub const SUMMARY: &str = "Weather and alerts in the panel";
/// The licence and the copyright line of the product's `LICENSE`.
pub const LICENSE: &str = "MIT License";
pub const COPYRIGHT: &str = "Copyright (c) 2026 the Sundog authors";
/// The applet's ID, as the desktop file and the Flatpak name it.
pub const APP_ID: &str = "io.github.elalonde.sundog";
/// The project's home, which three of the links share.
pub const HOME: &str = "https://github.com/elalonde/sundog";

/// The titles of the two rows of the card of data sources.
pub const FORECAST_TITLE: &str = "Forecast and alerts";
pub const SEARCH_TITLE: &str = "Place search";

/// How a data source describes itself on the About page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// The name of the service, as the copied details give it.
    pub name: &'static str,
    /// The address of the service, which the page shows after the name.
    /// The copied details leave it out, since they hold no host.
    pub address: Option<&'static str>,
    /// The credit line that the service asks for.
    pub attribution: &'static str,
}

/// The source that the test providers give, a service that does not
/// exist.
#[cfg(test)]
pub const TEST_SOURCE: Source = Source {
    name: "Test forecast",
    address: Some("forecast.invalid"),
    attribution: "Data made up for the tests.",
};

impl Source {
    /// The name as the card shows it: with the address in brackets when
    /// there is one.
    fn shown_name(&self) -> String {
        match self.address {
            Some(address) => format!("{} ({address})", self.name),
            None => self.name.to_owned(),
        }
    }
}

/// What the forecast is doing, from memory only.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ForecastState {
    /// Whether a usable place is set.
    pub place: bool,
    /// The age of the data shown, in seconds, when there is a forecast.
    pub age_seconds: Option<i64>,
    /// The error of the last round, when it failed.
    pub error: Option<ProviderError>,
}

/// What the place search did since the applet started.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchState {
    /// The time since the answer of the last search, in seconds, when a
    /// search was answered.
    pub age_seconds: Option<i64>,
    /// The error of the last search, when it failed.
    pub error: Option<SearchError>,
}

/// Everything the About page is computed from.
pub struct Inputs<'a> {
    /// The crate's version, such as `0.2.0` or `0.2.0-dev`.
    pub version: &'a str,
    /// The value that the build set for the package, when it set one.
    pub package: Option<&'a str>,
    pub forecast: ForecastState,
    pub forecast_source: Source,
    pub search: SearchState,
    pub search_source: Source,
}

/// One row of the card of data sources.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SourceRow {
    pub title: &'static str,
    pub name: String,
    pub state: String,
    pub attribution: &'static str,
    /// Whether the state line tells of a working source, which the page
    /// marks with a small dot; an error line has none.
    #[serde(skip)]
    pub ok: bool,
}

/// The About page as it is drawn, with no type of the toolkit.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AboutView {
    pub title: &'static str,
    pub version: String,
    pub summary: &'static str,
    /// The card of facts, as label and value.
    pub facts: Vec<(&'static str, String)>,
    pub sources: Vec<SourceRow>,
    /// The card of links, as label and address.
    pub links: Vec<(&'static str, String)>,
    /// The text that `Copy details` writes to the clipboard.
    pub copy: String,
}

/// A state line, and whether it is one of the page's own texts or the
/// message of an error. The copied details write the two differently.
enum State {
    Fixed(String),
    Error(String),
}

impl State {
    /// The line as the card shows it.
    fn shown(&self) -> &str {
        match self {
            State::Fixed(text) | State::Error(text) => text,
        }
    }

    /// The line as the copied details give it. A text of the page reads as
    /// the middle of a sentence: the dot that joins its parts becomes a
    /// comma and its first letter goes to lower case. An error message
    /// stays as the user saw it.
    fn copied(&self) -> String {
        match self {
            State::Fixed(text) => {
                let text = text.replace(" · ", ", ");
                let mut letters = text.chars();
                match letters.next() {
                    Some(first) => first.to_lowercase().chain(letters).collect(),
                    None => text,
                }
            }
            State::Error(text) => text.clone(),
        }
    }
}

/// The forecast's state line. A failed last round wins over older data,
/// so that the page never says the source is in use while it fails.
fn forecast_state(state: &ForecastState) -> State {
    if !state.place {
        return State::Fixed("Not in use: no place set".to_owned());
    }
    if let Some(error) = &state.error {
        return State::Error(view::error_message(error));
    }
    match state.age_seconds {
        Some(age) => State::Fixed(format!("In use · last answer {}", age_words(age))),
        None => State::Fixed("Waiting for the first answer".to_owned()),
    }
}

/// The place search's state line, by the same rule.
fn search_state(state: &SearchState) -> State {
    if let Some(error) = &state.error {
        return State::Error(geocoder::error_message(error));
    }
    match state.age_seconds {
        Some(age) => State::Fixed(format!("Last search {}", age_words(age))),
        None => State::Fixed("No search since start".to_owned()),
    }
}

/// The address of the third-party notices of `version`. A release has a
/// tag of its own; a version in development, which has a `-` in it, has
/// none yet, so its notices are read on the branch of its version line.
pub fn notices_address(version: &str) -> String {
    let at = if version.contains('-') {
        let mut parts = version.split(['.', '-']);
        let major = parts.next().unwrap_or_default();
        let minor = parts.next().unwrap_or_default();
        format!("{major}.{minor}")
    } else {
        format!("v{version}")
    };
    format!("{HOME}/blob/{at}/THIRD-PARTY.md")
}

/// The About page for `inputs`.
pub fn about_view(inputs: &Inputs) -> AboutView {
    let package = crate::package::text(inputs.package);
    let forecast = forecast_state(&inputs.forecast);
    let search = search_state(&inputs.search);
    let row = |title, source: &Source, state: &State| SourceRow {
        title,
        name: source.shown_name(),
        state: state.shown().to_owned(),
        attribution: source.attribution,
        ok: matches!(state, State::Fixed(_)),
    };
    let copy = format!(
        "{TITLE} {version}\nPackage: {package}\nApp ID: {APP_ID}\n\
         {FORECAST_TITLE} ({forecast_name}): {forecast_state}\n\
         {SEARCH_TITLE} ({search_name}): {search_state}\n",
        version = inputs.version,
        forecast_name = inputs.forecast_source.name,
        forecast_state = forecast.copied(),
        search_name = inputs.search_source.name,
        search_state = search.copied(),
    );
    AboutView {
        title: TITLE,
        version: format!("Version {}", inputs.version),
        summary: SUMMARY,
        facts: vec![
            ("Package", package.to_owned()),
            ("License", LICENSE.to_owned()),
            ("Copyright", COPYRIGHT.to_owned()),
        ],
        sources: vec![
            row(FORECAST_TITLE, &inputs.forecast_source, &forecast),
            row(SEARCH_TITLE, &inputs.search_source, &search),
        ],
        links: vec![
            ("Homepage", HOME.to_owned()),
            ("Source code", HOME.to_owned()),
            ("Report a problem", format!("{HOME}/issues")),
            ("Third-party notices", notices_address(inputs.version)),
        ],
        copy,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::Value;

    /// The cases of the expected About pages.
    pub(crate) const CASES: [&str; 6] = [
        "flatpak-in-use",
        "source-dev-waiting",
        "deb-no-place",
        "other-package-errors",
        "empty-package-data-errors",
        "no-result",
    ];

    /// The error that an expected file writes as its kind and status.
    fn provider_error(value: &Value) -> Option<ProviderError> {
        let kind = value.get("kind")?.as_str()?;
        Some(match kind {
            "network" => ProviderError::Network,
            "service" => ProviderError::Service {
                status: value["status"].as_u64().unwrap() as u16,
                wait_seconds: None,
            },
            "not_covered" => ProviderError::NotCovered { wait_seconds: 0 },
            "data" => ProviderError::Data(String::new()),
            other => panic!("no error kind {other}"),
        })
    }

    fn search_error(value: &Value) -> Option<SearchError> {
        let kind = value.get("kind")?.as_str()?;
        Some(match kind {
            "network" => SearchError::Network,
            "service" => SearchError::Service(value["status"].as_u64().unwrap() as u16),
            "data" => SearchError::Data,
            other => panic!("no error kind {other}"),
        })
    }

    /// The expected file of `case`, read through the overlay.
    pub(crate) fn expected(case: &str) -> Value {
        crate::testing::v02::expected(&format!("expected/about/{case}.json"))
    }

    /// The input of `case`, with the version and the package value apart,
    /// since a test of the applet takes those from its build.
    pub(crate) fn states(case: &str) -> (String, Option<String>, ForecastState, SearchState) {
        let input = expected(case)["input"].clone();
        let forecast = &input["forecast"];
        let search = &input["search"];
        (
            input["version"].as_str().unwrap().to_owned(),
            input["package"].as_str().map(str::to_owned),
            ForecastState {
                place: forecast["place"].as_bool().unwrap(),
                age_seconds: forecast["age_s"].as_i64(),
                error: provider_error(&forecast["error"]),
            },
            SearchState {
                age_seconds: search["age_s"].as_i64(),
                error: search_error(&search["error"]),
            },
        )
    }

    /// The About page of `case`, with the sources that the applet's own
    /// provider and geocoder describe.
    pub(crate) fn view_of(case: &str) -> AboutView {
        let (version, package, forecast, search) = states(case);
        about_view(&Inputs {
            version: &version,
            package: package.as_deref(),
            forecast,
            forecast_source: crate::provider::provider().source(),
            search,
            search_source: crate::geocoder::geocoder().source(),
        })
    }

    /// The parts of the view of `case` named by `fields`, beside the same
    /// parts of the expected file.
    fn compare(case: &str, fields: &[&str]) {
        let got = crate::testing::to_json(&view_of(case));
        let expected = expected(case)["view"].clone();
        for field in fields {
            crate::testing::assert_matches_expected(&got[field], &expected[field]);
        }
    }

    // Each case gives the title, the version line, the summary and the
    // card of facts of its expected file: the Flatpak and the Debian
    // package by name, and no value, an empty one or that of a package
    // this project does not build as a build from source.
    #[test]
    fn the_title_version_summary_and_facts_of_each_case() {
        for case in CASES {
            compare(case, &["title", "version", "summary", "facts"]);
        }
    }

    // Each case gives the whole About page of its expected file, written
    // out as plain data: every field of the file with its value, each
    // source row and link among them, and no field that the file does not
    // have. Leaving a field out of the page fails here.
    #[test]
    fn each_about_page_matches_its_expected_page_field_by_field() {
        for case in CASES {
            let got = crate::testing::to_json(&view_of(case));
            let expected = expected(case)["view"].clone();
            let mut out = Vec::new();
            crate::testing::differences(&got, &expected, "$", &mut out);
            assert!(out.is_empty(), "{case}: {out:?}");
        }
    }

    // Each case gives the card of data sources of its expected file, with
    // the name and the credit that the provider and the geocoder give: in
    // use with its age, waiting, with no place, and the message of a
    // failed round or search, which wins over the age of older data. Every
    // state line but an error has the success dot: also waiting for the
    // first answer, no place set, no search yet and a search that found
    // nothing.
    #[test]
    fn the_data_sources_of_each_case() {
        for case in CASES {
            compare(case, &["sources"]);
        }
        let dots = [
            ("flatpak-in-use", [true, true]),
            ("source-dev-waiting", [true, true]),
            ("deb-no-place", [true, true]),
            ("other-package-errors", [false, false]),
            ("empty-package-data-errors", [false, false]),
            ("no-result", [true, true]),
        ];
        assert_eq!(dots.map(|(case, _)| case), CASES);
        for (case, want) in dots {
            let got = view_of(case)
                .sources
                .iter()
                .map(|s| s.ok)
                .collect::<Vec<_>>();
            assert_eq!(got, want, "{case}");
        }
    }

    // Each case gives the links of its expected file. The notices of a
    // release are read at its tag, those of a version in development on
    // the branch of its line, since it has no tag.
    #[test]
    fn the_links_of_each_case() {
        for case in CASES {
            compare(case, &["links"]);
        }
        assert_eq!(
            notices_address("0.2.0-dev"),
            "https://github.com/elalonde/sundog/blob/0.2/THIRD-PARTY.md"
        );
        assert_eq!(
            notices_address("1.10.3"),
            "https://github.com/elalonde/sundog/blob/v1.10.3/THIRD-PARTY.md"
        );
    }

    // The third line of the product's LICENSE, its holder line, is the
    // copyright line that every expected About page shows, with the name
    // Sundog as a person reads it. Reading the file itself catches a
    // licence edited without the page, or the page without the licence.
    #[test]
    fn the_licence_holder_line_is_the_copyright_fact_of_each_case() {
        let licence = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/LICENSE"))
            .expect("cannot read LICENSE");
        let holder = licence.lines().nth(2);
        assert_eq!(holder, Some("Copyright (c) 2026 the Sundog authors"));
        assert_eq!(holder, Some(COPYRIGHT));
        for case in CASES {
            let facts = expected(case)["view"]["facts"].clone();
            let copyright = facts
                .as_array()
                .unwrap()
                .iter()
                .find(|fact| fact[0] == "Copyright")
                .and_then(|fact| fact[1].as_str().map(str::to_owned));
            assert_eq!(copyright.as_deref(), holder, "{case}");
        }
    }

    // Each case gives the copied text of its expected file byte for byte,
    // one line feed after each line, with no host, coordinates or place.
    #[test]
    fn the_copied_details_of_each_case() {
        for case in CASES {
            let got = view_of(case).copy;
            assert_eq!(
                got,
                expected(case)["view"]["copy"].as_str().unwrap(),
                "{case}"
            );
            assert!(got.ends_with('\n'));
            assert!(!got.contains("api."), "{case}");
            assert!(!got.contains(" · "), "{case}");
        }
    }
}
