//! What the tests give the pages to draw, with a plain value in each field,
//! so that a test writes only the fields that it is about.

use crate::popup::{
    AlertCards, CardsEvent, Clock, DecimalMark, Expansions, Inputs, NO_ALERT_SOURCE, listed_ids,
};
use crate::provider::{AlertList, AlertSource, sample_alerts_v02};
use crate::test_provider::silent_providers;
use crate::test_values::{Fields, area};
use crate::testing::data;
use crate::time::Time;
use crate::units::Unit;
use jiff::tz::TimeZone;
use serde_json::Value;

// The plain inputs borrow these for as long as a test keeps them.
static UTC: TimeZone = TimeZone::UTC;
static NEW_CARDS: AlertCards = AlertCards::START;

/// The alert list that the input of an expected page names by its recorded
/// answer, fetched at the time that the input gives, or none when it names
/// no answer.
#[track_caller]
pub fn alerts_of(input: &Value) -> Option<AlertList> {
    let answer = input["answer"].as_str()?;
    Some(sample_alerts_v02(answer, input.time("fetched_at")))
}

/// The file names of the expected cases of where the alerts of a place come
/// from, in order.
pub fn alert_source_cases() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(data("expected/alerts/sources"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Where the alerts of the place in the input of such a case come from, as
/// the providers of the applet give it.
#[track_caller]
pub fn alert_source_of(input: &Value) -> AlertSource {
    if input["place"].is_null() {
        return AlertSource::default();
    }
    silent_providers().alert_source(
        input["forecast_provider"].as_str(),
        area(input.text("area")),
        input.flag("alerts_with_other_sources"),
    )
}

/// The alert cards of a popup that just opened at `now` over the alerts of
/// `place`.
pub fn new_cards(alerts: Option<&AlertList>, place: Option<&str>, now: Time) -> AlertCards {
    let listed = CardsEvent::ListComputed(listed_ids(alerts, place, now));
    AlertCards::START.step(listed).0
}

/// The inputs of the forecast page at `now` for Denver, a place without a
/// name, whose forecast and alerts have not been asked for yet: in
/// Fahrenheit, on the 12-hour clock and in UTC, with every alert card and
/// every day closed.
pub fn page_inputs(now: Time) -> Inputs<'static> {
    Inputs {
        model: None,
        now,
        unit: Unit::Fahrenheit,
        refresh_minutes: 15,
        place_name: None,
        place: Some("39.74,-104.99"),
        error: None,
        zone: &UTC,
        alerts: None,
        alert_error: None,
        cards: &NEW_CARDS,
        clock: Clock::Twelve,
        decimal_mark: DecimalMark::Point,
        coordinates: None,
        expansions: Expansions::default(),
        alert_source: &NO_ALERT_SOURCE,
        forecast_provider: None,
    }
}
