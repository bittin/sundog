//! Tests of the chip that names the level of an alert card, and of the top
//! line of the card that holds it beside the title.

use super::tests::texts_in;
use super::*;
use crate::popup::{DecimalMark, Expansions, Inputs};
use crate::time::Time;
use crate::units::Unit;
use serde_json::Value;
use std::collections::BTreeSet;

/// The chip texts of the five levels, from the most serious down. Each
/// names what the level measures, never the level's word alone.
const CHIP_TEXTS: [&str; 5] = [
    "Severity: Extreme",
    "Severity: Severe",
    "Severity: Moderate",
    "Severity: Minor",
    "Severity: Unknown",
];

/// The width of the content of a card in the popup.
const CARD_WIDTH: f32 = 416.0;

fn at(text: &str) -> Time {
    crate::time::parse_iso(text).unwrap().time
}

/// The expected alert view `name` in its 0.2 form.
fn case(name: &str) -> Value {
    crate::testing::v02::expected(&format!("expected/alerts/view/{name}.json"))
}

/// The alert cards that the forecast page of a view case shows, built from
/// the alert answer of its input at the case's now, with every card shown.
/// The time of the last failed request and the clock do not change the
/// chip, so the cards are built without them.
fn cards_of(input: &Value) -> Vec<AlertCard> {
    let alerts = input["answer"].as_str().map(|file| {
        crate::provider::sample_alerts_v02(file, at(input["fetched_at"].as_str().unwrap()))
    });
    let zone = popup::place_zone(input["time_zone"].as_str(), None);
    popup::forecast_view(&Inputs {
        model: None,
        now: at(input["now"].as_str().unwrap()),
        unit: Unit::Fahrenheit,
        refresh_minutes: 15,
        place_name: None,
        place: input["place"].as_str(),
        error: None,
        zone: &zone,
        alerts: alerts.as_ref(),
        alert_error: None,
        expanded: &BTreeSet::new(),
        all_alerts: true,
        clock: popup::Clock::Twelve,
        decimal_mark: DecimalMark::Point,
        coordinates: None,
        expansions: Expansions::default(),
        alert_source: &popup::NO_ALERT_SOURCE,
        forecast_provider: None,
    })
    .alerts
    .cards
}

// The case with one alert of each level, at its now: the chip text of
// every card is that of the expected case, each of the five levels has its
// own text that starts with `Severity: `, and the chip that the card draws
// shows that whole text at 11 px bold, right after the title.
#[test]
fn the_chip_names_the_severity_of_each_level() {
    let mixed = case("mixed");
    let cards = cards_of(&mixed["input"]);
    let expected = mixed["alerts"]["cards"].as_array().unwrap();
    assert_eq!(cards.len(), expected.len());
    let mut seen = BTreeSet::new();
    for (card, want) in cards.iter().zip(expected) {
        assert_eq!(card.title, want["title"].as_str().unwrap());
        assert_eq!(
            card.level,
            want["level"].as_str().unwrap(),
            "{}",
            card.title
        );
        assert!(CHIP_TEXTS.contains(&card.level), "{}", card.level);
        seen.insert(card.level);

        let drawn = texts_in(alert_card(card), CARD_WIDTH);
        assert_eq!(drawn[0].content, card.title);
        let chip = &drawn[1];
        assert_eq!(chip.content, card.level, "{}", card.title);
        assert_eq!(chip.size, f32::from(CHIP_SIZE));
        assert_eq!(chip.font, cosmic::font::bold());
    }
    assert_eq!(seen, BTreeSet::from(CHIP_TEXTS));
}
