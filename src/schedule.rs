//! When the next round starts: the refresh interval, the backoff after
//! failed rounds, the wait that an error asks for, and a round at once after
//! the system wakes from a suspend.
//!
//! Every time here is read on the boot clock, `CLOCK_BOOTTIME`, which counts
//! the time of a suspend and does not move when the wall clock is set. A
//! wait thus ends at the right moment after a suspend, and a wall clock set
//! back by an hour never holds the refresh for an hour. The monotonic clock,
//! which stops during a suspend, is read only to see that one happened.
//! Nothing here sleeps or reads a clock by itself: the applet passes the
//! clocks in, so the rules can be tested at any moment.

use std::time::Duration;

/// The bounds of the refresh interval, in minutes. Fewer than 5 minutes
/// would ask the service more often than its forecasts change; more than
/// two hours would show a forecast that is old enough to mislead.
pub const MIN_REFRESH_MINUTES: u32 = 5;
pub const MAX_REFRESH_MINUTES: u32 = 120;

/// The wait after the first failed round. Each further failure doubles it.
const FIRST_BACKOFF_SECONDS: u64 = 10;

/// The longest wait of the backoff alone, so that the panel is current
/// again within a quarter of an hour of the network coming back.
const MAX_BACKOFF_SECONDS: u64 = 900;

/// The longest wait that an error may ask for. A service that asks for more
/// is taken to mean a day. The wait of an alert error has the same bound.
pub const MAX_ERROR_WAIT_SECONDS: u64 = 86400;

/// How often the applet reads the clocks to see a resume.
pub const TICK: Duration = Duration::from_secs(30);

/// How much more the boot clock must move than the monotonic clock between
/// two readings for the gap to count as a suspend. The two clocks drift a
/// little apart without one, and a suspend of a few seconds needs no new
/// round.
const SUSPEND_GAP: Duration = Duration::from_secs(20);

/// One reading of the two clocks, as times since the system started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clocks {
    /// `CLOCK_BOOTTIME`: counts the time of a suspend.
    pub boot: Duration,
    /// `CLOCK_MONOTONIC`: stops during a suspend.
    pub monotonic: Duration,
}

impl Clocks {
    /// Reads both clocks of the system. The monotonic clock is read first,
    /// so that the boot clock, read an instant later, is never behind it.
    pub fn read() -> Clocks {
        let monotonic = read_clock(libc::CLOCK_MONOTONIC);
        let boot = read_clock(libc::CLOCK_BOOTTIME);
        Clocks { boot, monotonic }
    }
}

/// Whether the system was suspended between two readings of the clocks:
/// the boot clock moved at least `SUSPEND_GAP` more than the monotonic
/// clock.
pub fn suspended_between(last: Clocks, now: Clocks) -> bool {
    let boot = now.boot.saturating_sub(last.boot);
    let monotonic = now.monotonic.saturating_sub(last.monotonic);
    boot >= monotonic + SUSPEND_GAP
}

fn read_clock(clock: libc::clockid_t) -> Duration {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `time` is a valid timespec that the call writes, and both
    // clocks exist on every Linux the applet runs on; the Flatpak sandbox
    // allows the call.
    let status = unsafe { libc::clock_gettime(clock, &mut time) };
    if status != 0 {
        return Duration::ZERO;
    }
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}

/// A configured number of minutes held to the bounds: what the applet
/// uses, and what the settings page shows as the choice made.
pub fn bounded_minutes(refresh_minutes: u32) -> u32 {
    refresh_minutes.clamp(MIN_REFRESH_MINUTES, MAX_REFRESH_MINUTES)
}

/// The interval between two rounds for a configured number of minutes,
/// held to the bounds.
pub fn interval(refresh_minutes: u32) -> Duration {
    Duration::from_secs(u64::from(bounded_minutes(refresh_minutes)) * 60)
}

/// The wait after `failures` failed rounds in a row: 10 s, doubled for each
/// further failure, up to 15 minutes, and never longer than the interval.
pub fn backoff(failures: u32, interval: Duration) -> Duration {
    let doublings = failures.saturating_sub(1).min(16);
    let seconds = (FIRST_BACKOFF_SECONDS << doublings).min(MAX_BACKOFF_SECONDS);
    Duration::from_secs(seconds).min(interval)
}

/// How a round ended, as the schedule needs to know it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Success,
    /// The round failed; `wait_seconds` is the wait that its error asked
    /// for, when it asked for one.
    Failure {
        wait_seconds: Option<i64>,
    },
    /// The round was for a place that is no longer the configured one; its
    /// result says nothing about the new place.
    Discarded,
}

/// The state of the refresh between rounds.
#[derive(Debug)]
pub struct Schedule {
    interval: Duration,
    /// Failed rounds in a row.
    failures: u32,
    /// The boot time at which the running round started, while one runs.
    running_since: Option<Duration>,
    /// The boot time at which the next round is due, when one is.
    due: Option<Duration>,
    /// The boot time until which no round starts, because an error asked
    /// for that wait.
    error_wait_until: Option<Duration>,
    /// A reason to start a round came while one was running.
    queued: bool,
    /// The clocks at the last tick, to compare the next one with.
    last_tick: Option<Clocks>,
}

impl Schedule {
    /// A schedule with no round due, as before the place is known.
    pub fn new(refresh_minutes: u32) -> Schedule {
        Schedule {
            interval: interval(refresh_minutes),
            failures: 0,
            running_since: None,
            due: None,
            error_wait_until: None,
            queued: false,
            last_tick: None,
        }
    }

    #[cfg(test)]
    pub fn failures(&self) -> u32 {
        self.failures
    }

    pub fn is_running(&self) -> bool {
        self.running_since.is_some()
    }

    /// The boot time at which a round is next due, when one is.
    pub fn due(&self) -> Option<Duration> {
        self.due
    }

    /// Asks for a round at once, or, while the wait of an error runs, when
    /// that wait ends. While a round runs, one new round follows it.
    fn start_soon(&mut self, now: Duration) {
        if self.is_running() {
            self.queued = true;
        } else {
            self.due = Some(self.error_wait_until.map_or(now, |until| until.max(now)));
        }
    }

    /// The first round, right after the disk cache is loaded at start.
    pub fn start(&mut self, now: Clocks) {
        self.start_soon(now.boot);
    }

    /// The configured place changed: the count of failures and the wait of
    /// an error belonged to the old place, and the new place is asked at
    /// once.
    pub fn place_changed(&mut self, now: Clocks) {
        self.failures = 0;
        self.error_wait_until = None;
        self.start_soon(now.boot);
    }

    /// The running round was abandoned for a new place: it counts neither
    /// as a success nor as a failure, and the round queued after it goes
    /// with it.
    pub fn abandon(&mut self) {
        self.running_since = None;
        self.queued = false;
    }

    /// No place is configured: no round is due until one is.
    pub fn no_place(&mut self) {
        self.failures = 0;
        self.error_wait_until = None;
        self.due = None;
        self.queued = false;
    }

    /// The configured interval changed. It applies from the next wait; the
    /// round already due keeps its time, and the wait of an error keeps its
    /// end.
    pub fn interval_changed(&mut self, refresh_minutes: u32) {
        self.interval = interval(refresh_minutes);
        self.failures = 0;
    }

    /// The system woke from a suspend: the failures before it say little
    /// about the network now, so the count starts again and a round starts
    /// at once, unless the wait of an error still runs.
    pub fn resumed(&mut self, now: Clocks) {
        self.failures = 0;
        self.start_soon(now.boot);
    }

    /// The reading of the clocks every `TICK`. Gives whether a suspend
    /// happened since the last tick, which has then been handled as a
    /// resume.
    pub fn tick(&mut self, now: Clocks) -> bool {
        let suspended = self
            .last_tick
            .is_some_and(|last| suspended_between(last, now));
        self.last_tick = Some(now);
        if suspended {
            self.resumed(now);
        }
        suspended
    }

    /// Starts a round when one is due at `now` and none runs. Gives whether
    /// one started.
    pub fn begin(&mut self, now: Clocks) -> bool {
        let waiting_for_error = self.error_wait_until.is_some_and(|until| now.boot < until);
        match self.due {
            Some(due) if !self.is_running() && now.boot >= due && !waiting_for_error => {
                self.running_since = Some(now.boot);
                self.due = None;
                true
            }
            _ => false,
        }
    }

    /// The running round ended at `now` with `outcome`.
    pub fn finished(&mut self, now: Clocks, outcome: Outcome) {
        let Some(started) = self.running_since.take() else {
            return;
        };
        match outcome {
            Outcome::Success => {
                self.failures = 0;
                self.error_wait_until = None;
                self.due = Some(started + self.interval);
            }
            Outcome::Failure { wait_seconds } => {
                self.failures += 1;
                let backoff = backoff(self.failures, self.interval);
                let error_wait = wait_seconds.map(|seconds| {
                    let seconds = u64::try_from(seconds).unwrap_or(0);
                    Duration::from_secs(seconds.min(MAX_ERROR_WAIT_SECONDS))
                });
                self.error_wait_until = error_wait.map(|wait| now.boot + wait);
                self.due = Some(now.boot + backoff.max(error_wait.unwrap_or_default()));
            }
            Outcome::Discarded => {}
        }
        if std::mem::take(&mut self.queued) {
            self.start_soon(now.boot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reading with no suspend so far: both clocks at `seconds`.
    fn at(seconds: u64) -> Clocks {
        Clocks {
            boot: Duration::from_secs(seconds),
            monotonic: Duration::from_secs(seconds),
        }
    }

    /// The boot times, in seconds, at which `schedule` starts a round when
    /// asked every second from `from` to `to`, each round failing at once
    /// with `outcome`.
    fn starts(schedule: &mut Schedule, from: u64, to: u64, outcome: Outcome) -> Vec<u64> {
        let mut started = Vec::new();
        for second in from..=to {
            if schedule.begin(at(second)) {
                started.push(second);
                schedule.finished(at(second), outcome);
            }
        }
        started
    }

    // The interval is the configured number of minutes held to 5 to 120: 1
    // minute is taken as 5, 500 as 120.
    #[test]
    fn the_interval_is_held_to_5_and_120_minutes() {
        let minutes = |m: u32| interval(m).as_secs() / 60;
        assert_eq!(minutes(0), 5);
        assert_eq!(minutes(1), 5);
        assert_eq!(minutes(5), 5);
        assert_eq!(minutes(15), 15);
        assert_eq!(minutes(120), 120);
        assert_eq!(minutes(500), 120);
        assert_eq!(Schedule::new(1).interval, Duration::from_secs(300));
    }

    // The first round starts at once at start. While it runs, no second
    // round starts, and a resume in that time gives one round right after
    // it ends. A successful round makes the next one due one interval after
    // its own start, even when it took long; a change of place starts one
    // at once.
    #[test]
    fn rounds_start_at_start_after_each_interval_and_one_at_a_time() {
        let mut schedule = Schedule::new(15);
        assert!(!schedule.begin(at(0)));
        schedule.start(at(100));
        assert!(schedule.begin(at(100)));
        assert!(!schedule.begin(at(101)));
        schedule.resumed(at(102));
        schedule.start(at(103));
        assert!(!schedule.begin(at(104)));
        schedule.finished(at(105), Outcome::Success);
        assert!(schedule.begin(at(105)));
        assert!(!schedule.begin(at(106)));
        schedule.finished(at(110), Outcome::Success);

        assert_eq!(schedule.due(), Some(Duration::from_secs(105 + 900)));
        assert!(!schedule.begin(at(1004)));
        assert!(schedule.begin(at(1005)));
        schedule.finished(at(2000), Outcome::Success);
        assert!(schedule.begin(at(2000)));
        schedule.finished(at(2001), Outcome::Success);

        schedule.place_changed(at(2100));
        assert!(schedule.begin(at(2100)));
        schedule.finished(at(2101), Outcome::Success);

        let mut short = Schedule::new(1);
        short.start(at(0));
        assert!(short.begin(at(0)));
        short.finished(at(0), Outcome::Success);
        assert!(!short.begin(at(60)));
        assert!(!short.begin(at(299)));
        assert!(short.begin(at(300)));
    }

    // A change of the interval applies from the next wait: the round that is
    // already due keeps its time, and the one after it uses the new interval.
    #[test]
    fn a_new_interval_applies_from_the_next_wait() {
        let mut schedule = Schedule::new(15);
        schedule.start(at(0));
        assert!(schedule.begin(at(0)));
        schedule.finished(at(1), Outcome::Success);
        schedule.interval_changed(60);
        assert!(!schedule.begin(at(899)));
        assert!(schedule.begin(at(900)));
        schedule.finished(at(901), Outcome::Success);
        assert_eq!(schedule.due(), Some(Duration::from_secs(900 + 3600)));
    }

    // The waits after 1 to 9 failed rounds in a row are 10, 20, 40, 80, 160,
    // 320 and 640 s, then 900 s; with an interval of 5 minutes, never more
    // than 300 s.
    #[test]
    fn the_backoff_doubles_up_to_15_minutes_and_the_interval() {
        let fifteen = interval(15);
        let waits: Vec<u64> = (1..=9).map(|f| backoff(f, fifteen).as_secs()).collect();
        assert_eq!(waits, [10, 20, 40, 80, 160, 320, 640, 900, 900]);
        let five = interval(5);
        let waits: Vec<u64> = (1..=9).map(|f| backoff(f, five).as_secs()).collect();
        assert_eq!(waits, [10, 20, 40, 80, 160, 300, 300, 300, 300]);
        assert_eq!(backoff(1000, interval(120)).as_secs(), 900);
    }

    // Rounds that keep failing start at the waits of the backoff, and the
    // first success puts the next round one interval later.
    #[test]
    fn failed_rounds_are_retried_at_the_waits_of_the_backoff() {
        let mut schedule = Schedule::new(15);
        schedule.start(at(0));
        let failed = Outcome::Failure { wait_seconds: None };
        let started = starts(&mut schedule, 0, 3000, failed);
        assert_eq!(started, [0, 10, 30, 70, 150, 310, 630, 1270, 2170]);
        assert_eq!(schedule.failures(), 9);
        assert!(schedule.begin(at(3070)));
        schedule.finished(at(3071), Outcome::Success);
        assert_eq!(schedule.failures(), 0);
        assert_eq!(schedule.due(), Some(Duration::from_secs(3070 + 900)));
    }

    // An error that asks for 120 s holds the next round that long, though
    // the backoff alone would be 10 s. A wait of more than a day is taken
    // as a day, and is not cut to the interval.
    #[test]
    fn the_wait_of_an_error_holds_the_next_round() {
        let mut schedule = Schedule::new(15);
        schedule.start(at(0));
        assert!(schedule.begin(at(0)));
        schedule.finished(
            at(0),
            Outcome::Failure {
                wait_seconds: Some(120),
            },
        );
        assert!(!schedule.begin(at(119)));
        assert!(schedule.begin(at(120)));
        schedule.finished(
            at(120),
            Outcome::Failure {
                wait_seconds: Some(5 * 86400),
            },
        );
        assert!(!schedule.begin(at(120 + 86399)));
        assert!(schedule.begin(at(120 + 86400)));
    }

    // During the wait of an error, a change of the interval and a resume
    // start no round before the wait ends, and they reset the count of
    // failures; a change of place ends the wait at once.
    #[test]
    fn only_a_change_of_place_ends_the_wait_of_an_error() {
        let mut schedule = Schedule::new(15);
        schedule.start(at(0));
        assert!(schedule.begin(at(0)));
        schedule.finished(
            at(0),
            Outcome::Failure {
                wait_seconds: Some(86400),
            },
        );
        schedule.interval_changed(5);
        assert_eq!(schedule.failures(), 0);
        assert!(!schedule.begin(at(301)));
        schedule.resumed(at(400));
        assert!(!schedule.begin(at(400)));
        assert!(!schedule.begin(at(86399)));
        assert!(schedule.begin(at(86400)));
        schedule.finished(
            at(86400),
            Outcome::Failure {
                wait_seconds: Some(86400),
            },
        );

        schedule.place_changed(at(90000));
        assert!(schedule.begin(at(90000)));
    }

    /// Two readings 30 s apart on the monotonic clock, between which the
    /// boot clock moved `boot_gain` seconds.
    fn tick_pair(schedule: &mut Schedule, start: u64, boot_gain: u64) -> (Clocks, bool) {
        schedule.tick(at(start));
        let later = Clocks {
            boot: Duration::from_secs(start + boot_gain),
            monotonic: Duration::from_secs(start + 30),
        };
        (later, schedule.tick(later))
    }

    // When the boot clock moves at least 20 s more than the monotonic clock
    // between two ticks, the system was suspended: the count of failures is
    // reset and a round starts at once. A gap of 19 s is not a suspend.
    #[test]
    fn a_jump_of_the_boot_clock_starts_a_round_and_resets_the_count() {
        let mut schedule = Schedule::new(15);
        schedule.start(at(0));
        let failed = Outcome::Failure { wait_seconds: None };
        starts(&mut schedule, 0, 100, failed);
        assert_eq!(schedule.failures(), 4);
        assert_eq!(schedule.due(), Some(Duration::from_secs(70 + 80)));

        let (_, suspended) = tick_pair(&mut schedule, 100, 49);
        assert!(!suspended);
        assert_eq!(schedule.failures(), 4);

        let (now, suspended) = tick_pair(&mut schedule, 200, 50);
        assert!(suspended);
        assert_eq!(schedule.failures(), 0);
        assert!(schedule.begin(now));
    }

    // A suspend during the wait of an error starts no round before that
    // wait ends, and the time of the suspend counts toward the wait: after
    // 100 s awake and a suspend of an hour, the 120 s wait is over.
    #[test]
    fn a_resume_during_the_wait_of_an_error_waits_for_its_end() {
        let mut schedule = Schedule::new(15);
        schedule.start(at(1000));
        assert!(schedule.begin(at(1000)));
        schedule.finished(
            at(1000),
            Outcome::Failure {
                wait_seconds: Some(120),
            },
        );

        let (now, suspended) = tick_pair(&mut schedule, 1060, 50);
        assert!(suspended);
        assert_eq!(now.boot, Duration::from_secs(1110));
        assert!(!schedule.begin(now));
        assert!(schedule.begin(at(1120)));
        schedule.finished(
            at(1120),
            Outcome::Failure {
                wait_seconds: Some(120),
            },
        );

        schedule.tick(at(1150));
        let woke = Clocks {
            boot: Duration::from_secs(1150 + 3600),
            monotonic: Duration::from_secs(1180),
        };
        assert!(schedule.tick(woke));
        assert!(schedule.begin(woke));
    }

    // The boot clock is the one that counts from the start of the system,
    // as the uptime that the kernel reports does, and never runs behind the
    // monotonic clock, which stops during a suspend.
    #[test]
    fn the_boot_clock_is_the_uptime_of_the_system() {
        let uptime: f64 = std::fs::read_to_string("/proc/uptime")
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let clocks = Clocks::read();
        assert!(
            (clocks.boot.as_secs_f64() - uptime).abs() < 2.0,
            "{clocks:?} {uptime}"
        );
        assert!(clocks.boot >= clocks.monotonic, "{clocks:?}");
    }

    // A round for a place that is no longer configured changes neither the
    // count nor the waits; the round that the change of place asked for
    // follows it at once. When the place is removed while a round runs, no
    // round is due after it.
    #[test]
    fn a_round_for_an_old_place_is_discarded() {
        let mut schedule = Schedule::new(15);
        schedule.start(at(0));
        assert!(schedule.begin(at(0)));
        schedule.place_changed(at(5));
        schedule.finished(at(6), Outcome::Discarded);
        assert_eq!(schedule.failures(), 0);
        assert!(schedule.begin(at(6)));

        schedule.no_place();
        schedule.finished(at(7), Outcome::Discarded);
        assert!(!schedule.begin(at(10_000)));
    }

    // A resume while a round runs queues one more round after it. When the
    // place then changes, the running round is abandoned and the queued
    // round goes with it: the new place's round starts at once, and after
    // it succeeds the next round waits for the whole interval.
    #[test]
    fn abandoning_a_round_also_drops_the_round_queued_after_it() {
        let mut schedule = Schedule::new(15);
        schedule.start(at(0));
        assert!(schedule.begin(at(0)));
        schedule.resumed(at(5));
        assert!(
            !schedule.begin(at(5)),
            "the queued round waits for the running one"
        );

        schedule.abandon();
        schedule.place_changed(at(6));
        assert!(schedule.begin(at(6)));
        schedule.finished(at(8), Outcome::Success);
        assert_eq!(schedule.due(), Some(Duration::from_secs(6 + 15 * 60)));
        assert!(!schedule.begin(at(9)));
    }
}
