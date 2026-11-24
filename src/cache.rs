//! The answers of the current place, kept in memory.
//!
//! The cache keeps the last successful answer of each URL that a provider
//! asked for, so that a round does not ask again for what is still fresh,
//! and so that the last data can still be shown after a round fails. The
//! provider decides an answer's kind and how long it stays fresh; the cache
//! reads no header, and treats a kind as an opaque text, so that a new
//! provider with kinds of its own needs no change here.

use crate::http::Response;
use crate::provider::Answer;
use crate::time::Time;
use std::collections::{BTreeMap, BTreeSet};

/// An answer stays fresh for at least this long, whatever lifetime its
/// provider gives it, so that the applet never asks for the same URL twice
/// within a minute.
const MIN_FRESH_SECONDS: i64 = 60;

/// One kept answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Cached {
    pub url: String,
    /// The provider's name for what the answer holds.
    pub kind: String,
    pub status: u16,
    /// The headers that the transport keeps, as they arrived.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub fetched_at: Time,
    /// The first moment at which the answer is no longer fresh.
    pub fresh_until: Time,
}

impl Cached {
    /// Whether the answer may still be used without asking its URL again.
    pub fn is_fresh(&self, now: Time) -> bool {
        now < self.fresh_until
    }

    /// The answer as a provider reads it.
    pub fn answer(&self) -> Answer {
        Answer {
            body: self.body.clone(),
            fetched_at: self.fetched_at,
            fresh_until: self.fresh_until,
        }
    }
}

/// A change that the disk copy of the cache still has to take, once the
/// round that made it has ended.
#[derive(Clone, Debug, PartialEq)]
pub enum DiskChange {
    /// Write this answer as the one of its kind.
    Write(Cached),
    /// Remove the file of this kind.
    Remove(String),
}

/// The answers of one place, by URL. An answer that is no longer fresh is
/// kept until a new answer of its URL replaces it.
#[derive(Clone, Debug, Default)]
pub struct MemoryCache {
    place: Option<String>,
    answers: BTreeMap<String, Cached>,
    /// The URLs whose answers arrived since the disk changes were last
    /// taken, so that an answer already on disk is not written again.
    arrived: BTreeSet<String>,
    disk_changes: Vec<DiskChange>,
}

impl MemoryCache {
    pub fn new() -> MemoryCache {
        MemoryCache::default()
    }

    /// Names the place that the next round is for. The answers of another
    /// place are dropped, since none of them describes the new one.
    pub fn set_place(&mut self, place: &str) {
        if self.place.as_deref() != Some(place) {
            self.answers.clear();
            self.arrived.clear();
            self.disk_changes.clear();
            self.place = Some(place.to_owned());
        }
    }

    /// The kept answer of a URL, fresh or not.
    pub fn get(&self, url: &str) -> Option<&Cached> {
        self.answers.get(url)
    }

    /// Keeps a successful answer of `url` in place of the one before it,
    /// fresh from its arrival for `lifetime_seconds`, but for at least a
    /// minute. Gives the answer as the provider reads it.
    pub fn add(
        &mut self,
        url: &str,
        kind: &str,
        response: &Response,
        lifetime_seconds: i64,
    ) -> Answer {
        let fetched_at = response.received_at;
        let cached = Cached {
            url: url.to_owned(),
            kind: kind.to_owned(),
            status: response.status,
            headers: response.headers.clone(),
            body: response.body.clone(),
            fetched_at,
            fresh_until: fetched_at.plus(lifetime_seconds.max(MIN_FRESH_SECONDS)),
        };
        let answer = cached.answer();
        self.answers.insert(url.to_owned(), cached);
        self.arrived.insert(url.to_owned());
        answer
    }

    /// Keeps an answer read back from the disk, with its own times. It is
    /// not written to the disk again.
    pub fn insert(&mut self, cached: Cached) {
        self.answers.insert(cached.url.clone(), cached);
    }

    /// Marks the answer of `url` as the one of its kind that goes to disk,
    /// when it arrived in this round; an answer that was already kept
    /// before is on the disk already.
    pub fn keep_on_disk(&mut self, url: &str) {
        if self.arrived.contains(url)
            && let Some(cached) = self.answers.get(url)
        {
            self.disk_changes.push(DiskChange::Write(cached.clone()));
        }
    }

    /// Drops every answer of one kind, in memory and on disk, so that the
    /// next round asks for it again.
    pub fn drop_kind(&mut self, kind: &str) {
        self.answers.retain(|_, cached| cached.kind != kind);
        self.disk_changes.push(DiskChange::Remove(kind.to_owned()));
    }

    /// The disk changes of the round that just ended, in the order they
    /// were made, so that a later change of a kind wins over an earlier
    /// one.
    pub fn take_disk_changes(&mut self) -> Vec<DiskChange> {
        self.arrived.clear();
        std::mem::take(&mut self.disk_changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cache reads neither the headers nor the body of an answer, so
    /// these tests give it an answer with none: only its arrival matters.
    fn arrived_at(at: Time) -> Response {
        Response {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
            received_at: at,
        }
    }

    /// 2026-11-24T01:32:25Z, the time of the Denver answers.
    const AT: Time = Time::from_unix(1_795_483_945);

    // An answer fetched at its Date is fresh until its lifetime has passed,
    // and a lifetime below a minute still keeps it fresh for a minute.
    #[test]
    fn an_answer_is_fresh_until_its_lifetime_but_at_least_a_minute() {
        let mut cache = MemoryCache::new();
        let answer = arrived_at(AT);
        let at = answer.received_at;

        cache.add("https://example.test/a", "first", &answer, 136);
        let kept = cache.get("https://example.test/a").unwrap();
        assert_eq!(kept.fetched_at, at);
        assert_eq!(kept.fresh_until, at.plus(136));
        assert!(kept.is_fresh(at.plus(135)));
        assert!(!kept.is_fresh(at.plus(136)));

        for lifetime in [0, 59] {
            cache.add("https://example.test/b", "first", &answer, lifetime);
            let kept = cache.get("https://example.test/b").unwrap();
            assert_eq!(kept.fresh_until, at.plus(60));
            assert!(kept.is_fresh(at.plus(59)));
            assert!(!kept.is_fresh(at.plus(60)));
        }
    }

    // An answer that is no longer fresh is still kept, and a new answer of
    // the same URL replaces it.
    #[test]
    fn a_stale_answer_is_kept_until_replaced() {
        let mut cache = MemoryCache::new();
        let answer = arrived_at(AT);
        let at = answer.received_at;
        cache.add("https://example.test/a", "first", &answer, 60);
        assert!(
            !cache
                .get("https://example.test/a")
                .unwrap()
                .is_fresh(at.plus(3600))
        );

        let mut later = answer.clone();
        later.received_at = at.plus(3600);
        cache.add("https://example.test/a", "first", &later, 60);
        let kept = cache.get("https://example.test/a").unwrap();
        assert_eq!(kept.fetched_at, at.plus(3600));
        assert!(kept.is_fresh(at.plus(3600)));
    }

    // Dropping a kind drops only the answers of that kind, and a change of
    // place drops every answer while naming the same place again keeps them.
    #[test]
    fn answers_are_dropped_by_kind_and_on_a_change_of_place() {
        let mut cache = MemoryCache::new();
        let answer = arrived_at(AT);
        cache.set_place("39.74,-104.99");
        cache.add("https://example.test/a", "first", &answer, 60);
        cache.add("https://example.test/b", "second", &answer, 60);

        cache.drop_kind("first");
        assert!(cache.get("https://example.test/a").is_none());
        assert!(cache.get("https://example.test/b").is_some());

        cache.set_place("39.74,-104.99");
        assert!(cache.get("https://example.test/b").is_some());
        cache.set_place("39.25,-106.29");
        assert!(cache.get("https://example.test/b").is_none());
    }
}
