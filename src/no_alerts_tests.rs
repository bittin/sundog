//! Tests of the panel for a place that gets alerts from no provider: its
//! forecast provider gives none, and no other provider lends it any. The
//! tooltip of the panel button then ends with the line that says so, and
//! the weather icon never takes the alert badge, so that the panel does
//! not read as that of a place with no active alert, nor as one with an
//! alert.

use crate::config::AlertMark;
use crate::popup::Clock;
use crate::provider::{
    AlertList, AlertSource, Area, Forecast, ProviderError, Providers, SOURCES, sample_alerts_v02,
    sample_model,
};
use crate::refresh::Data;
use crate::test_provider::Silent;
use crate::testing::{data, expected};
use crate::time::Time;
use crate::units::Unit;
use crate::view::{self, Frames, State};
use std::collections::BTreeMap;

/// The provider that has a forecast everywhere and no alerts.
const OTHER: &str = SOURCES[1];

/// The recorded answer of one active alert, a Freeze Warning, and the
/// time of that answer, while the alert is active.
const ONE_ALERT: &str = "alerts/live/dallas-one.json";
const ONE_ALERT_AT: &str = "2026-11-24T20:36:49Z";

fn time_of(text: &str) -> Time {
    let instant: jiff::Timestamp = text.parse().unwrap();
    Time::from_unix(instant.as_second())
}

fn area(text: &str) -> Area {
    match text {
        "Inside" => Area::Inside,
        "Outside" => Area::Outside,
        _ => Area::Unknown,
    }
}

/// What the panel is given in these tests: the forecast and the error of
/// the last round, the alerts held, and a mark that blinks while an alert
/// is not read, so that any badge would show.
fn state<'a>(
    model: Option<&'a Forecast>,
    error: Option<&'a ProviderError>,
    alerts: Option<&'a AlertList>,
    no_place: bool,
) -> State<'a> {
    State {
        data: if no_place {
            Data::NoPlace
        } else {
            Data::of(model, error)
        },
        unit: Unit::Fahrenheit,
        refresh_minutes: 15,
        alerts,
        place: None,
        viewed: None,
        alert_mark: AlertMark::Blink(2),
        clock: Clock::Twelve,
        system_zone: None,
    }
}

/// The line of a place outside the US area whose forecast comes from the
/// provider without alerts, as the providers give it.
fn outside_line() -> String {
    let providers = Providers::over(Box::new(Silent), Box::new(Silent));
    let source = providers.alert_source(Some(OTHER), Area::Outside, true);
    source.tooltip_line.unwrap()
}

// Each expected case of where the alerts come from sets the forecast
// provider of the place (or none), its area, the switch for the alerts of
// other providers and the alert answer, with no forecast. A case whose
// place gets alerts from no provider has a panel with no badge and a
// tooltip that is the forecast part and then the line of the case, which
// the providers give for that place. Every other case has the badge level
// of the case and, last, its alert line or nothing. A case with the
// switch off and its case with the switch on, both of a place without
// alerts, have the same line.
#[test]
fn each_case_of_a_place_without_alerts_ends_its_tooltip_with_the_line() {
    let providers = Providers::over(Box::new(Silent), Box::new(Silent));
    let mut names: Vec<String> = std::fs::read_dir(data("expected/alerts/sources"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 17, "{names:?}");
    let mut lines = BTreeMap::new();
    for name in &names {
        let case = expected(&format!("expected/alerts/sources/{name}"));
        let input = &case["input"];
        let place = input["place"].as_str();
        let source = match place {
            None => AlertSource::default(),
            Some(_) => providers.alert_source(
                input["forecast_provider"].as_str(),
                area(input["area"].as_str().unwrap()),
                input["alerts_with_other_sources"].as_bool().unwrap(),
            ),
        };
        let now = time_of(input["now"].as_str().unwrap());
        let alerts = input["answer"].as_str().map(|file| {
            let fetched = time_of(input["fetched_at"].as_str().unwrap());
            sample_alerts_v02(file, fetched)
        });
        let held = state(None, None, alerts.as_ref(), place.is_none());
        let shown = view::panel_of(&held, source.tooltip_line.as_deref(), now);
        let forecast_part = view::panel_of(&state(None, None, None, place.is_none()), None, now);
        let line = case["panel"]["tooltip_line"].as_str();

        let level = shown.mark.as_ref().map(|m| m.level.name());
        assert_eq!(level, case["panel"]["mark_level"].as_str(), "{name}");
        let without_alerts = !case["alerts"]["unsupported"].is_null();
        assert_eq!(source.tooltip_line.is_some(), without_alerts, "{name}");
        if without_alerts {
            assert_eq!(source.tooltip_line.as_deref(), line, "{name}");
            assert!(shown.mark.is_none(), "{name}");
            assert!(view::mark_at(&held, true, now).is_none(), "{name}");
            lines.insert(name.clone(), line.unwrap().to_owned());
        }
        let mut tooltip = forecast_part.tooltip;
        tooltip.extend(line.map(str::to_owned));
        assert_eq!(shown.tooltip, tooltip, "{name}");
    }
    assert_eq!(lines.len(), 5, "{lines:?}");
    let mut pairs = 0;
    for (name, line) in &lines {
        let on = name
            .strip_suffix("-off.json")
            .and_then(|base| lines.get(&format!("{base}.json")));
        if let Some(on) = on {
            assert_eq!(line, on, "{name}");
            pairs += 1;
        }
    }
    assert_eq!(pairs, 2, "{lines:?}");
}

// A place without alerts whose last round failed for want of a network:
// with no forecast the tooltip gives the message of the failure, and with
// an earlier forecast it gives that forecast and the state of its data. In
// both the line of the place without alerts comes last, after every line
// of the forecast part, which it leaves as it was.
#[test]
fn the_line_comes_last_also_after_a_failed_round() {
    let model = sample_model();
    let error = ProviderError::Network;
    let line = outside_line();
    let now = time_of(ONE_ALERT_AT);
    for model in [None, Some(&model)] {
        let failed = state(model, Some(&error), None, false);
        let plain = view::panel_of(&failed, None, now);
        let shown = view::panel_of(&failed, Some(&line), now);
        if model.is_none() {
            assert!(
                plain.tooltip.contains(&view::NO_NETWORK.to_owned()),
                "{plain:?}"
            );
        }
        let mut tooltip = plain.tooltip.clone();
        tooltip.push(line.clone());
        assert_eq!(shown.tooltip, tooltip);
        assert_eq!((shown.icon, &shown.text), (plain.icon, &plain.text));
        assert!(shown.mark.is_none());
    }
}

// Alerts of an earlier provider still held while the place gets alerts
// from no provider: the icon has no badge and does not blink, and the
// tooltip ends with the line of the place without alerts, not with the
// title of the held alert. The same alerts for a place with an alert
// provider give the blinking badge and the alert's title.
#[test]
fn held_alerts_give_no_badge_to_a_place_without_alerts() {
    let fetched = time_of(ONE_ALERT_AT);
    let alerts = sample_alerts_v02(ONE_ALERT, fetched);
    let model = sample_model();
    let line = outside_line();
    let held = state(Some(&model), None, Some(&alerts), false);

    let with_provider = view::panel_of(&held, None, fetched);
    let mark = with_provider.mark.as_ref().unwrap();
    assert_eq!(mark.frames, Frames::Blink);
    let title = with_provider.tooltip.last().unwrap().clone();
    assert!(view::mark_at(&held, false, fetched).is_some());

    let without = view::panel_of(&held, Some(&line), fetched);
    assert!(without.mark.is_none());
    assert!(view::mark_at(&held, true, fetched).is_none());
    assert_eq!(without.tooltip.last(), Some(&line));
    assert!(!without.tooltip.contains(&title), "{:?}", without.tooltip);
}

// The glyph that the popup names for the mark of a place without alerts
// is built in, byte for byte its file of the test data, and is drawn in
// the colour of the text around it.
#[test]
fn the_glyph_of_the_mark_is_built_in_as_its_file() {
    let name = crate::popup::UNSUPPORTED_GLYPH;
    let bytes = crate::icons::glyphs::bytes(name).expect(name);
    let path = crate::testing::overlay(&format!("icons/glyphs/{name}-symbolic.svg"));
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    let text = std::str::from_utf8(bytes).unwrap();
    assert!(text.contains("stroke=\"currentColor\""), "{text}");
}
