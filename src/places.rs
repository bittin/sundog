//! The user's list of places ("My places") and what each action on it
//! does, worked out without the toolkit or the disk.
//!
//! The list is kept in the key `places`, and the current place stays in
//! `latitude`, `longitude` and `place_name`, which the rest of the applet
//! and an older version read. Two places are the same place when their
//! place texts are equal: the coordinates as requests send them, rounded
//! to 2 decimals, such as `39.74,-104.99`. The list never holds the same
//! place twice, so that a place is never listed twice and choosing it
//! always means one entry.

use serde::Serialize;

use crate::config::{CurrentWrite, KeyWrite, PlaceEntry, PlacesWrite, Settings};
use crate::provider::{self, Area};

/// The most places the list holds; a longer list would not fit the page.
pub const MOST_PLACES: usize = 10;

/// The message of a place that cannot be added because the list is full.
pub const FULL: &str = "My places holds 10 places: remove one to add another";

/// The line shown in place of the rows when the list is empty.
pub const EMPTY: &str = "No places yet: search for one or type its coordinates";

/// The second line of a place that has no name.
pub const TYPED: &str = "Typed coordinates";

/// The end of the second line of the current place.
pub const CURRENT: &str = " \u{b7} current place";

/// The place text of an entry, or none for one off the globe.
fn text_of(entry: &PlaceEntry) -> Option<String> {
    entry.place().map(|p| p.text)
}

/// The place text of the current place, when one is set.
fn current_text(settings: &Settings) -> Option<String> {
    settings.place().map(|p| p.text)
}

/// The list as the page shows it and as the next action writes it back:
/// the entries of the file in order, leaving out one off the globe and
/// one whose place text an earlier entry has; then the current place first
/// when no entry has its place text, with the name it was chosen with, so
/// that the place of a config from before the list is in it; then no more
/// than the first `MOST_PLACES`.
pub fn my_places(settings: &Settings) -> Vec<PlaceEntry> {
    let mut list: Vec<PlaceEntry> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for entry in &settings.places {
        if let Some(text) = text_of(entry)
            && !texts.contains(&text)
        {
            texts.push(text);
            list.push(entry.clone());
        }
    }
    if let (Some(text), Some((latitude, longitude))) =
        (current_text(settings), settings.coordinates())
        && !texts.contains(&text)
    {
        list.insert(
            0,
            PlaceEntry {
                name: settings.place_name.clone(),
                latitude,
                longitude,
                ..PlaceEntry::default()
            },
        );
    }
    list.truncate(MOST_PLACES);
    list
}

/// One row of the list as it is drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    /// The name, or with no name the coordinates, `32.78, -96.80`.
    pub title: String,
    /// The coordinates for a place with a name, else `Typed coordinates`;
    /// the current place's ends with ` · current place`.
    pub subtitle: String,
    /// Whether this is the current place, which the row marks.
    pub current: bool,
}

/// The rows of the list, with the current place marked. With no place
/// set no row is marked.
pub fn rows(list: &[PlaceEntry], settings: &Settings) -> Vec<Row> {
    let current = current_text(settings);
    list.iter()
        .map(|entry| {
            let text = text_of(entry).unwrap_or_default();
            let written = text.replacen(',', ", ", 1);
            let is_current = current.as_ref() == Some(&text);
            let (title, second) = match &entry.name {
                Some(name) => (name.clone(), written),
                None => (written, TYPED.to_owned()),
            };
            Row {
                title,
                subtitle: if is_current {
                    format!("{second}{CURRENT}")
                } else {
                    second
                },
                current: is_current,
            }
        })
        .collect()
}

/// An action on the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Add a place, from a result of the search with its label as its name
    /// or from typed coordinates with no name.
    Add(PlaceEntry),
    /// Make the entry at this index of the list current.
    Choose(usize),
    /// Remove the entry at this index of the list.
    Remove(usize),
    /// A forecast for the current place came with the name of a place
    /// nearby.
    Nearby(String),
    /// Give the entry at this index of the list this source: the identity
    /// text of a provider, or none for the default.
    // Only the tests choose a source until the page has its controls.
    #[cfg_attr(not(test), allow(dead_code))]
    SetSource(usize, Option<&'static str>),
    /// Make this the source that added places start at.
    #[cfg_attr(not(test), allow(dead_code))]
    SetNewPlaceSource(Option<&'static str>),
    /// The area check of the place with this place text answered.
    Area(String, Area),
}

/// What an action does.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// It changes these keys, which are written together.
    Write(PlacesWrite),
    /// It changes this one key alone.
    Key(KeyWrite),
    /// It changes no key, so nothing is written.
    Nothing,
    /// A place could not be added since the list is full; the page shows
    /// `FULL`.
    Full,
}

/// What `action` does to the settings as they are.
pub fn act(settings: &Settings, action: Action) -> Outcome {
    let mut list = my_places(settings);
    match action {
        Action::Add(entry) => {
            let text = text_of(&entry);
            if let Some(listed) = list.iter().find(|e| text_of(e) == text) {
                // A place already listed is made current with its own
                // name, and never listed a second time.
                return make_current(settings, listed);
            }
            if list.len() >= MOST_PLACES {
                return Outcome::Full;
            }
            // A new place starts at the source the user chose for new
            // places, with its area not known, so that the next round asks
            // it.
            let entry = PlaceEntry {
                source: settings.new_place_source.clone(),
                area: Area::Unknown,
                ..entry
            };
            list.push(entry.clone());
            Outcome::Write(PlacesWrite {
                places: Some(list),
                current: CurrentWrite::Set(entry),
            })
        }
        Action::Choose(index) => match list.get(index) {
            Some(entry) => make_current(settings, entry),
            None => Outcome::Nothing,
        },
        Action::Remove(index) => {
            if index >= list.len() {
                return Outcome::Nothing;
            }
            let removed = list.remove(index);
            // Removing the current place leaves the first place that
            // remains current, or no place at all when none remains, so
            // that the forecast never stays on a place that is not listed.
            let current = if text_of(&removed) == current_text(settings) {
                match list.first() {
                    Some(first) => CurrentWrite::Set(first.clone()),
                    None => CurrentWrite::Cleared,
                }
            } else {
                CurrentWrite::Kept
            };
            Outcome::Write(PlacesWrite {
                places: Some(list),
                current,
            })
        }
        Action::Nearby(name) => {
            let current = current_text(settings);
            match list
                .iter_mut()
                .find(|e| current.is_some() && text_of(e) == current)
            {
                // Only a place with no name takes the nearby name; the
                // name of the current place stays `None` until the row is
                // next chosen, as the place was typed.
                Some(entry) if entry.name.is_none() => {
                    entry.name = Some(name);
                    Outcome::Write(PlacesWrite {
                        places: Some(list),
                        current: CurrentWrite::Kept,
                    })
                }
                _ => Outcome::Nothing,
            }
        }
        Action::SetSource(index, source) => {
            let Some(entry) = list.get_mut(index) else {
                return Outcome::Nothing;
            };
            // The source that has no forecast outside its area cannot be
            // chosen for a place known to be outside it, and choosing the
            // source a place already has writes nothing.
            let refused = source.is_some_and(|s| !provider::allowed(s, entry.area));
            if refused || entry.source.as_deref() == source {
                return Outcome::Nothing;
            }
            entry.source = source.map(str::to_owned);
            Outcome::Write(PlacesWrite {
                places: Some(list),
                current: CurrentWrite::Kept,
            })
        }
        Action::SetNewPlaceSource(source) => {
            if settings.new_place_source.as_deref() == source {
                Outcome::Nothing
            } else {
                Outcome::Key(KeyWrite::NewPlaceSource(source))
            }
        }
        Action::Area(text, area) => {
            let Some(entry) = list.iter_mut().find(|e| text_of(e).as_ref() == Some(&text)) else {
                // The place left the list while its check ran.
                return Outcome::Nothing;
            };
            if area == Area::Unknown || entry.area == area {
                return Outcome::Nothing;
            }
            entry.area = area;
            // A place outside the area cannot keep the source that has no
            // forecast there; it goes back to the default, which gives it
            // the provider of its area.
            if entry
                .source
                .as_deref()
                .is_some_and(|s| !provider::allowed(s, area))
            {
                entry.source = None;
            }
            Outcome::Write(PlacesWrite {
                places: Some(list),
                current: CurrentWrite::Kept,
            })
        }
    }
}

/// The entry of the shown list that is the current place, when a place
/// is set.
pub fn current_entry(settings: &Settings) -> Option<PlaceEntry> {
    let current = current_text(settings)?;
    my_places(settings)
        .into_iter()
        .find(|e| text_of(e).as_ref() == Some(&current))
}

/// The identity of the provider of the current place, or none with no
/// place or while the default waits for the area.
#[cfg_attr(not(test), allow(dead_code))]
pub fn provider(settings: &Settings) -> Option<&'static str> {
    current_entry(settings)?.provider()
}

/// The place texts of the places whose area the next round asks, in the
/// order it asks them: the current place first, then the others in the
/// order of the list.
pub fn area_asks(settings: &Settings) -> Vec<String> {
    let current = current_text(settings);
    let unknown: Vec<String> = my_places(settings)
        .iter()
        .filter(|e| e.area == Area::Unknown)
        .filter_map(text_of)
        .collect();
    let (first, others): (Vec<String>, Vec<String>) = unknown
        .into_iter()
        .partition(|text| Some(text) == current.as_ref());
    first.into_iter().chain(others).collect()
}

/// Whether the list shows the current place only because the file does
/// not hold it, so that the list on screen and the file differ.
fn current_put_first(settings: &Settings) -> bool {
    current_text(settings).is_some_and(|current| {
        !settings
            .places
            .iter()
            .any(|entry| text_of(entry).as_ref() == Some(&current))
    })
}

/// Makes `entry` the current place: its coordinates and its name are
/// written together, unless the current place already has exactly those.
/// When the current place is on the list only because the file lacks it,
/// the list is written too, as shown; else choosing another row would drop
/// the place that was current from the list though nobody removed it.
fn make_current(settings: &Settings, entry: &PlaceEntry) -> Outcome {
    let same = settings.latitude == Some(entry.latitude)
        && settings.longitude == Some(entry.longitude)
        && settings.place_name == entry.name;
    if same {
        return Outcome::Nothing;
    }
    Outcome::Write(PlacesWrite {
        places: current_put_first(settings).then(|| my_places(settings)),
        current: CurrentWrite::Set(entry.clone()),
    })
}
