//! The alerts of the current place, as one state machine.
//!
//! The refresh keeps what there is to show of the alerts: whether there is
//! a place, whether that place gets alerts from some provider, and the
//! alert list, the alert error and the wait that error asked for. Held as
//! separate fields, the panel and the popup could each decide on their own
//! whether a place gets no alerts, and a list could outlive the place or
//! the provider it came from. One state type holds them together instead,
//! and one transition function is the only way the state changes.
//!
//! Beside the state the refresh keeps a number that every change of place,
//! of the alert provider, and to no place raises. Each job carries the
//! number from its start, and an answer that comes back with another
//! number belongs to an earlier place or provider and changes nothing.
//! Which alerts are active is no state: the views work it out from the
//! list and the clock each time they are drawn.

use crate::provider::ProviderError;
use crate::provider::alerts::AlertList;
use std::time::Duration;

/// What a place without alerts shows instead: the sentences that say its
/// forecast provider has none, for the popup, and the shorter line that
/// ends the panel's tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
    pub statement: String,
    pub tooltip_line: String,
}

/// What there is to show of the alerts of the current place.
///
/// The type parameters let the views hold the same state by reference, as
/// the refresh lends it to them, with the same variants and so the same
/// meaning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlaceAlerts<L = AlertList, E = ProviderError, U = Unsupported> {
    /// No place: the settings are not read yet, or give none.
    NoPlace,
    /// A place with no forecast provider yet, since its area is not known;
    /// whether it gets alerts is not known either.
    NoAlertProvider,
    /// A place whose forecast provider gives no alerts and that gets none
    /// from another provider.
    NotSupported(U),
    /// A place with an alert provider, and no alert list and no alert
    /// error yet.
    NotAsked,
    /// The alert list of the last alert answer that read, and no error.
    Listed(L),
    /// The last alert request failed. The list held before it stays, so
    /// that a failed request never reads as "there are no alerts". The
    /// wait is the boot time before which no alert request is made.
    Failed(Option<L>, E, Option<Duration>),
}

/// Where the alerts of a place come from, as the settings and the area of
/// the place give it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlertsFrom {
    /// The place gets alerts from the provider with this index.
    Provider(usize),
    /// The place has a forecast provider that gives no alerts, and no
    /// other provider lends it any.
    NotSupported(Unsupported),
    /// The place has no forecast provider yet, or the one provider of
    /// every place gives no alerts and there is nothing to say about it.
    NoForecast,
}

/// What the state of the alerts hears. An answer carries the number that
/// its job took at its start.
#[derive(Clone, Debug, PartialEq)]
pub enum AlertEvent {
    /// The settings give no place, or the user restored the defaults,
    /// which have none.
    NoPlace,
    /// The place, or its forecast provider, changed; or the first
    /// reading of the settings gave a place.
    PlaceChanged(AlertsFrom),
    /// Where the alerts come from changed while the place and its forecast
    /// provider stayed: the switch that lends US alerts to other forecast
    /// sources, when `switch` is set, or else an answer of the area.
    ProviderChanged { to: AlertsFrom, switch: bool },
    /// The settings were read and the place, its forecast provider and its
    /// alert provider stayed.
    SettingsSame,
    /// The read of the cache files at start ended with the alert list of
    /// the file, if any. `area` is where the alerts come from once the
    /// area that the read found is applied, when it found one that changes
    /// it.
    LoadDone {
        number: u64,
        list: Option<AlertList>,
        area: Option<AlertsFrom>,
    },
    /// An alert request ended with a list that reads.
    Answer { number: u64, list: AlertList },
    /// An alert request failed, with the boot time its wait ends at.
    Error {
        number: u64,
        error: ProviderError,
        wait: Option<Duration>,
    },
}

/// What the refresh must do after a step, besides holding the new state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertEffect {
    /// A new list is held: the set of viewed alerts drops the IDs of the
    /// place that the list no longer holds.
    Listed,
    /// The alert provider changed: an alert request in flight is flagged
    /// abandoned, so that it writes nothing. With `ask`, the switch gave
    /// the place alerts, and a round asks them at once.
    ProviderChanged { ask: bool },
}

impl<L, E, U> Default for PlaceAlerts<L, E, U> {
    fn default() -> Self {
        PlaceAlerts::NoPlace
    }
}

impl PlaceAlerts {
    /// The state that a place with alerts from `from` starts in.
    fn fresh(from: AlertsFrom) -> PlaceAlerts {
        match from {
            AlertsFrom::Provider(_) => PlaceAlerts::NotAsked,
            AlertsFrom::NotSupported(unsupported) => PlaceAlerts::NotSupported(unsupported),
            AlertsFrom::NoForecast => PlaceAlerts::NoAlertProvider,
        }
    }

    /// The next state after `event`, and what the refresh must do then.
    /// `number` is the current number, which a change of place, of the
    /// alert provider or to no place raises.
    ///
    /// Every such change drops the list, the error and the wait, which
    /// belonged to the old place or provider. An answer with another
    /// number changes nothing. An alert error never drops the list, and
    /// only an answer that reads ends the wait.
    pub fn step(self, event: AlertEvent, number: &mut u64) -> (PlaceAlerts, Option<AlertEffect>) {
        use AlertEvent as E;
        use PlaceAlerts::*;
        let current = *number;
        match (self, event) {
            (_, E::NoPlace) => {
                *number += 1;
                (NoPlace, None)
            }
            (_, E::PlaceChanged(from)) => {
                *number += 1;
                (PlaceAlerts::fresh(from), None)
            }
            // With no place there is no alert provider to change.
            (NoPlace, E::ProviderChanged { .. }) => (NoPlace, None),
            (_, E::ProviderChanged { to, switch }) => {
                *number += 1;
                let next = PlaceAlerts::fresh(to);
                let ask = switch && next == NotAsked;
                (next, Some(AlertEffect::ProviderChanged { ask }))
            }
            (state, E::SettingsSame) => (state, None),
            // An answer of an earlier place or provider, or of a load that
            // started before a change, is neither held nor shown.
            (
                state,
                E::LoadDone { number: n, .. }
                | E::Answer { number: n, .. }
                | E::Error { number: n, .. },
            ) if n != current => (state, None),
            // The number is checked before the area that the load found
            // is applied: applied first, it would raise the number and the
            // list of the new alert provider would be dropped.
            (
                NoAlertProvider,
                E::LoadDone {
                    list,
                    area: Some(to @ (AlertsFrom::Provider(_) | AlertsFrom::NotSupported(_))),
                    ..
                },
            ) => {
                *number += 1;
                match (PlaceAlerts::fresh(to), list) {
                    (NotAsked, Some(list)) => (Listed(list), Some(AlertEffect::Listed)),
                    (next, _) => (next, None),
                }
            }
            (
                NotAsked,
                E::LoadDone {
                    list: Some(list), ..
                },
            ) => (Listed(list), Some(AlertEffect::Listed)),
            // No alert file is read for a place without alerts, and the
            // read of the files ends before any alert request.
            (state, E::LoadDone { .. }) => (state, None),
            (NotAsked | Listed(_) | Failed(..), E::Answer { list, .. }) => {
                (Listed(list), Some(AlertEffect::Listed))
            }
            (NotAsked, E::Error { error, wait, .. }) => (Failed(None, error, wait), None),
            (Listed(list), E::Error { error, wait, .. }) => (Failed(Some(list), error, wait), None),
            (Failed(list, ..), E::Error { error, wait, .. }) => (Failed(list, error, wait), None),
            // No alert request is made for a place without alerts.
            (
                state @ (NoPlace | NoAlertProvider | NotSupported(_)),
                E::Answer { .. } | E::Error { .. },
            ) => (state, None),
        }
    }

    /// The state lent to the views, which read it without taking it.
    pub fn as_ref(&self) -> PlaceAlerts<&AlertList, &ProviderError, &Unsupported> {
        match self {
            PlaceAlerts::NoPlace => PlaceAlerts::NoPlace,
            PlaceAlerts::NoAlertProvider => PlaceAlerts::NoAlertProvider,
            PlaceAlerts::NotSupported(unsupported) => PlaceAlerts::NotSupported(unsupported),
            PlaceAlerts::NotAsked => PlaceAlerts::NotAsked,
            PlaceAlerts::Listed(list) => PlaceAlerts::Listed(list),
            PlaceAlerts::Failed(list, error, wait) => {
                PlaceAlerts::Failed(list.as_ref(), error, *wait)
            }
        }
    }

    /// The boot time before which no alert request is made, when an alert
    /// error asked for a wait.
    pub fn wait(&self) -> Option<Duration> {
        match self {
            PlaceAlerts::Failed(_, _, wait) => *wait,
            _ => None,
        }
    }
}

impl<L, E, U> PlaceAlerts<L, E, U> {
    /// The alert list, active alerts or not, when one has read.
    pub fn list(&self) -> Option<&L> {
        match self {
            PlaceAlerts::Listed(list) | PlaceAlerts::Failed(Some(list), ..) => Some(list),
            _ => None,
        }
    }

    /// The error of the last alert request, when it failed.
    pub fn error(&self) -> Option<&E> {
        match self {
            PlaceAlerts::Failed(_, error, _) => Some(error),
            _ => None,
        }
    }

    /// What the place shows in place of alerts, when it gets none.
    pub fn unsupported(&self) -> Option<&U> {
        match self {
            PlaceAlerts::NotSupported(unsupported) => Some(unsupported),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "alerts_tests.rs"]
mod tests;
