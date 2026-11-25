//! The alert model: the warnings, watches, advisories and statements that a
//! weather service has issued for an area that holds the place.
//!
//! The alerts are a model of their own, apart from the forecast, so that a
//! provider can give one without the other. Every provider maps its alerts
//! into this model, and the rest of the applet reads alerts only from it.
//! This file names no provider: the code that holds, orders and shows
//! alerts must work the same for every service.

use crate::time::Time;
use serde::Serialize;
use std::cmp::Ordering;

/// The alerts of one alert answer, in the order the provider gave them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AlertList {
    /// When the applet received the answer.
    pub fetched_at: Time,
    /// Until when the cache counts that answer as fresh.
    pub fresh_until: Time,
    pub alerts: Vec<Alert>,
}

/// One alert. Every time is an instant in UTC; a value that the service
/// did not give, or gave in a form that does not read, is `None`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Alert {
    /// A text that names the alert within its list.
    pub id: String,
    /// A short name of the alert, such as `Freeze Warning`.
    pub title: String,
    pub level: Level,
    /// When the event that the alert warns of starts.
    pub start: Option<Time>,
    /// When the event ends.
    pub end: Option<Time>,
    /// When the message itself stops being valid. A service sends a new
    /// message before the old one expires, so this is often earlier than
    /// `end`, and it is never shown as the end of the event.
    pub expires: Option<Time>,
    /// When the service sent the alert.
    pub sent: Option<Time>,
    /// A one-line summary.
    pub headline: Option<String>,
    /// What the alert says, one text per paragraph.
    pub description: Vec<String>,
    /// What to do, one text per paragraph.
    pub instruction: Vec<String>,
    /// The areas that the alert covers, as one text.
    pub area: Option<String>,
    /// The name of the office that sent the alert.
    pub sender: Option<String>,
}

/// How serious an alert is: the severity scale of the Common Alerting
/// Protocol, which most alert services publish, so that every provider maps
/// to the same five values. A level compares greater than every level
/// below it, so the highest level of a list is its maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Extreme,
    Severe,
    Moderate,
    Minor,
    /// The service gave no severity, or one outside the scale.
    Unknown,
}

impl Level {
    /// Every level, from the highest to the lowest.
    #[cfg(test)]
    pub const ALL: [Level; 5] = [
        Level::Extreme,
        Level::Severe,
        Level::Moderate,
        Level::Minor,
        Level::Unknown,
    ];

    /// The name of the level, as the expected files write it.
    pub fn name(self) -> &'static str {
        match self {
            Level::Extreme => "extreme",
            Level::Severe => "severe",
            Level::Moderate => "moderate",
            Level::Minor => "minor",
            Level::Unknown => "unknown",
        }
    }

    /// The level of a name, exactly as `name` writes it; any other text is
    /// no level.
    pub fn from_name(name: &str) -> Option<Level> {
        [
            Level::Extreme,
            Level::Severe,
            Level::Moderate,
            Level::Minor,
            Level::Unknown,
        ]
        .into_iter()
        .find(|level| level.name() == name)
    }

    /// The position of the level on the scale; a higher number is more
    /// serious. Written out rather than taken from the order of the
    /// variants, so that reordering the declaration cannot change it.
    fn rank(self) -> u8 {
        match self {
            Level::Extreme => 4,
            Level::Severe => 3,
            Level::Moderate => 2,
            Level::Minor => 1,
            Level::Unknown => 0,
        }
    }
}

impl Ord for Level {
    fn cmp(&self, other: &Level) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl PartialOrd for Level {
    fn partial_cmp(&self, other: &Level) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each level is above every level after it in the list from the
    // highest to the lowest, and below every level before it, so that
    // `unknown` is the lowest and `extreme` the highest.
    #[test]
    fn the_five_levels_compare_from_extreme_down_to_unknown() {
        for (i, high) in Level::ALL.into_iter().enumerate() {
            for (j, low) in Level::ALL.into_iter().enumerate() {
                assert_eq!(high.cmp(&low), j.cmp(&i), "{high:?} against {low:?}");
            }
        }
        assert_eq!(Level::ALL.into_iter().max(), Some(Level::Extreme));
        assert_eq!(Level::ALL.into_iter().min(), Some(Level::Unknown));
    }

    // The five names read back as their levels and are written the same way
    // in the expected files; any other text, the service's own spelling
    // with a capital letter among them, is no level.
    #[test]
    fn only_the_five_names_are_levels() {
        let names: Vec<&str> = Level::ALL.into_iter().map(Level::name).collect();
        assert_eq!(names, ["extreme", "severe", "moderate", "minor", "unknown"]);
        for level in Level::ALL {
            assert_eq!(Level::from_name(level.name()), Some(level));
            assert_eq!(serde_json::to_value(level).unwrap(), level.name());
        }
        for other in ["Extreme", "SEVERE", "catastrophic", "warning", " minor", ""] {
            assert_eq!(Level::from_name(other), None, "{other:?}");
        }
    }
}
