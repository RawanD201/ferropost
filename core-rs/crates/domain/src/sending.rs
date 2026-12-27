//! Rules of a campaign on its way: how fast it goes, when it waits for the
//! mail server, when it pauses, and whose turn it is while a provider's
//! warmup limit is reached. The time is always given, so every rule can be
//! tried out without waiting.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Messages refused in a row, for good or for now, before a campaign pauses
/// or waits.
const CIRCUIT_BREAKER: u32 = 10;
/// How long a campaign waits for the mail server before it pauses.
const PATIENCE: Duration = Duration::from_secs(15 * 60);
/// A longer time between messages is waited out before claiming the next, so
/// that a pause or an edit takes effect meanwhile.
const SLOW: Duration = Duration::from_secs(1);
/// How often the campaign is read again then.
pub const RECHECK: Duration = Duration::from_secs(5);

/// Spaces submissions ([`crate::campaigns::Task::send_interval`]).
#[derive(Default)]
pub struct Pace {
    pub interval: Duration,
    last: Option<Instant>,
}

impl Pace {
    /// Whether the time between two messages is long enough to look at the
    /// campaign again.
    pub fn is_slow(&self) -> bool {
        self.interval > SLOW
    }

    /// Goes on where sending stopped: the last message left `ago`.
    pub fn resume(&mut self, now: Instant, ago: Option<Duration>) {
        self.last = ago.and_then(|ago| now.checked_sub(ago));
    }

    /// Time left until the next message may go.
    pub fn left(&self, now: Instant) -> Duration {
        self.last.map_or(Duration::ZERO, |last| {
            (last + self.interval).saturating_duration_since(now)
        })
    }

    /// When the next message goes; the one after it counts from there.
    pub fn next(&mut self, now: Instant) -> Instant {
        let at = now + self.left(now);
        self.last = Some(at);
        at
    }

    /// How many recipients to claim at once, `most` when sending fast.
    pub fn batch(&self, most: i64) -> i64 {
        if self.interval.is_zero() {
            return most;
        }
        ((RECHECK.as_secs_f64() / self.interval.as_secs_f64()) as i64).clamp(1, most)
    }
}

/// How a submission ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    Failed,
    /// Refused for now; the recipient is back in the queue.
    Deferred(i32),
    /// The mail server is gone; the recipient is back in the queue.
    Unreachable,
}

/// What the finished submissions say about going on.
#[derive(Default)]
pub struct Health {
    /// Consecutive messages refused for good.
    failures: u32,
    /// Consecutive messages refused for now.
    deferrals: u32,
    /// Since when everyone is refused for now (Rspamd is restarting, say).
    refusing: Option<Instant>,
    /// Refusals so far, per recipient in the queue again.
    attempts: HashMap<i32, u32>,
    /// Since when the mail server is unreachable.
    down: Option<Instant>,
}

impl Health {
    pub fn note(&mut self, outcome: Outcome, now: Instant) {
        match outcome {
            Outcome::Sent => {
                self.failures = 0;
                self.deferrals = 0;
                self.refusing = None;
                self.down = None;
            }
            Outcome::Unreachable => {
                self.down.get_or_insert(now);
            }
            Outcome::Deferred(id) => {
                *self.attempts.entry(id).or_default() += 1;
                self.deferrals += 1;
                if self.is_refused() {
                    self.refusing.get_or_insert(now);
                }
            }
            Outcome::Failed => self.failures += 1,
        }
    }

    /// Whether to wait before submitting more.
    pub fn must_wait(&self) -> bool {
        self.down.is_some() || self.is_refused()
    }

    /// Whether everyone is refused for now.
    pub fn is_refused(&self) -> bool {
        self.deferrals >= CIRCUIT_BREAKER
    }

    /// Whether too many messages in a row were refused for good.
    pub fn gives_up(&self) -> bool {
        self.failures >= CIRCUIT_BREAKER
    }

    /// Since when the mail server is unreachable.
    pub fn down_since(&self) -> Option<Instant> {
        self.down
    }

    /// The mail server was asked again: still away `since`, or back.
    pub fn asked_again(&mut self, still_down: Option<Instant>) {
        self.down = still_down;
    }

    /// Whether everyone has been refused for longer than a campaign waits.
    pub fn is_refused_too_long(&self, now: Instant) -> bool {
        self.refusing.is_some_and(|since| too_long(since, now))
    }

    /// Lets one message through, which then shows whether it is over.
    pub fn try_one(&mut self) {
        self.deferrals = CIRCUIT_BREAKER - 1;
    }

    /// How many messages may be on their way at once.
    pub fn slots(&self, concurrency: usize) -> usize {
        if self.refusing.is_some() {
            1
        } else {
            concurrency
        }
    }

    /// Which attempt the next submission to a recipient is, from 1.
    pub fn attempt(&self, id: i32) -> u32 {
        self.attempts.get(&id).copied().unwrap_or(0) + 1
    }
}

/// Whether a campaign has waited since then for longer than it does.
pub fn too_long(since: Instant, now: Instant) -> bool {
    now.saturating_duration_since(since) > PATIENCE
}

/// Recipients at most this many seconds ahead get a turn of their own:
/// limits rise from day to day.
const TURNS_AHEAD: i64 = 3600;

/// Providers whose warmup limit is reached. Their other recipients are put
/// off without asking again, each to its own turn: a long list would
/// otherwise come back every few minutes for a handful of places.
#[derive(Default)]
pub struct Held(HashMap<&'static str, Hold>);

struct Hold {
    /// Until when nobody is let through.
    until: i64,
    /// When the next recipient put off gets its turn.
    turn: i64,
    /// Seconds from one turn to the next.
    every: i64,
}

impl Held {
    /// The hourly limit is reached; it lets one through every so often.
    pub fn hold(&mut self, provider: &'static str, now: i64, every: i64) -> i64 {
        let turn = self
            .0
            .get(provider)
            .map_or(now, |h| h.turn.clamp(now, now + TURNS_AHEAD))
            + every;
        self.0.insert(
            provider,
            Hold {
                until: now + every,
                turn,
                every,
            },
        );
        turn
    }

    /// The daily limit is reached.
    pub fn until(&mut self, provider: &'static str, until: i64) -> i64 {
        self.0.insert(
            provider,
            Hold {
                until,
                turn: until,
                every: 0,
            },
        );
        until
    }

    /// When a recipient at the provider gets its turn, while it is held.
    pub fn later(&mut self, provider: &'static str, now: i64) -> Option<i64> {
        let hold = self.0.get_mut(provider).filter(|h| h.until > now)?;
        hold.turn = (hold.turn + hold.every).min(hold.until.max(now + TURNS_AHEAD));
        Some(hold.turn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn after(outcomes: impl IntoIterator<Item = Outcome>, now: Instant) -> Health {
        let mut health = Health::default();
        for outcome in outcomes {
            health.note(outcome, now);
        }
        health
    }

    fn refused(count: u32) -> impl Iterator<Item = Outcome> {
        (0..count).map(|id| Outcome::Deferred(id as i32))
    }

    #[test]
    fn many_refused_for_good_in_a_row_pause_it() {
        let now = Instant::now();
        let bad = CIRCUIT_BREAKER as usize;
        let mut health = after(std::iter::repeat_n(Outcome::Failed, bad - 1), now);
        assert!(!health.gives_up());
        health.note(Outcome::Sent, now);
        health.note(Outcome::Failed, now);
        assert!(!health.gives_up(), "one that went through starts over");
        assert!(after(std::iter::repeat_n(Outcome::Failed, bad), now).gives_up());
        assert!(
            !after(refused(CIRCUIT_BREAKER), now).gives_up(),
            "refused for now is no reason to pause"
        );
    }

    #[test]
    fn many_refused_for_now_make_it_wait_and_then_try_one() {
        let start = Instant::now();
        let mut health = after(refused(CIRCUIT_BREAKER - 1), start);
        assert!(!health.must_wait());
        assert_eq!(health.slots(20), 20);
        health.note(Outcome::Deferred(3), start);
        assert!(health.must_wait() && health.is_refused());

        health.try_one();
        assert!(!health.must_wait());
        assert_eq!(health.slots(20), 1, "a single one, to see");
        health.note(Outcome::Deferred(4), start + secs(60));
        assert!(health.must_wait(), "it is not over");
        assert!(!health.is_refused_too_long(start + PATIENCE));
        assert!(health.is_refused_too_long(start + PATIENCE + secs(1)));

        health.try_one();
        health.note(Outcome::Sent, start + secs(120));
        assert!(!health.must_wait() && !health.is_refused_too_long(start + 2 * PATIENCE));
        assert_eq!(health.slots(20), 20, "at full speed again");
    }

    #[test]
    fn a_mail_server_that_is_gone_is_waited_for() {
        let start = Instant::now();
        let mut health = after([Outcome::Sent, Outcome::Unreachable], start);
        health.note(Outcome::Unreachable, start + secs(30));
        assert!(health.must_wait() && !health.is_refused());
        let since = health.down_since().expect("it is gone");
        assert_eq!(since, start, "it counts from the first");
        assert!(!too_long(since, start + PATIENCE));
        assert!(too_long(since, start + PATIENCE + secs(1)));
        health.asked_again(Some(since));
        assert!(health.must_wait());
        health.asked_again(None);
        assert!(!health.must_wait());
    }

    #[test]
    fn attempts_count_for_each_recipient() {
        let refused = [1, 1, 2].map(Outcome::Deferred);
        let health = after(refused, Instant::now());
        assert_eq!([1, 2, 3].map(|id| health.attempt(id)), [3, 2, 1]);
    }

    #[test]
    fn messages_are_spaced() {
        let start = Instant::now();
        let mut pace = Pace {
            interval: secs(600),
            last: None,
        };
        assert!(pace.is_slow());
        assert_eq!(pace.batch(20), 1);
        assert_eq!(pace.next(start), start, "the first goes at once");
        assert_eq!(pace.left(start), secs(600));
        assert_eq!(pace.next(start + secs(10)), start + secs(600));
        // A higher limit counts from the last message.
        pace.interval = Duration::from_millis(500);
        assert!(!pace.is_slow());
        assert_eq!(pace.batch(20), 10);
        assert_eq!(pace.left(start + secs(600)), Duration::from_millis(500));
        pace.interval = Duration::from_millis(10);
        assert_eq!(pace.batch(20), 20);
        pace.interval = Duration::ZERO;
        assert_eq!(pace.batch(20), 20);
    }

    #[test]
    fn a_resumed_campaign_keeps_its_distance() {
        let now = Instant::now();
        let mut pace = Pace {
            interval: secs(5),
            last: None,
        };
        pace.resume(now, Some(secs(2)));
        assert_eq!(pace.left(now), secs(3));
        pace.resume(now, Some(secs(3600)));
        assert_eq!(pace.left(now), Duration::ZERO, "long ago");
        pace.resume(now, None);
        assert_eq!(pace.left(now), Duration::ZERO, "nothing sent yet");
    }

    #[test]
    fn held_recipients_take_turns() {
        let mut held = Held::default();
        assert_eq!(held.later("google", 1000), None);
        assert_eq!(held.hold("google", 1000, 36), 1036);
        assert_eq!(held.later("google", 1000), Some(1072));
        assert_eq!(held.later("google", 1035), Some(1108));
        assert_eq!(held.later("yahoo", 1000), None, "only that provider");
        // One place is free again; those after it keep their turns.
        assert_eq!(held.later("google", 1036), None);
        assert_eq!(held.hold("google", 1036, 36), 1144);
        for _ in 0..1000 {
            held.later("google", 1036);
        }
        assert_eq!(held.later("google", 1036), Some(1036 + TURNS_AHEAD));
        assert_eq!(held.until("google", 90_000), 90_000);
        assert_eq!(held.later("google", 80_000), Some(90_000));
        assert_eq!(held.later("google", 90_000), None);
    }
}
