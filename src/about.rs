//! The About page of the popup as plain data, apart from the toolkit: the
//! version and the package of the build, the data sources with what each
//! is doing, the links, and the text that `Copy details` puts on the
//! clipboard.
//!
//! The page never names a service itself. Each forecast provider and the
//! place search describe themselves with a `Source`, and the provider layer
//! says which provider serves which place, so that a change of service
//! changes no line here.

use serde::Serialize;

use crate::config::PlaceEntry;
use crate::geocoder::{self, SearchError};
use crate::popup::age_words;
use crate::provider::{self, ProviderError, Providers};
use crate::time::Time;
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

/// How a data source describes itself on the About page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// The title of the source's row, which says what the source gives.
    pub title: &'static str,
    /// The name of the service as the card shows it, with its address or
    /// a note in brackets when it has one.
    pub name: &'static str,
    /// The name of the service as the copied details give it, with no
    /// host, since the copied text holds none.
    pub copied_name: &'static str,
    /// The credit line that the service asks for.
    pub attribution: &'static str,
    /// The parts of the credit line that are links, each as its text in
    /// the line and its address.
    pub links: &'static [(&'static str, &'static str)],
}

/// The source that the test providers give, a service that does not
/// exist.
#[cfg(test)]
pub const TEST_SOURCE: Source = Source {
    title: "Forecast",
    name: "Test forecast (forecast.invalid)",
    copied_name: "Test forecast",
    attribution: "Data made up for the tests.",
    links: &[],
};

/// What one forecast provider did in this run, kept in memory only: which
/// of its newest forecast round and its newest alert request failed, with
/// their errors, and when it last answered, of any kind and for any place.
/// The two results are kept apart, so that an answer of one kind never
/// hides the failure of the other. The time is none until the provider
/// first answers in this run. Only `step` changes the state, and only
/// `line` reads it for the page.
#[derive(Clone, Debug, PartialEq)]
pub enum SourceState {
    /// Neither the newest round nor the newest alert request failed, or
    /// none has ended yet.
    Fine(Option<Time>),
    /// The newest forecast round failed; the newest alert request did not.
    ForecastFailed(ProviderError, Option<Time>),
    /// The newest alert request failed; the newest forecast round did not.
    AlertsFailed(ProviderError, Option<Time>),
    /// Both failed: the forecast error, then the alert error.
    BothFailed(ProviderError, ProviderError, Option<Time>),
}

impl Default for SourceState {
    fn default() -> Self {
        SourceState::Fine(None)
    }
}

/// What ends for a provider and changes its state. The time of an answer
/// is none when it came from the copies that an earlier run kept, which
/// are no answer of this run.
#[derive(Clone, Debug, PartialEq)]
pub enum RunEvent {
    /// A forecast round of the provider ended with a model.
    RoundAnswered(Option<Time>),
    /// A forecast round of the provider failed, also by the failed area
    /// check that its own forecast asks.
    RoundFailed(ProviderError),
    /// An alert request of the provider for the current place ended with
    /// a list.
    AlertsAnswered(Option<Time>),
    /// That request failed.
    AlertsFailed(ProviderError),
    /// The provider was the forecast provider of a listed place and now
    /// is that of none: a change of the list or of a place's source, an
    /// answer of an area, or a restore of the defaults. The error of its
    /// last round no longer tells of a forecast it makes, so it is dropped,
    /// and a provider that gives only alerts shows what those do.
    ForecastUseEnded,
}

/// Which row of the card of data sources reads a provider's state.
pub(crate) enum RowOf<'a> {
    /// The row of a provider in use, after the words that name its places.
    InUse(&'a str),
    /// The one forecast row when no provider is in use but places are
    /// listed, all waiting for their area.
    Waiting,
    /// The one forecast row with no place set.
    NoPlace,
}

impl SourceState {
    /// The time of the provider's newest answer of this run.
    pub fn answered_at(&self) -> Option<Time> {
        match self {
            SourceState::Fine(at)
            | SourceState::ForecastFailed(_, at)
            | SourceState::AlertsFailed(_, at)
            | SourceState::BothFailed(_, _, at) => *at,
        }
    }

    /// The state after `event`. An event of the forecast keeps the result
    /// of the alerts and the other way round. A failure keeps the time,
    /// and an answer keeps the later of the two times, so that an answer
    /// read again from the cache, which carries its first arrival, never
    /// moves the time back.
    pub fn step(self, event: RunEvent) -> SourceState {
        use SourceState::{AlertsFailed, BothFailed, Fine, ForecastFailed};
        // Option orders none before any time, so the maximum is the later
        // time, or the one there is.
        let later = |at: Option<Time>, new: Option<Time>| at.max(new);
        match (self, event) {
            (Fine(at) | ForecastFailed(_, at), RunEvent::RoundAnswered(new)) => {
                Fine(later(at, new))
            }
            (AlertsFailed(alert, at) | BothFailed(_, alert, at), RunEvent::RoundAnswered(new)) => {
                AlertsFailed(alert, later(at, new))
            }
            (Fine(at) | ForecastFailed(_, at), RunEvent::RoundFailed(error)) => {
                ForecastFailed(error, at)
            }
            (AlertsFailed(alert, at) | BothFailed(_, alert, at), RunEvent::RoundFailed(error)) => {
                BothFailed(error, alert, at)
            }
            (Fine(at) | AlertsFailed(_, at), RunEvent::AlertsAnswered(new)) => Fine(later(at, new)),
            (
                ForecastFailed(error, at) | BothFailed(error, _, at),
                RunEvent::AlertsAnswered(new),
            ) => ForecastFailed(error, later(at, new)),
            (Fine(at) | AlertsFailed(_, at), RunEvent::AlertsFailed(alert)) => {
                AlertsFailed(alert, at)
            }
            (
                ForecastFailed(error, at) | BothFailed(error, _, at),
                RunEvent::AlertsFailed(alert),
            ) => BothFailed(error, alert, at),
            // The end of its forecast use keeps the time and the result of
            // the alerts, which still tell of the provider.
            (ForecastFailed(_, at), RunEvent::ForecastUseEnded) => Fine(at),
            (BothFailed(_, alert, at), RunEvent::ForecastUseEnded) => AlertsFailed(alert, at),
            (state @ (Fine(_) | AlertsFailed(..)), RunEvent::ForecastUseEnded) => state,
        }
    }

    /// The state line that `row` shows for this state at `now`. The error
    /// of a failed round wins over that of an alert request, and either
    /// wins over the places, so that the page never says the provider is
    /// in use while it fails. The waiting row tells only of the forecast,
    /// since no place gets alerts before its area is known. With no place
    /// set the row says so whatever the provider did, since no round of
    /// it is for a place the user has.
    pub(crate) fn line(&self, row: RowOf, now: Time) -> State {
        let error = match self {
            SourceState::Fine(_) => None,
            SourceState::ForecastFailed(error, _) | SourceState::BothFailed(error, _, _) => {
                Some(error)
            }
            SourceState::AlertsFailed(alert, _) => match row {
                RowOf::InUse(_) => Some(alert),
                RowOf::Waiting | RowOf::NoPlace => None,
            },
        };
        match (row, error) {
            (RowOf::NoPlace, _) => State::Fixed("Not in use: no place set".to_owned()),
            (_, Some(error)) => State::Error(view::error_message(error)),
            (RowOf::Waiting, None) => State::Fixed("Waiting for the first answer".to_owned()),
            (RowOf::InUse(places), None) => {
                let time = match self.answered_at() {
                    // A clock that moved back gives an answer of just now.
                    Some(at) => format!("last answer {}", age_words(now.seconds_since(at).max(0))),
                    None => "waiting for the first answer".to_owned(),
                };
                State::InUse {
                    places: places.to_owned(),
                    time,
                }
            }
        }
    }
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
    /// The list of places, each with its source and its area.
    pub places: &'a [PlaceEntry],
    /// The source that added places start at; none for the default.
    pub new_place_source: Option<&'a str>,
    /// Whether places inside the area of the provider with alerts get its
    /// alerts with another provider's forecast.
    pub alerts_with_other_sources: bool,
    pub providers: &'a Providers,
    /// What each provider did, in the order of `providers.all()`.
    pub states: &'a [SourceState],
    /// The wall clock, from which the ages of the answers are taken.
    pub now: Time,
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
    /// The parts of the attribution that are links, as text and address.
    pub links: Vec<(&'static str, &'static str)>,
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

/// A state line, and whether it is one of the page's own texts, the line of
/// a provider in use, or the message of an error. The copied details write
/// each differently.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum State {
    Fixed(String),
    /// The places that a provider in use serves, then the time of its
    /// newest answer.
    InUse {
        places: String,
        time: String,
    },
    Error(String),
}

impl State {
    /// The line as the card shows it.
    fn shown(&self) -> String {
        match self {
            State::Fixed(text) | State::Error(text) => text.clone(),
            State::InUse { places, time } => format!("{places} \u{b7} {time}"),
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
            // The copied text holds no place, so it says only that the
            // provider is in use.
            State::InUse { time, .. } => format!("in use, {time}"),
            State::Error(text) => text.clone(),
        }
    }
}

/// The name of a place in a state line: its name up to the first comma,
/// `Denver` for `Denver, CO`, or for a place added by its coordinates the
/// words that the list of places shows under it, so that the page never
/// shows coordinates.
fn place_name(entry: &PlaceEntry) -> String {
    match &entry.name {
        Some(name) => name.split(',').next().unwrap_or(name).to_owned(),
        None => crate::places::TYPED.to_owned(),
    }
}

/// The names of `places`, in the order of the list, joined by commas.
fn names(places: &[&PlaceEntry]) -> String {
    let names: Vec<String> = places.iter().map(|entry| place_name(entry)).collect();
    names.join(", ")
}

/// The state line of the provider at `index` and its row's source, or none
/// when no place has its forecast or its alerts. The provider's state
/// decides between an error and the places; a provider with alerts that
/// gives some places only their alerts says which places get which.
fn provider_state(inputs: &Inputs, index: usize) -> Option<State> {
    let providers = inputs.providers;
    let with_others = inputs.alerts_with_other_sources;
    let forecast: Vec<&PlaceEntry> = inputs
        .places
        .iter()
        .filter(|entry| providers.of(entry.source.as_deref(), entry.area) == Some(index))
        .collect();
    let alerts: Vec<&PlaceEntry> = inputs
        .places
        .iter()
        .filter(|entry| {
            providers.alerts_of(entry.source.as_deref(), entry.area, with_others) == Some(index)
        })
        .collect();
    if forecast.is_empty() && alerts.is_empty() {
        return None;
    }
    // A provider gives a place all that it gives when it gives the place
    // its forecast and, when it has alerts, its alerts as well.
    let has_alerts = providers.all()[index].alerts().is_some();
    let same = |a: &[&PlaceEntry], b: &[&PlaceEntry]| {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| std::ptr::eq(*x, *y))
    };
    let places = if forecast.is_empty() {
        format!("Alerts for {}", names(&alerts))
    } else if !has_alerts || same(&forecast, &alerts) {
        format!("In use for {}", names(&forecast))
    } else {
        format!(
            "Forecast for {} \u{b7} alerts for {}",
            names(&forecast),
            names(&alerts)
        )
    };
    let state = inputs.states.get(index).cloned().unwrap_or_default();
    Some(state.line(RowOf::InUse(&places), inputs.now))
}

/// The one forecast row when no provider is in use, and its state. With
/// no place it is the provider that a new place would ask first, which
/// the source for new places decides. With places that all wait for their
/// area it is the provider that answers the area check, whose failed
/// check of the current place is a failed round of its own.
fn waiting_row(inputs: &Inputs) -> (usize, State) {
    let (index, row) = if inputs.places.is_empty() {
        (
            inputs.providers.asked_first(inputs.new_place_source),
            RowOf::NoPlace,
        )
    } else {
        (inputs.providers.asked_first(None), RowOf::Waiting)
    };
    let state = inputs.states.get(index).cloned().unwrap_or_default();
    (index, state.line(row, inputs.now))
}

/// The line of the copied details that counts the places: the number of
/// places, then the number at each choice of source that has one, in the
/// order of the choices.
fn places_line(places: &[PlaceEntry]) -> String {
    if places.is_empty() {
        return "Places: 0".to_owned();
    }
    let counts: Vec<String> = provider::SOURCE_CHOICES
        .into_iter()
        .filter_map(|choice| {
            let count = places
                .iter()
                .filter(|entry| provider::chosen(entry.source.as_deref()) == choice)
                .count();
            (count > 0).then(|| format!("{} {count}", provider::choice_short_name(choice)))
        })
        .collect();
    format!("Places: {} ({})", places.len(), counts.join(", "))
}

/// The place search's state line: a failed last search wins over the age
/// of an older answer.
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
    // One row for each provider in use, in the order of the providers; with
    // none in use, the one row that tells why.
    let mut rows: Vec<(Source, State)> = (0..inputs.providers.all().len())
        .filter_map(|index| {
            let state = provider_state(inputs, index)?;
            Some((inputs.providers.all()[index].source(), state))
        })
        .collect();
    if rows.is_empty() {
        let (index, state) = waiting_row(inputs);
        rows.push((inputs.providers.all()[index].source(), state));
    }
    rows.push((inputs.search_source, search_state(&inputs.search)));
    let mut copy = format!(
        "{TITLE} {version}\nPackage: {package}\nApp ID: {APP_ID}\n\
         New places use: {new_places}\n{places}\n\
         {switch_label}: {switch}\n",
        version = inputs.version,
        new_places = provider::choice_short_name(provider::chosen(inputs.new_place_source)),
        places = places_line(inputs.places),
        switch_label = provider::ALERTS_WITH_OTHER_SOURCES_COPIED,
        switch = if inputs.alerts_with_other_sources {
            "on"
        } else {
            "off"
        },
    );
    for (source, state) in &rows {
        copy.push_str(&format!(
            "{} ({}): {}\n",
            source.title,
            source.copied_name,
            state.copied()
        ));
    }
    let sources = rows
        .iter()
        .map(|(source, state)| SourceRow {
            title: source.title,
            name: source.name.to_owned(),
            state: state.shown(),
            attribution: source.attribution,
            links: source.links.to_vec(),
            ok: !matches!(state, State::Error(_)),
        })
        .collect();
    AboutView {
        title: TITLE,
        version: format!("Version {}", inputs.version),
        summary: SUMMARY,
        facts: vec![
            ("Package", package.to_owned()),
            ("License", LICENSE.to_owned()),
            ("Copyright", COPYRIGHT.to_owned()),
        ],
        sources,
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

    /// The cases of the expected About pages, every file of their folder.
    /// Several are named after the services, which no file outside the
    /// provider layer may name, so the tests read the names from the
    /// folder and pick a case by what its input holds.
    pub(crate) fn cases() -> Vec<String> {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/expected/about");
        let mut cases: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
            .collect();
        cases.sort();
        assert_eq!(cases.len(), 17, "{cases:?}");
        cases
    }

    /// The moment at which every case is computed.
    pub(crate) const NOW: Time = Time::from_unix(1_764_590_400);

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

    /// The input of a case, as owned values.
    pub(crate) struct Case {
        pub version: String,
        pub package: Option<String>,
        pub places: Vec<PlaceEntry>,
        pub new_place_source: Option<String>,
        pub alerts_with_other_sources: bool,
        /// What each provider of `providers()` did, in its order, with the
        /// newest answer the case's age before `NOW`.
        pub states: Vec<SourceState>,
        pub search: SearchState,
    }

    /// The providers of the applet, over transports that are never asked.
    pub(crate) fn providers() -> Providers {
        Providers::over(
            Box::new(crate::test_provider::Silent),
            Box::new(crate::test_provider::Silent),
        )
    }

    /// A place of an input, written as name, latitude, longitude, source
    /// and area.
    fn place(value: &Value) -> PlaceEntry {
        PlaceEntry {
            name: value[0].as_str().map(str::to_owned),
            latitude: value[1].as_f64().unwrap(),
            longitude: value[2].as_f64().unwrap(),
            source: value[3].as_str().map(str::to_owned),
            area: serde_json::from_value(value[4].clone()).unwrap(),
        }
    }

    /// The input of `case`. The state of each provider is found by the
    /// identity that the provider gives, so that no service is named here.
    pub(crate) fn case(case: &str) -> Case {
        let input = expected(case)["input"].clone();
        let search = &input["search"];
        let states = providers()
            .all()
            .iter()
            .map(|provider| {
                let state = &input["providers"][provider.identity()];
                assert!(state.is_object(), "{case}: {}", provider.identity());
                // The case gives what the provider did; the state comes
                // from the same steps that the refresh takes: its answer
                // first, then the failures, which keep its time.
                let mut events = Vec::new();
                if let Some(age) = state["age_s"].as_i64() {
                    events.push(RunEvent::RoundAnswered(Some(NOW.plus(-age))));
                }
                if let Some(error) = provider_error(&state["error"]) {
                    events.push(RunEvent::RoundFailed(error));
                }
                if let Some(alert) = provider_error(&state["alert_error"]) {
                    events.push(RunEvent::AlertsFailed(alert));
                }
                events
                    .into_iter()
                    .fold(SourceState::default(), SourceState::step)
            })
            .collect();
        Case {
            version: input["version"].as_str().unwrap().to_owned(),
            package: input["package"].as_str().map(str::to_owned),
            places: input["places"]
                .as_array()
                .unwrap()
                .iter()
                .map(place)
                .collect(),
            new_place_source: input["new_place_source"].as_str().map(str::to_owned),
            alerts_with_other_sources: input["alerts_with_other_sources"].as_bool().unwrap(),
            states,
            search: SearchState {
                age_seconds: search["age_s"].as_i64(),
                error: search_error(&search["error"]),
            },
        }
    }

    /// The About page of `case`, with the sources that the applet's own
    /// providers and geocoder describe.
    pub(crate) fn view_of(case: &str) -> AboutView {
        let input = self::case(case);
        let providers = providers();
        about_view(&Inputs {
            version: &input.version,
            package: input.package.as_deref(),
            places: &input.places,
            new_place_source: input.new_place_source.as_deref(),
            alerts_with_other_sources: input.alerts_with_other_sources,
            providers: &providers,
            states: &input.states,
            now: NOW,
            search: input.search,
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
        for case in cases().iter().map(String::as_str) {
            compare(case, &["title", "version", "summary", "facts"]);
        }
    }

    // Each case gives the whole About page of its expected file, written
    // out as plain data: every field of the file with its value, each
    // source row and link among them, and no field that the file does not
    // have. Leaving a field out of the page fails here.
    #[test]
    fn each_about_page_matches_its_expected_page_field_by_field() {
        for case in cases().iter().map(String::as_str) {
            let got = crate::testing::to_json(&view_of(case));
            let expected = expected(case)["view"].clone();
            let mut out = Vec::new();
            crate::testing::differences(&got, &expected, "$", &mut out);
            assert!(out.is_empty(), "{case}: {out:?}");
        }
    }

    // Each case gives the card of data sources of its expected file, with
    // the title, name, credit and links that the providers and the
    // geocoder give: a row for each provider in use with its places and
    // the age of its newest answer, or the one row of no place or of
    // places that wait for their area, and the message of a failed round,
    // alert request or search, which wins over the age of older data.
    // Every state line but an error has the success dot: also waiting for
    // the first answer, no place set, no search yet and a search that
    // found nothing.
    #[test]
    fn the_data_sources_of_each_case() {
        // The error messages of the cases, which alone have no dot.
        let errors = [
            "Unable to reach the weather service",
            "The weather service ",
            "No connection to the place search",
            "The place search ",
        ];
        let mut undotted = 0;
        for case in cases() {
            compare(&case, &["sources"]);
            let wanted = expected(&case)["view"]["sources"].clone();
            for (n, row) in view_of(&case).sources.iter().enumerate() {
                let state = wanted[n]["state"].as_str().unwrap();
                let error = errors.iter().any(|e| state.starts_with(e));
                assert_eq!(row.ok, !error, "{case}: row {n}");
                undotted += usize::from(error);
            }
        }
        // Two cases fail both rows, four fail one forecast row.
        assert_eq!(undotted, 8);
    }

    // Each case gives the links of its expected file. The notices of a
    // release are read at its tag, those of a version in development on
    // the branch of its line, since it has no tag.
    #[test]
    fn the_links_of_each_case() {
        for case in cases().iter().map(String::as_str) {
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
        for case in cases().iter().map(String::as_str) {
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
        for case in cases().iter().map(String::as_str) {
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
