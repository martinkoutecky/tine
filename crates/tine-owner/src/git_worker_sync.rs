//! The sync inputs and results shared by the worker and its transport.

use std::time::Duration;

use serde::Serialize;

/// No Debug/Serialize implementation: a status or log must not print a token.
#[derive(Clone)]
pub struct Token {
    pub username: String,
    pub secret: String,
}

pub trait Credentials: Send + Sync {
    fn token(&self, repository_url: &str) -> Option<Token>;
}

/// Use while the credential storage choice is pending (public remotes work).
pub struct NoCredentials;
impl Credentials for NoCredentials {
    fn token(&self, _: &str) -> Option<Token> {
        None
    }
}

/// Cycles in a row a self-clearing problem lasts before the app shows it
/// outside Settings.
const PERSIST_AFTER: u32 = 3;
/// The longest an automatic retry waits after repeated failures.
const BACKOFF_CAP: Duration = Duration::from_secs(60 * 60);

/// How a cycle ended, for scheduling and the notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Ok,
    /// Held, busy or incomplete: retried at the next cycle.
    Held,
    /// The remote could not be reached: backs off.
    Network,
    /// The user must act (diverged, sign in, a refused path or setup).
    NeedsUser,
    /// Tine is quitting; nothing is recorded.
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle {
    pub class: Class,
    /// The refusal-table row: `up-to-date`, `pulled`, `pushed`, `diverged`,
    /// `auth-required`, `network`, `pull-held-unsaved`, `pull-held-changed`,
    /// `pull-held-busy`, `busy`, `pull-incomplete`, `pull-refused`,
    /// `no-upstream`, `ssh-address`, `refused`.
    pub code: &'static str,
    pub message: String,
    /// The file a held or refused pull names.
    pub path: Option<String>,
}

impl Cycle {
    /// Network and needs-the-user rows wait out their back-off even when a
    /// new autocommit would otherwise sync at once.
    pub fn backs_off(&self) -> bool {
        matches!(self.class, Class::Network | Class::NeedsUser)
    }
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LineEndingsProbe {
    pub safe: bool,
    pub differing: usize,
    pub sample: Option<String>,
    pub reason: Option<String>,
}

/// The last sync cycle, as Settings and the app's notice show it.
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct SyncStatus {
    /// A cycle is running now.
    pub running: bool,
    /// Unix seconds when the last cycle finished.
    pub at: Option<i64>,
    /// Its row ([`Cycle::code`]) and message, and the path it names.
    pub code: Option<String>,
    pub message: Option<String>,
    pub path: Option<String>,
    /// Unix seconds of the last cycle that succeeded.
    pub ok_at: Option<i64>,
    /// Failed cycles in a row.
    pub failures: u32,
    /// The problem should show outside Settings too.
    pub persistent: bool,
    /// Raw-byte precondition for the repository-local autocrlf repair.
    pub line_endings: Option<LineEndingsProbe>,
    /// Only on the app's notice (row `stale-lock`): the stale `index.lock`
    /// it offers to remove ([`crate::git_stale_lock`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub stale_lock: Option<super::git_stale_lock::StaleLock>,
}

impl SyncStatus {
    /// Record a finished cycle; answers when the next automatic one is due.
    pub fn record(&mut self, cycle: &Cycle, interval: Duration) -> Duration {
        let now = chrono::Utc::now().timestamp();
        self.running = false;
        if cycle.class == Class::Quit {
            return interval;
        }
        self.at = Some(now);
        self.code = Some(cycle.code.to_string());
        self.message = Some(cycle.message.clone()).filter(|m| !m.is_empty());
        self.path = cycle.path.clone();
        self.line_endings = None;
        if cycle.class == Class::Ok {
            self.ok_at = Some(now);
            self.failures = 0;
            self.persistent = false;
            return interval;
        }
        self.failures = self.failures.saturating_add(1);
        self.persistent = cycle.class == Class::NeedsUser || self.failures >= PERSIST_AFTER;
        if cycle.class == Class::Held {
            return interval;
        }
        let doubled = interval.saturating_mul(1 << (self.failures - 1).min(6));
        doubled.min(BACKOFF_CAP.max(interval))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_user_rows_persist_at_once_and_others_after_three_failures_with_backoff() {
        let minute = Duration::from_secs(60);
        let interval = 10 * minute;
        let mut status = SyncStatus::default();
        let net = Cycle {
            class: Class::Network,
            code: "network",
            message: "HTTP request timed out".into(),
            path: None,
        };
        assert_eq!(status.record(&net, interval), interval);
        assert!(!status.persistent);
        assert_eq!(status.record(&net, interval), 20 * minute);
        assert_eq!(status.record(&net, interval), 40 * minute);
        assert!(
            status.persistent,
            "a third failure in a row shows outside Settings"
        );
        assert_eq!(
            status.record(&net, interval),
            60 * minute,
            "capped at an hour"
        );
        assert_eq!(
            status.record(
                &Cycle {
                    class: Class::Ok,
                    code: "up-to-date",
                    message: String::new(),
                    path: None
                },
                interval
            ),
            interval
        );
        assert!(!status.persistent);
        assert_eq!((status.failures, status.message.as_deref()), (0, None));

        let diverged = Cycle {
            class: Class::NeedsUser,
            code: "diverged",
            message: "both moved".into(),
            path: None,
        };
        assert_eq!(status.record(&diverged, interval), interval);
        assert!(status.persistent, "diverged needs the user at once");
        assert_eq!(
            status.record(&diverged, interval),
            20 * minute,
            "no retry loop"
        );

        let mut held = SyncStatus::default();
        let unsaved = Cycle {
            class: Class::Held,
            code: "pull-held-unsaved",
            message: String::new(),
            path: Some("pages/a.md".into()),
        };
        for _ in 0..3 {
            assert_eq!(
                held.record(&unsaved, interval),
                interval,
                "held retries next cycle"
            );
        }
        assert!(held.persistent);
        assert_eq!(held.path.as_deref(), Some("pages/a.md"));
        let before = held.clone();
        held.record(
            &Cycle {
                class: Class::Quit,
                code: "cancelled",
                message: String::new(),
                path: None,
            },
            interval,
        );
        assert_eq!(held, before, "quitting records nothing");
    }
}
