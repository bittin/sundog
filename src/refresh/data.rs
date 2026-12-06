//! The forecast data of the current place, as one state machine.
//!
//! The refresh keeps what there is to show of the forecast: whether the
//! settings have been read, whether they give a place, and the model and
//! the error of the last round. Held as separate fields, those could
//! disagree, and a model could stay while the settings say there is no
//! place, so that the panel says `No place set` while the popup shows a
//! forecast. One state type holds them together instead, and one
//! transition function is the only way the state changes.
//!
//! The place itself, its name and its provider stay in the settings: the
//! state says only whether there is a place, so it holds no copy of the
//! place that could differ from the settings. Whether the data is too old
//! is no state either; the views work it out from the model and the clock
//! each time they are drawn, so the age mark never lags behind the clock.

use crate::provider::{Forecast, ProviderError};

/// What there is to show of the forecast of the current place.
///
/// The two type parameters let the views hold the same state by
/// reference (`Data<&Forecast, &ProviderError>`), as the refresh lends it
/// to them, with the same variants and so the same meaning.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Data<M = Forecast, E = ProviderError> {
    /// The settings have not been read yet: no place is known, and none
    /// is known to be missing either, since it may be in the config that
    /// is still being read.
    #[default]
    NotStarted,
    /// The settings have been read and give no usable place.
    NoPlace,
    /// There is a place, with no model yet and no failed round since the
    /// place came.
    Waiting,
    /// There is a place and no model, and the last round failed with this
    /// error.
    Failed(E),
    /// There is a place and a model. The error is that of the last round
    /// when it failed after the model came; a failed round leaves the
    /// model in place.
    Shown(M, Option<E>),
}

/// What the state of the forecast data hears.
#[derive(Clone, Debug, PartialEq)]
pub enum DataEvent {
    /// The settings were read: the first reading of the config, a change
    /// from the settings page or from the watch of the config. `place` says
    /// whether they give a usable place; `same` whether its place text and
    /// forecast provider are those that the state was holding data for.
    /// `same` means nothing before the first reading or with no place.
    SettingsRead { place: bool, same: bool },
    /// The user restored every setting to its default, which sets no
    /// place.
    Restore,
    /// An answer of the area of the current place changed which provider
    /// gives its forecast, while its place text stayed.
    ProviderChanged,
    /// The read of the cache files at start ended, with the model that the
    /// files made, if any.
    LoadDone(Option<Forecast>),
    /// A round's forecast ended with a model.
    Succeeded(Forecast),
    /// A round's forecast ended with an error.
    Failed(ProviderError),
}

/// What the refresh must do after a step, besides holding the new state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataEffect {
    /// The first reading of the settings gave a place: the cache files are
    /// read, before any request.
    ReadFiles,
    /// The place, or the provider of its forecast, changed: the job in
    /// flight and the schedule start over for the new one, and no cache
    /// file is read.
    PlaceChanged,
    /// The settings no longer give a place: the job in flight is abandoned
    /// and the schedule stops.
    NoPlace,
    /// A restore of the defaults took the place away: as with no place.
    Restore,
}

impl Data {
    /// The next state after `event`, and what the refresh must do then.
    ///
    /// A load or a round can end only for a place, so with no place known
    /// they change nothing; a model or an error never comes without a
    /// place. A change of place, of its provider, no place and a restore
    /// always drop the model and the error, which belonged to the old
    /// place. A failed round never drops a model, and a good one always
    /// clears the error.
    pub fn step(self, event: DataEvent) -> (Data, Option<DataEffect>) {
        use Data::*;
        use DataEvent as E;
        match (self, event) {
            (NotStarted, E::SettingsRead { place: true, .. }) => {
                (Waiting, Some(DataEffect::ReadFiles))
            }
            // The defaults are the settings read, so a later reading with
            // a place is a change of place, which reads no cache file.
            (NotStarted, E::SettingsRead { place: false, .. } | E::Restore) => (NoPlace, None),
            (NoPlace, E::SettingsRead { place: true, .. }) => {
                (Waiting, Some(DataEffect::PlaceChanged))
            }
            (NoPlace, E::SettingsRead { place: false, .. } | E::Restore) => (NoPlace, None),
            // A new name, unit, interval or alert switch changes only what
            // is shown; the model stays.
            (
                state @ (Waiting | Failed(_) | Shown(..)),
                E::SettingsRead {
                    place: true,
                    same: true,
                },
            ) => (state, None),
            (
                Waiting | Failed(_) | Shown(..),
                E::SettingsRead {
                    place: true,
                    same: false,
                }
                | E::ProviderChanged,
            ) => (Waiting, Some(DataEffect::PlaceChanged)),
            (Waiting | Failed(_) | Shown(..), E::SettingsRead { place: false, .. }) => {
                (NoPlace, Some(DataEffect::NoPlace))
            }
            (Waiting | Failed(_) | Shown(..), E::Restore) => (NoPlace, Some(DataEffect::Restore)),
            (Waiting, E::LoadDone(Some(model))) => (Shown(model, None), None),
            (Waiting, E::LoadDone(None)) => (Waiting, None),
            (Waiting | Failed(_) | Shown(..), E::Succeeded(model)) => (Shown(model, None), None),
            (Waiting | Failed(_), E::Failed(error)) => (Failed(error), None),
            (Shown(model, _), E::Failed(error)) => (Shown(model, Some(error)), None),
            // No job runs while no place is known, so an end of one is
            // stale; and the read of the cache files ends before the
            // first round, so it cannot come after a round's result.
            (
                state @ (NotStarted | NoPlace),
                E::LoadDone(_) | E::Succeeded(_) | E::Failed(_) | E::ProviderChanged,
            ) => (state, None),
            (state @ (Failed(_) | Shown(..)), E::LoadDone(_)) => (state, None),
        }
    }

    /// The state lent to the views, which read it without taking it.
    pub fn as_ref(&self) -> Data<&Forecast, &ProviderError> {
        match self {
            Data::NotStarted => Data::NotStarted,
            Data::NoPlace => Data::NoPlace,
            Data::Waiting => Data::Waiting,
            Data::Failed(error) => Data::Failed(error),
            Data::Shown(model, error) => Data::Shown(model, error.as_ref()),
        }
    }
}

impl<M, E> Data<M, E> {
    /// Whether the settings have been read, or restored, at least once.
    pub fn started(&self) -> bool {
        !matches!(self, Data::NotStarted)
    }

    /// Whether the settings give a usable place.
    pub fn has_place(&self) -> bool {
        matches!(self, Data::Waiting | Data::Failed(_) | Data::Shown(..))
    }

    /// The model to show, when there is one.
    pub fn model(&self) -> Option<&M> {
        match self {
            Data::Shown(model, _) => Some(model),
            _ => None,
        }
    }

    /// The error of the last round, when it failed.
    pub fn error(&self) -> Option<&E> {
        match self {
            Data::Failed(error) | Data::Shown(_, Some(error)) => Some(error),
            _ => None,
        }
    }

    /// The state that a model and an error give for a place, for a test
    /// that sets up what a round would have left without running one.
    #[cfg(test)]
    pub fn of(model: Option<M>, error: Option<E>) -> Data<M, E> {
        match (model, error) {
            (Some(model), error) => Data::Shown(model, error),
            (None, Some(error)) => Data::Failed(error),
            (None, None) => Data::Waiting,
        }
    }
}

#[cfg(test)]
#[path = "data_tests.rs"]
mod tests;
