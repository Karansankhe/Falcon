//! Whether the board can reach alineod, and what it tells the user about that.
//!
//! The worker reports what each poll found (`Reach`). `Connection` keeps the history and answers
//! one question: what is the health now (`Health`)? A short drop shows nothing. A drop that
//! lasts `GRACE` shows as `Reconnecting`. A refused token shows at once, because waiting does
//! not fix it.

use std::collections::HashSet;
use std::time::{Duration, Instant};

/// How long alineod may stay out of reach before the board says so.
pub const GRACE: Duration = Duration::from_secs(5);

/// What one request to alineod found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    Online,
    /// No answer, or an answer that is not a success. The text says why.
    Unreachable(String),
    /// alineod answered 401 or 403. The text says what it said.
    Rejected(String),
}

/// What the top bar shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    /// No answer yet since the board started.
    Connecting,
    Online,
    /// alineod has not answered for `GRACE` or more.
    Reconnecting,
    /// alineod answers, and does not accept the token.
    Rejected,
    /// alineod answers, but an event stream is closed. Approvals may not arrive.
    Degraded,
}

impl Health {
    /// The words next to the dot.
    pub fn label(self) -> &'static str {
        match self {
            Health::Connecting => "Connecting…",
            Health::Online => "Connected",
            Health::Reconnecting => "Cannot reach alineod",
            Health::Rejected => "alineod refused the token",
            Health::Degraded => "Approvals are paused",
        }
    }

    /// One line on what the user can do or expect.
    pub fn advice(self) -> &'static str {
        match self {
            Health::Connecting | Health::Online => "",
            Health::Reconnecting => "The board keeps trying. What you see may be old.",
            Health::Rejected => "Check the token in Settings.",
            Health::Degraded => "The board is opening the event stream again.",
        }
    }
}

#[derive(Clone, Debug)]
enum Seen {
    Never,
    Online {
        at: Instant,
    },
    Down {
        since: Instant,
        last_online: Option<Instant>,
        rejected: bool,
        fault: String,
    },
}

/// The connection's history. The worker feeds it. The view only reads it.
#[derive(Clone, Debug)]
pub struct Connection {
    seen: Seen,
    /// Open runs whose event stream is closed now.
    streams_down: HashSet<String>,
}

impl Default for Connection {
    fn default() -> Self {
        Connection {
            seen: Seen::Never,
            streams_down: HashSet::new(),
        }
    }
}

impl Connection {
    /// Records what a poll found, at `now`.
    pub fn observe(&mut self, reach: Reach, now: Instant) {
        let (rejected, fault) = match reach {
            Reach::Online => {
                self.seen = Seen::Online { at: now };
                return;
            }
            Reach::Unreachable(fault) => (false, fault),
            Reach::Rejected(fault) => (true, fault),
        };
        let (since, last_online) = match &self.seen {
            Seen::Down {
                since, last_online, ..
            } => (*since, *last_online),
            Seen::Online { at } => (now, Some(*at)),
            Seen::Never => (now, None),
        };
        self.seen = Seen::Down {
            since,
            last_online,
            rejected,
            fault,
        };
    }

    /// The health at `now`.
    pub fn health(&self, now: Instant) -> Health {
        let online = || {
            if self.streams_down.is_empty() {
                Health::Online
            } else {
                Health::Degraded
            }
        };
        match &self.seen {
            Seen::Never => Health::Connecting,
            Seen::Online { .. } => online(),
            Seen::Down { rejected: true, .. } => Health::Rejected,
            Seen::Down {
                since, last_online, ..
            } => {
                if now.saturating_duration_since(*since) >= GRACE {
                    Health::Reconnecting
                } else if last_online.is_some() {
                    online()
                } else {
                    Health::Connecting
                }
            }
        }
    }

    /// Why the last poll failed, while it is failing.
    pub fn fault(&self) -> Option<&str> {
        match &self.seen {
            Seen::Down { fault, .. } => Some(fault),
            _ => None,
        }
    }

    /// How old the data on screen is, once the board has lost alineod.
    pub fn data_age(&self, now: Instant) -> Option<Duration> {
        match self.health(now) {
            Health::Reconnecting | Health::Rejected => match &self.seen {
                Seen::Down {
                    last_online: Some(at),
                    ..
                } => Some(now.saturating_duration_since(*at)),
                _ => None,
            },
            _ => None,
        }
    }

    /// The event stream of `run` closed.
    pub fn stream_down(&mut self, run: &str) {
        self.streams_down.insert(run.to_owned());
    }

    /// The event stream of `run` is open.
    pub fn stream_up(&mut self, run: &str) {
        self.streams_down.remove(run);
    }

    /// Forgets closed streams of runs that are not open any more: they ended on purpose.
    pub fn keep_open_runs(&mut self, open: &HashSet<String>) {
        self.streams_down.retain(|run| open.contains(run));
    }
}

/// "9 s ago", "3 min ago", "2 h ago".
pub fn ago(age: Duration) -> String {
    let seconds = age.as_secs();
    match seconds {
        0..=59 => format!("{seconds} s ago"),
        60..=3599 => format!("{} min ago", seconds / 60),
        _ => format!("{} h ago", seconds / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn later(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    fn down() -> Reach {
        Reach::Unreachable("no route".to_owned())
    }

    #[test]
    fn it_starts_as_connecting_and_goes_online_at_the_first_answer() {
        let t0 = Instant::now();
        let mut connection = Connection::default();
        assert_eq!(connection.health(t0), Health::Connecting);
        connection.observe(Reach::Online, t0);
        assert_eq!(connection.health(t0), Health::Online);
    }

    #[test]
    fn a_short_drop_shows_nothing() {
        let t0 = Instant::now();
        let mut connection = Connection::default();
        connection.observe(Reach::Online, t0);
        connection.observe(down(), later(t0, 2));
        assert_eq!(connection.health(later(t0, 4)), Health::Online);
        connection.observe(down(), later(t0, 4));
        assert_eq!(connection.health(later(t0, 6)), Health::Online);
    }

    #[test]
    fn a_long_drop_shows_as_reconnecting_and_counts_from_the_first_failure() {
        let t0 = Instant::now();
        let mut connection = Connection::default();
        connection.observe(Reach::Online, t0);
        connection.observe(down(), later(t0, 2));
        connection.observe(down(), later(t0, 4));
        connection.observe(down(), later(t0, 6));
        assert_eq!(connection.health(later(t0, 6)), Health::Online);
        assert_eq!(connection.health(later(t0, 7)), Health::Reconnecting);
        assert_eq!(connection.fault(), Some("no route"));
    }

    #[test]
    fn a_board_that_never_connected_shows_connecting_until_the_grace_ends() {
        let t0 = Instant::now();
        let mut connection = Connection::default();
        connection.observe(down(), t0);
        assert_eq!(connection.health(later(t0, 1)), Health::Connecting);
        assert_eq!(connection.health(later(t0, 5)), Health::Reconnecting);
        assert_eq!(connection.data_age(later(t0, 5)), None);
    }

    #[test]
    fn a_refused_token_shows_at_once() {
        let t0 = Instant::now();
        let mut connection = Connection::default();
        connection.observe(Reach::Online, t0);
        connection.observe(Reach::Rejected("401".to_owned()), later(t0, 1));
        assert_eq!(connection.health(later(t0, 1)), Health::Rejected);
    }

    #[test]
    fn it_recovers_at_the_next_answer_and_forgets_the_fault() {
        let t0 = Instant::now();
        let mut connection = Connection::default();
        connection.observe(Reach::Online, t0);
        connection.observe(down(), later(t0, 1));
        connection.observe(Reach::Online, later(t0, 30));
        assert_eq!(connection.health(later(t0, 30)), Health::Online);
        assert_eq!(connection.fault(), None);
    }

    #[test]
    fn data_age_counts_from_the_last_answer() {
        let t0 = Instant::now();
        let mut connection = Connection::default();
        connection.observe(Reach::Online, t0);
        connection.observe(down(), later(t0, 2));
        assert_eq!(connection.data_age(later(t0, 4)), None);
        assert_eq!(
            connection.data_age(later(t0, 12)),
            Some(Duration::from_secs(12))
        );
    }

    #[test]
    fn a_closed_stream_of_an_open_run_degrades_and_a_reopened_one_heals() {
        let t0 = Instant::now();
        let mut connection = Connection::default();
        connection.observe(Reach::Online, t0);
        connection.stream_down("run_1");
        assert_eq!(connection.health(t0), Health::Degraded);
        connection.stream_up("run_1");
        assert_eq!(connection.health(t0), Health::Online);
    }

    #[test]
    fn a_stream_of_a_run_that_closed_is_forgotten() {
        let t0 = Instant::now();
        let mut connection = Connection::default();
        connection.observe(Reach::Online, t0);
        connection.stream_down("run_1");
        connection.keep_open_runs(&HashSet::from(["run_2".to_owned()]));
        assert_eq!(connection.health(t0), Health::Online);
    }

    #[test]
    fn ago_picks_the_unit() {
        assert_eq!(ago(Duration::from_secs(9)), "9 s ago");
        assert_eq!(ago(Duration::from_secs(180)), "3 min ago");
        assert_eq!(ago(Duration::from_secs(7300)), "2 h ago");
    }
}
