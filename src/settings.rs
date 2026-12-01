//! The settings page of the popup, worked out without the toolkit.
//!
//! The page holds what the user is doing on it: the text of its two
//! fields, the state of the last place search and the message under the
//! coordinates field. `SettingsView` is the plain value the page is drawn
//! from, so that the tests can compare its texts without drawing it. The
//! page's state lives only while the popup is open; a closed popup forgets
//! the typed texts, the results and the messages.

use serde::Serialize;

use crate::config::{AlertMark, ClockSetting, DecimalMarkSetting, PlaceEntry, UnitSetting};
use crate::geocoder::{self, GeoResult, Outcome};
use crate::places::{self, Row};
use crate::popup::{Clock, DecimalMark};
use crate::schedule::bounded_minutes;
use crate::system::System;
use crate::units::Unit;

/// The titles of the groups of the page, from top to bottom: the user's
/// places first, since choosing among them is what the page is used for
/// most, and the settings that are seldom changed last. The way back to
/// the defaults ends the page, where it is not pressed by chance.
pub const GROUPS: [&str; 6] = [
    "My places",
    "Add a place",
    "Units and formats",
    "Refresh",
    "Alerts",
    DEFAULTS,
];

/// The title of the group that puts every setting back to its default.
pub const DEFAULTS: &str = "Defaults";

/// The texts of the row of `Defaults` at rest: its title, the line under
/// it and its button, whose ellipsis says that a question follows.
pub const RESTORE_TITLE: &str = "Restore Defaults";
pub const RESTORE_SUBTITLE: &str = "Reset all Sundog settings to factory values";
pub const RESTORE_ASK: &str = "Restore\u{2026}";

/// The question that the button asks before anything is changed, and its
/// two answers.
pub const RESTORE_QUESTION: &str =
    "Restore every setting and the saved places to their defaults? This cannot be undone.";
pub const CANCEL: &str = "Cancel";
pub const RESTORE: &str = "Restore";

/// The line shown once the defaults are back, and for how long. Four
/// seconds is long enough to read it after a glance away, and short
/// enough that the row is back before the user looks for it again.
pub const RESTORED: &str = "Settings restored to their defaults.";
pub const RESTORED_FOR: std::time::Duration = std::time::Duration::from_secs(4);

/// Which content the row of `Defaults` shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Restore {
    /// The title, the line under it and the button that asks.
    #[default]
    Row,
    /// The question, with `Cancel` and `Restore`. Nothing is written yet.
    Question,
    /// The line that says the defaults are back, with no button.
    Done,
}

/// The row of `Defaults` as it is drawn in its state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RestoreRow {
    pub state: Restore,
    /// The title and the line under it, shown only at rest.
    pub title: Option<&'static str>,
    pub subtitle: Option<&'static str>,
    /// The one text of the question or of the line after it.
    pub text: Option<&'static str>,
    /// The labels of the buttons, from left to right.
    pub buttons: Vec<&'static str>,
}

/// The row of `Defaults` in `state`.
pub fn restore_row(state: Restore) -> RestoreRow {
    let (title, subtitle, text, buttons) = match state {
        Restore::Row => (
            Some(RESTORE_TITLE),
            Some(RESTORE_SUBTITLE),
            None,
            vec![RESTORE_ASK],
        ),
        Restore::Question => (None, None, Some(RESTORE_QUESTION), vec![CANCEL, RESTORE]),
        Restore::Done => (None, None, Some(RESTORED), Vec::new()),
    };
    RestoreRow {
        state,
        title,
        subtitle,
        text,
        buttons,
    }
}

/// The line under the items that can follow the system.
pub const FOLLOWS_SYSTEM: &str = "Each follows COSMIC Settings until you choose a value.";

/// The placeholder of the search field.
pub const SEARCH_PLACEHOLDER: &str = "Search for a town or city";

/// The label of the button that sends a search.
pub const SEARCH: &str = "Search";

/// The label of the button that adds typed coordinates to the places.
pub const ADD: &str = "Add";

/// The message of a search text too short to send.
pub const TOO_SHORT: &str = "Type at least 2 letters";

/// The fewest characters a search may have. A single letter matches too
/// many places to be of use, and the service answers it with none.
const SHORTEST_SEARCH: usize = 2;

/// The text that a search sends for what was typed: without the spaces,
/// tabs and no-break spaces at either end. A text shorter than two
/// characters is not sent, and gives the message to show instead.
pub fn search_text(typed: &str) -> Result<String, &'static str> {
    let text = typed.trim_matches([' ', '\t', '\u{a0}']);
    if text.chars().count() < SHORTEST_SEARCH {
        return Err(TOO_SHORT);
    }
    Ok(text.to_owned())
}

/// The placeholder of the coordinates field.
pub const COORDINATES_PLACEHOLDER: &str = "Latitude, longitude";

/// The message of typed coordinates in neither of the two forms.
pub const COORDINATES_FORM: &str = "Write the place as 39.74, -104.99 or as 39.74°N 104.99°W";

/// The message of coordinates with N, S, E and W whose letters are in the
/// wrong order or name the wrong axis.
pub const HEMISPHERE_ORDER: &str =
    "Write the latitude first, with N or S, then the longitude, with E or W";

/// The message of a latitude off the globe.
pub const LATITUDE_RANGE: &str = "The latitude is a number from -90 to 90";

/// The message of a longitude off the globe.
pub const LONGITUDE_RANGE: &str = "The longitude is a number from -180 to 180";

/// The degree sign, which may follow each number.
const DEGREE: char = '\u{b0}';

/// Whether a character is one of the blanks allowed around the numbers.
fn blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Reads the text of the coordinates field as a latitude and a longitude,
/// or gives the message to show under the field.
///
/// Two forms are read, latitude first in both. In the signed form each
/// number has an optional sign: `39.74, -104.99`, `48.26°, -113.91°`. In
/// the hemisphere form each number is unsigned and followed by a letter,
/// N or S for the latitude and E or W for the longitude, in either case:
/// `48.26°N 113.91°W`, `48.26° N, 113.91° W`; S and W make the value
/// negative. A number is one or more digits with an optional fraction,
/// and may be followed at once by the degree sign. The two halves are
/// separated by a comma or by spaces or tabs, with spaces or tabs allowed
/// around them. A form never mixes a letter and a sign, so that `-48.26N`
/// cannot mean two things.
///
/// Forms that a float parser would take besides these (`1e1`, `.5`,
/// `inf`) are refused, since a person does not type them for a place and
/// they more likely mean a slip. The minus sign U+2212, which pages and
/// word processors put in copied coordinates, counts as `-`. Letters in
/// the wrong order (`113.91W 48.26N`) are refused with their own message
/// rather than swapped, so that the latitude is never taken for the
/// longitude. The range is checked on the values as read, before they are
/// rounded for requests, so that `90.004` is refused rather than taken as
/// 90.
pub fn read_coordinates(typed: &str) -> Result<(f64, f64), &'static str> {
    let text = typed.replace('\u{2212}', "-");
    let text = text.trim_matches(blank);
    let (latitude, longitude) = match signed_pair(text) {
        Some(pair) => pair,
        None => {
            let ((first, first_letter), (second, second_letter)) =
                hemisphere_pair(text).ok_or(COORDINATES_FORM)?;
            let latitude = match first_letter {
                'N' => first,
                'S' => -first,
                _ => return Err(HEMISPHERE_ORDER),
            };
            let longitude = match second_letter {
                'E' => second,
                'W' => -second,
                _ => return Err(HEMISPHERE_ORDER),
            };
            (latitude, longitude)
        }
    };
    if !(-90.0..=90.0).contains(&latitude) {
        return Err(LATITUDE_RANGE);
    }
    if !(-180.0..=180.0).contains(&longitude) {
        return Err(LONGITUDE_RANGE);
    }
    Ok((latitude, longitude))
}

/// The two numbers of a text in the signed form, each as the nearest
/// double, when the whole text has that form.
fn signed_pair(text: &str) -> Option<(f64, f64)> {
    let (first, rest) = leading_number(text, true)?;
    let rest = rest.strip_prefix(DEGREE).unwrap_or(rest);
    let rest = separator(rest)?;
    let (second, rest) = leading_number(rest, true)?;
    let rest = rest.strip_prefix(DEGREE).unwrap_or(rest);
    rest.is_empty()
        .then_some((first.parse().ok()?, second.parse().ok()?))
}

/// The two unsigned numbers of a text in the hemisphere form, each with
/// its letter in capitals, when the whole text has that form, whatever
/// the letters are.
fn hemisphere_pair(text: &str) -> Option<((f64, char), (f64, char))> {
    let (first, rest) = lettered_number(text)?;
    let rest = separator(rest)?;
    let (second, rest) = lettered_number(rest)?;
    rest.is_empty().then_some((first, second))
}

/// Splits off an unsigned number with its optional degree sign, optional
/// blanks and its letter N, S, E or W.
fn lettered_number(text: &str) -> Option<((f64, char), &str)> {
    let (number, rest) = leading_number(text, false)?;
    let rest = rest.strip_prefix(DEGREE).unwrap_or(rest);
    let rest = rest.trim_start_matches(blank);
    let letter = rest.chars().next()?.to_ascii_uppercase();
    if !matches!(letter, 'N' | 'S' | 'E' | 'W') {
        return None;
    }
    Some(((number.parse().ok()?, letter), &rest[1..]))
}

/// Skips the separator at the start of the text: a comma with optional
/// blanks around it, or one or more blanks. Gives the rest, or nothing
/// when the text does not start with a separator.
fn separator(text: &str) -> Option<&str> {
    let spaced = text.trim_start_matches(blank);
    match spaced.strip_prefix(',') {
        Some(after) => Some(after.trim_start_matches(blank)),
        None if spaced.len() < text.len() => Some(spaced),
        None => None,
    }
}

/// Splits off the number at the start of the text: an optional `+` or
/// `-` when `signed`, one or more digits, and optionally `.` with one or
/// more digits. Gives the number's text and the rest, or nothing when the
/// text does not start with such a number.
fn leading_number(text: &str, signed: bool) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    let digits = |from: usize| {
        bytes
            .get(from..)
            .map_or(0, |b| b.iter().take_while(|c| c.is_ascii_digit()).count())
    };
    let mut end = usize::from(signed && matches!(bytes.first(), Some(b'+' | b'-')));
    let whole = digits(end);
    if whole == 0 {
        return None;
    }
    end += whole;
    if bytes.get(end) == Some(&b'.') {
        let fraction = digits(end + 1);
        if fraction == 0 {
            return None;
        }
        end += 1 + fraction;
    }
    Some(text.split_at(end))
}

/// The label of the unit's list.
pub const UNITS_ITEM: &str = "Units";

/// The label of the clock's list.
pub const CLOCK_ITEM: &str = "Clock";

/// The label of the decimal mark's list.
pub const DECIMAL_MARK_ITEM: &str = "Decimal mark";

/// The label of the list of how the panel tells of an active alert.
pub const ALERT_MARK_ITEM: &str = "Alert mark on the panel";

/// The first words of the first entry of a list that can follow the
/// system. The entry goes on to say what the system gives now, so that the
/// user knows what the choice means without looking elsewhere.
pub const SYSTEM_SETTINGS: &str = "System settings";

/// The values of the unit's list, in the order of its entries.
pub const UNIT_SETTINGS: [UnitSetting; 3] = [
    UnitSetting::System,
    UnitSetting::Fahrenheit,
    UnitSetting::Celsius,
];

/// The values of the clock's list, in the order of its entries.
pub const CLOCK_SETTINGS: [ClockSetting; 3] = [
    ClockSetting::System,
    ClockSetting::TwelveHour,
    ClockSetting::TwentyFourHour,
];

/// The values of the decimal mark's list, in the order of its entries.
pub const DECIMAL_MARK_SETTINGS: [DecimalMarkSetting; 3] = [
    DecimalMarkSetting::System,
    DecimalMarkSetting::Point,
    DecimalMarkSetting::Comma,
];

/// The values of the alert mark's list, in the order of its entries.
pub const ALERT_MARKS: [AlertMark; 3] = [AlertMark::SlowBlink, AlertMark::Steady, AlertMark::Off];

/// The words of a set of units.
fn unit_words(unit: Unit) -> &'static str {
    match unit {
        Unit::Fahrenheit => "°F, mph, in",
        Unit::Celsius => "°C, km/h, cm",
    }
}

/// The short words of a clock, for what the system gives.
fn clock_words(clock: Clock) -> &'static str {
    match clock {
        Clock::Twelve => "12-hour",
        Clock::TwentyFour => "24-hour",
    }
}

/// A snow amount written with a decimal mark, as an example of the mark.
fn mark_words(mark: DecimalMark) -> &'static str {
    match mark {
        DecimalMark::Point => "0.6",
        DecimalMark::Comma => "0,6",
    }
}

/// The first entry of a list that follows the system, with what the
/// system gives now.
fn system_entry(words: &str) -> String {
    format!("{SYSTEM_SETTINGS} \u{b7} {words}")
}

/// A drop-down list as it is drawn: its entries in order and the one shown
/// as chosen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub entries: Vec<String>,
    pub shown: usize,
}

/// The entry of `value` among `values`. Every value of a setting has its
/// entry, so the first is only there to give a total function.
fn position<T: PartialEq>(values: &[T], value: &T) -> usize {
    values.iter().position(|v| v == value).unwrap_or(0)
}

/// The unit's list: the system's units first, then the two sets.
pub fn unit_choice(setting: UnitSetting, system: &System) -> Choice {
    Choice {
        entries: vec![
            system_entry(unit_words(system.unit)),
            unit_words(Unit::Fahrenheit).to_owned(),
            unit_words(Unit::Celsius).to_owned(),
        ],
        shown: position(&UNIT_SETTINGS, &setting),
    }
}

/// The clock's list: the panel clock's first, then the two clocks, each
/// with a time of the evening written on it.
pub fn clock_choice(setting: ClockSetting, system: &System) -> Choice {
    Choice {
        entries: vec![
            system_entry(clock_words(system.clock)),
            "12-hour (6:10 PM)".to_owned(),
            "24-hour (18:10)".to_owned(),
        ],
        shown: position(&CLOCK_SETTINGS, &setting),
    }
}

/// The decimal mark's list: the locale's first, then the two marks.
pub fn decimal_mark_choice(setting: DecimalMarkSetting, system: &System) -> Choice {
    Choice {
        entries: vec![
            system_entry(mark_words(system.decimal_mark)),
            mark_words(DecimalMark::Point).to_owned(),
            mark_words(DecimalMark::Comma).to_owned(),
        ],
        shown: position(&DECIMAL_MARK_SETTINGS, &setting),
    }
}

/// The alert mark's list. The system has no such setting, so there is no
/// entry that follows it.
pub fn alert_mark_choice(mark: AlertMark) -> Choice {
    Choice {
        entries: ALERT_MARKS
            .iter()
            .map(|mark| match mark {
                AlertMark::SlowBlink => "Slow blink",
                AlertMark::Steady => "Steady",
                AlertMark::Off => "Off",
            })
            .map(str::to_owned)
            .collect(),
        shown: position(&ALERT_MARKS, &mark),
    }
}

/// The label of the refresh interval's list.
pub const REFRESH_EVERY: &str = "Refresh every";

/// The refresh intervals offered, in minutes. A configured value between
/// them, written by hand, is offered too, so that the list shows it.
pub const REFRESH_CHOICES: [u32; 6] = [5, 10, 15, 30, 60, 120];

/// The interval as the list writes it: whole hours as `1 h`, any other
/// value in minutes, `90 min`.
pub fn minutes_text(minutes: u32) -> String {
    if minutes.is_multiple_of(60) {
        format!("{} h", minutes / 60)
    } else {
        format!("{minutes} min")
    }
}

/// The intervals the list offers for a configured value, in increasing
/// order, and the one shown as chosen: the configured value held to the
/// bounds that the refresh uses, added to the list when it is not one of
/// the usual choices.
pub fn refresh_choices(refresh_minutes: u32) -> (Vec<u32>, u32) {
    let shown = bounded_minutes(refresh_minutes);
    let mut choices = REFRESH_CHOICES.to_vec();
    if !choices.contains(&shown) {
        choices.push(shown);
        choices.sort_unstable();
    }
    (choices, shown)
}

/// The state of the last search.
#[derive(Clone, Debug, Default, PartialEq)]
enum Search {
    /// No search since the popup opened, or the list was used.
    #[default]
    None,
    /// The search with this number runs. Only its answer is shown: the
    /// answer of an earlier search that arrives later is dropped.
    Running(u64),
    /// The search ended with this message and nothing to list.
    Message(String),
    /// The search found these places.
    Results(Vec<GeoResult>),
}

/// The settings page's own state while the popup is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingsPage {
    /// The text of the search field, as typed.
    pub search_field: String,
    /// The text of the coordinates field, as typed. It is never filled
    /// from the settings, so that nothing but the user changes it.
    pub coordinates_field: String,
    /// The message under the coordinates field, until the next action on
    /// the page: why typed coordinates were refused, or why a place could
    /// not be added.
    message: Option<&'static str>,
    search: Search,
    /// What the row of `Defaults` shows.
    pub restore: Restore,
}

impl SettingsPage {
    /// A search of the field's text with the number `id`, which a new
    /// search clears the list and the message of the last one for. Gives
    /// the text to send, or nothing when the text is too short, which
    /// shows its message.
    pub fn begin_search(&mut self, id: u64) -> Option<String> {
        match search_text(&self.search_field) {
            Ok(text) => {
                self.search = Search::Running(id);
                Some(text)
            }
            Err(message) => {
                self.search = Search::Message(message.to_owned());
                None
            }
        }
    }

    /// The answer of search `id` for `text` arrived. It is shown only when
    /// that search is the last one sent and the page has not been reset
    /// since; any other answer is dropped.
    pub fn found(&mut self, id: u64, text: &str, outcome: Outcome) {
        if self.search != Search::Running(id) {
            return;
        }
        self.search = match geocoder::message(text, &outcome) {
            Some(message) => Search::Message(message),
            None => Search::Results(outcome.unwrap_or_default()),
        };
    }

    /// The place of the result at `index` of the list, when there is one,
    /// with the result's label as its name and its coordinates as
    /// received.
    pub fn result(&self, index: usize) -> Option<PlaceEntry> {
        let Search::Results(results) = &self.search else {
            return None;
        };
        results.get(index).map(|r| PlaceEntry {
            name: Some(r.label.clone()),
            latitude: r.latitude,
            longitude: r.longitude,
            ..PlaceEntry::default()
        })
    }

    /// Clears the list, the message of the search and the search field,
    /// once a result has been used.
    pub fn clear_search(&mut self) {
        self.search = Search::None;
        self.search_field.clear();
    }

    /// The place of the text of the coordinates field, with no name, when
    /// it reads; a text that does not read shows its message and gives
    /// nothing.
    pub fn typed_place(&mut self) -> Option<PlaceEntry> {
        match read_coordinates(&self.coordinates_field) {
            Err(message) => {
                self.message = Some(message);
                None
            }
            Ok((latitude, longitude)) => Some(PlaceEntry {
                name: None,
                latitude,
                longitude,
                ..PlaceEntry::default()
            }),
        }
    }

    /// Drops the message under the coordinates field, as the next action
    /// on the page does.
    pub fn clear_message(&mut self) {
        self.message = None;
    }

    /// Shows that the list of places is full under the coordinates field.
    pub fn show_full(&mut self) {
        self.message = Some(places::FULL);
    }

    /// The page is shown again: the coordinates field starts empty, since
    /// it adds a place rather than showing the current one, and with it
    /// goes the message about its earlier text.
    pub fn shown(&mut self) {
        self.coordinates_field.clear();
        self.message = None;
        self.restore = Restore::Row;
    }

    /// The page is left for another: a question left open is dropped
    /// unanswered, and the line after a restore has been seen long enough.
    pub fn left(&mut self) {
        self.restore = Restore::Row;
    }

    /// The settings went back to their defaults: the row says so, and the
    /// message about a full list goes, since the list is now empty. The
    /// typed texts and the results stay, as they are no settings.
    pub fn restored(&mut self) {
        self.restore = Restore::Done;
        self.message = None;
    }

    /// Lists `results` as the answer of the last search, as a test needs
    /// to press a result of its own.
    #[cfg(test)]
    pub fn show_results(&mut self, results: Vec<GeoResult>) {
        self.search = Search::Results(results);
    }
}

/// The settings page as it is drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SettingsView {
    /// The group titles, in order.
    pub groups: Vec<&'static str>,
    /// The rows of My places, in the order of the list, with the current
    /// place marked.
    pub places: Vec<Row>,
    /// The line shown in place of the rows when there are none.
    pub places_note: Option<&'static str>,
    pub search_field: String,
    /// The message of the last search, when there is one.
    pub search_message: Option<String>,
    /// The results of the last search: the label and the place text of
    /// each, in order. The place text is the place as requests send it,
    /// such as `39.74,-104.99`.
    pub results: Vec<(String, String)>,
    /// The credit line of the place search.
    pub attribution: &'static str,
    pub coordinates_field: String,
    /// The message under the coordinates field: why the typed coordinates
    /// were refused, or why a place could not be added.
    pub coordinates_message: Option<&'static str>,
    /// The lists of the unit, the clock and the decimal mark, each with
    /// the configured value shown as chosen.
    pub unit: Choice,
    pub clock: Choice,
    pub decimal_mark: Choice,
    /// The refresh intervals offered, in minutes, in order.
    pub refresh_choices: Vec<u32>,
    /// The interval shown as chosen, in minutes.
    pub refresh_shown: u32,
    /// The list of how the panel tells of an active alert.
    pub alert_mark: Choice,
    /// The row of `Defaults`.
    pub restore: RestoreRow,
}

/// Everything besides the page's own state that the page shows.
pub struct Inputs<'a> {
    pub attribution: &'static str,
    /// The settings as configured, or their defaults before the first
    /// reading.
    pub settings: &'a crate::config::Settings,
    /// What the settings that follow the system take now.
    pub system: &'a System,
}

/// The settings page from its state and the applet's.
pub fn settings_view(page: &SettingsPage, inputs: Inputs) -> SettingsView {
    let rows = places::rows(&places::my_places(inputs.settings), inputs.settings);
    let (search_message, results) = match &page.search {
        Search::None => (None, Vec::new()),
        Search::Running(_) => (Some(geocoder::SEARCHING.to_owned()), Vec::new()),
        Search::Message(message) => (Some(message.clone()), Vec::new()),
        Search::Results(results) => (
            None,
            results
                .iter()
                .map(|r| (r.label.clone(), r.place.clone()))
                .collect(),
        ),
    };
    let settings = inputs.settings;
    let (refresh_choices, refresh_shown) = refresh_choices(settings.refresh_minutes);
    SettingsView {
        groups: GROUPS.to_vec(),
        places_note: rows.is_empty().then_some(places::EMPTY),
        places: rows,
        search_field: page.search_field.clone(),
        search_message,
        results,
        attribution: inputs.attribution,
        coordinates_field: page.coordinates_field.clone(),
        coordinates_message: page.message,
        unit: unit_choice(settings.unit, inputs.system),
        clock: clock_choice(settings.clock, inputs.system),
        decimal_mark: decimal_mark_choice(settings.decimal_mark, inputs.system),
        refresh_choices,
        refresh_shown,
        alert_mark: alert_mark_choice(settings.alert_mark),
        restore: restore_row(page.restore),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Place;
    use crate::testing::read_tsv;
    use std::collections::BTreeMap;

    // The fixed texts of the settings page and of the buttons that move
    // between the two pages are the exact words the page is meant to show.
    // The page and most tests take them from these constants, so a typo in
    // one would pass every other test; here each is compared with its text
    // written out.
    #[test]
    fn the_fixed_texts_of_the_settings_page_are_spelled_out() {
        let texts = [
            (crate::popup::SETTINGS, "Settings"),
            (crate::popup::BACK, "Back"),
            (SEARCH_PLACEHOLDER, "Search for a town or city"),
            (SEARCH, "Search"),
            (crate::geocoder::SEARCHING, "Searching\u{2026}"),
            (TOO_SHORT, "Type at least 2 letters"),
            (COORDINATES_PLACEHOLDER, "Latitude, longitude"),
            (ADD, "Add"),
            (
                COORDINATES_FORM,
                "Write the place as 39.74, -104.99 or as 39.74\u{b0}N 104.99\u{b0}W",
            ),
            (
                HEMISPHERE_ORDER,
                "Write the latitude first, with N or S, then the longitude, with E or W",
            ),
            (
                FOLLOWS_SYSTEM,
                "Each follows COSMIC Settings until you choose a value.",
            ),
            (
                places::FULL,
                "My places holds 10 places: remove one to add another",
            ),
            (
                places::EMPTY,
                "No places yet: search for one or type its coordinates",
            ),
            (places::TYPED, "Typed coordinates"),
            (places::CURRENT, " \u{b7} current place"),
            (LATITUDE_RANGE, "The latitude is a number from -90 to 90"),
            (
                LONGITUDE_RANGE,
                "The longitude is a number from -180 to 180",
            ),
            (REFRESH_EVERY, "Refresh every"),
            (UNITS_ITEM, "Units"),
            (CLOCK_ITEM, "Clock"),
            (DECIMAL_MARK_ITEM, "Decimal mark"),
            (ALERT_MARK_ITEM, "Alert mark on the panel"),
            (SYSTEM_SETTINGS, "System settings"),
            (DEFAULTS, "Defaults"),
            (RESTORE_TITLE, "Restore Defaults"),
            (
                RESTORE_SUBTITLE,
                "Reset all Sundog settings to factory values",
            ),
            (RESTORE_ASK, "Restore\u{2026}"),
            (
                RESTORE_QUESTION,
                "Restore every setting and the saved places to their defaults? \
                 This cannot be undone.",
            ),
            (CANCEL, "Cancel"),
            (RESTORE, "Restore"),
            (RESTORED, "Settings restored to their defaults."),
        ];
        for (constant, written) in texts {
            assert_eq!(constant, written);
        }
    }

    /// The system value of a row of the table of choices, for the setting
    /// of that row; the other two values are those of a system that says
    /// nothing.
    fn system_of(setting: &str, value: &str) -> System {
        let mut system = System::default();
        match (setting, value) {
            ("unit", "fahrenheit") => system.unit = Unit::Fahrenheit,
            ("unit", "celsius") => system.unit = Unit::Celsius,
            ("clock", "12") => system.clock = Clock::Twelve,
            ("clock", "24") => system.clock = Clock::TwentyFour,
            ("decimal_mark", "point") => system.decimal_mark = DecimalMark::Point,
            ("decimal_mark", "comma") => system.decimal_mark = DecimalMark::Comma,
            other => panic!("unknown system value {other:?}"),
        }
        system
    }

    // Each row of the table of choices, for the unit, the clock and the
    // decimal mark: with the key's configured value and the system's value
    // of the row, the list has the row's three entries in order, the first
    // saying what the system gives, the row's entry is shown as chosen,
    // and the value that applies is the row's: the system's for `System`,
    // else the one configured.
    #[test]
    fn each_row_of_the_choices_gives_its_entries_and_its_value() {
        let rows = crate::testing::v02::read_tsv("expected/settings/choices.tsv");
        assert_eq!(rows.len(), 18);
        for row in rows {
            let (key, config) = (row["setting"].as_str(), row["config"].as_str());
            let system = system_of(key, &row["system"]);
            let (choice, applied) = match key {
                "unit" => {
                    let setting: UnitSetting = ron::from_str(config).unwrap();
                    let applied = match setting.applied(&system) {
                        Unit::Fahrenheit => "fahrenheit",
                        Unit::Celsius => "celsius",
                    };
                    (unit_choice(setting, &system), applied)
                }
                "clock" => {
                    let setting: ClockSetting = ron::from_str(config).unwrap();
                    let applied = match setting.applied(&system) {
                        Clock::Twelve => "12",
                        Clock::TwentyFour => "24",
                    };
                    (clock_choice(setting, &system), applied)
                }
                "decimal_mark" => {
                    let setting: DecimalMarkSetting = ron::from_str(config).unwrap();
                    let applied = match setting.applied(&system) {
                        DecimalMark::Point => "point",
                        DecimalMark::Comma => "comma",
                    };
                    (decimal_mark_choice(setting, &system), applied)
                }
                other => panic!("unknown setting {other}"),
            };
            let name = format!("{key} {config} {}", row["system"]);
            assert_eq!(choice.entries.join(" | "), row["entries"], "{name}");
            assert_eq!(choice.shown.to_string(), row["shown"], "{name}");
            assert_eq!(applied, row["applied"], "{name}");
        }
    }

    // The alert mark's list has the three entries in order, with no entry
    // for the system, and shows the entry of the configured value.
    #[test]
    fn the_alert_mark_list_shows_the_configured_value() {
        for (index, mark) in ALERT_MARKS.into_iter().enumerate() {
            let choice = alert_mark_choice(mark);
            assert_eq!(choice.entries, ["Slow blink", "Steady", "Off"]);
            assert_eq!(choice.shown, index);
        }
    }

    /// The rows of the table of typed coordinates of version 0.2.
    fn typed_rows() -> Vec<BTreeMap<String, String>> {
        crate::testing::v02::read_tsv("expected/settings/coordinates.tsv")
    }

    /// Reads the typed text of a row of the table and checks it against
    /// the row: a text that passes gives the row's latitude and longitude,
    /// each as the nearest double, and the place text that requests use;
    /// a text that fails gives the row's message.
    fn check_typed_row(row: &BTreeMap<String, String>) {
        let typed: String = serde_json::from_str(&row["typed"]).unwrap();
        match read_coordinates(&typed) {
            Ok((latitude, longitude)) => {
                assert_eq!(row["result"], "ok", "{typed:?}");
                let expected = |column: &str| row[column].parse::<f64>().unwrap();
                assert_eq!(latitude, expected("latitude"), "{typed:?}");
                assert_eq!(longitude, expected("longitude"), "{typed:?}");
                let place = Place::new(latitude, longitude);
                assert_eq!(place.text, row["place"], "{typed:?}");
            }
            Err(message) => {
                assert_eq!(row["result"], "refused", "{typed:?}");
                assert_eq!(message, row["message"], "{typed:?}");
            }
        }
    }

    // Each typed text of the table of typed coordinates is read as the
    // coordinates field reads it: the signed form, with or without degree
    // signs, and the form with N, S, E and W in either case, with and
    // without blanks and a comma between the halves. Letters in the wrong
    // order or of the wrong axis give their own message instead of being
    // swapped, a sign with a letter is refused, and S and W give negative
    // values.
    #[test]
    fn each_typed_text_reads_as_its_coordinates_or_its_message() {
        let rows = typed_rows();
        assert_eq!(rows.len(), 32);
        for row in &rows {
            check_typed_row(row);
        }
        let swapped = rows
            .iter()
            .find(|r| r["typed"] == r#""113.91W 48.26N""#)
            .unwrap();
        assert_eq!(swapped["message"], HEMISPHERE_ORDER);
    }

    // The rows of the same table whose text is a plain pair of decimals,
    // the form that the field has always read, give the values and the
    // place text, or the message: an exponent is refused, and the
    // latitude's range is checked before the longitude's.
    #[test]
    fn each_plain_pair_of_decimals_reads_as_before() {
        let plain = |typed: &str| {
            !typed
                .chars()
                .any(|c| c == DEGREE || c.is_ascii_alphabetic())
                || typed.contains("e1")
        };
        let rows: Vec<_> = typed_rows()
            .into_iter()
            .filter(|r| plain(&serde_json::from_str::<String>(&r["typed"]).unwrap()))
            .collect();
        assert!(rows.len() >= 6, "{rows:?}");
        assert!(rows.iter().any(|r| r["typed"] == r#""1e1, 2""#));
        for row in &rows {
            check_typed_row(row);
        }
        assert_eq!(read_coordinates("91, 181"), Err(LATITUDE_RANGE));
        assert_eq!(read_coordinates("90, -180"), Ok((90.0, -180.0)));
    }

    // Each configured interval of the table of intervals, including values
    // below and above the bounds and values between the usual choices,
    // gives the table's list of choices in order and the choice shown.
    #[test]
    fn each_configured_interval_gives_its_choices() {
        let rows = read_tsv("expected/settings/intervals.tsv");
        assert!(rows.len() >= 10);
        for row in rows {
            let config: u32 = row["config"].parse().unwrap();
            let (choices, shown) = refresh_choices(config);
            let texts: Vec<String> = choices.iter().map(|m| minutes_text(*m)).collect();
            assert_eq!(texts.join(", "), row["options"], "{config}");
            assert_eq!(shown.to_string(), row["minutes"], "{config}");
            assert_eq!(minutes_text(shown), row["selected"], "{config}");
        }
    }
}
