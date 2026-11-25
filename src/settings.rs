//! The settings page of the popup, worked out without the toolkit.
//!
//! The page holds what the user is doing on it: the text of its two
//! fields and the state of the last place search. `SettingsView` is the
//! plain value the page is drawn from, so that the tests can compare its
//! texts without drawing it. The page's state lives only while the popup
//! is open; a closed popup forgets the typed texts, the results and the
//! messages.

use serde::Serialize;

use crate::geocoder::{self, GeoResult, Outcome};
use crate::provider::Place;

/// The section titles of the page, from top to bottom.
pub const SECTIONS: [&str; 3] = ["Place", "Units", "Refresh"];

/// The placeholder of the search field.
pub const SEARCH_PLACEHOLDER: &str = "Search for a town or city";

/// The label of the button that sends a search.
pub const SEARCH: &str = "Search";

/// The label of the button that applies typed coordinates.
pub const USE: &str = "Use";

/// The icon of the button that goes back to the forecast page.
pub const BACK_ICON: &str = "go-previous-symbolic";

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

/// The coordinates field as it is filled from the configured place: the
/// two coordinates as requests send them, `39.74, -104.99`, or empty with
/// no place.
pub fn coordinates_field(place: Option<&Place>) -> String {
    place.map_or_else(String::new, |p| p.text.replacen(',', ", ", 1))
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
    /// The text of the coordinates field.
    pub coordinates_field: String,
    search: Search,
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

    /// Takes the result at `index` of the list, when there is one, and
    /// clears the list, the message and the search field.
    pub fn choose(&mut self, index: usize) -> Option<GeoResult> {
        let Search::Results(results) = &self.search else {
            return None;
        };
        let chosen = results.get(index)?.clone();
        self.search = Search::None;
        self.search_field.clear();
        Some(chosen)
    }
}

/// The settings page as it is drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SettingsView {
    /// The section titles, in order.
    pub sections: Vec<&'static str>,
    /// The current place: the place line of the forecast page and, with a
    /// place set, its coordinates.
    pub place: Vec<String>,
    pub search_field: String,
    /// The message of the last search, when there is one.
    pub search_message: Option<String>,
    /// The results of the last search: the label and the place text of
    /// each, in order.
    pub results: Vec<(String, String)>,
    /// The credit line of the place search.
    pub attribution: &'static str,
    pub coordinates_field: String,
}

/// Everything besides the page's own state that the page shows.
pub struct Inputs<'a> {
    /// The place line, as the forecast page's header shows it.
    pub place_line: String,
    pub place: Option<&'a Place>,
    pub attribution: &'static str,
}

/// The settings page from its state and the applet's.
pub fn settings_view(page: &SettingsPage, inputs: Inputs) -> SettingsView {
    let mut place = vec![inputs.place_line];
    place.extend(inputs.place.map(|p| p.text.clone()));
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
    SettingsView {
        sections: SECTIONS.to_vec(),
        place,
        search_field: page.search_field.clone(),
        search_message,
        results,
        attribution: inputs.attribution,
        coordinates_field: page.coordinates_field.clone(),
    }
}
