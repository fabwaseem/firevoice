//! The parts of looking after the backend process that do not need a running app: the port it listens
//! on, and how often it may be restarted after a crash. `backend.rs` uses them; the tests below cover them.

use std::net::{Ipv4Addr, TcpListener};
use std::time::{Duration, Instant};

/// The port the backend has always used, which scripts and other programs expect.
pub const PREFERRED_PORT: u16 = 8787;

/// The port to start the backend on: `preferred` when nothing listens there, otherwise one the system has free.
/// A program already on 8787 (another server, or a FireVoice backend left over from a crash) no longer stops FireVoice
/// from starting.
pub fn choose_port(preferred: u16) -> u16 {
    if TcpListener::bind((Ipv4Addr::LOCALHOST, preferred)).is_ok() {
        return preferred;
    }
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|l| l.local_addr()).map(|a| a.port()).unwrap_or(preferred)
}

/// How many times a backend that crashed is started again: at most `MAX` times in `WINDOW`, waiting a little longer
/// each time. A backend that keeps crashing is left stopped, so the app can say so and show its log, instead of
/// restarting forever.
#[derive(Debug, Default)]
pub struct RestartBudget {
    recent: Vec<Instant>,
}

impl RestartBudget {
    pub const MAX: usize = 3;
    pub const WINDOW: Duration = Duration::from_secs(10 * 60);
    const DELAYS: [Duration; RestartBudget::MAX] = [Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(10)];

    /// How long to wait before the next restart, or None when the budget is spent. Counts the restart.
    pub fn next_delay(&mut self, now: Instant) -> Option<Duration> {
        self.recent.retain(|t| now.saturating_duration_since(*t) < Self::WINDOW);
        let n = self.recent.len();
        if n >= Self::MAX {
            return None;
        }
        self.recent.push(now);
        Some(Self::DELAYS[n])
    }

    /// Restarts counted in the current window.
    pub fn used(&self) -> usize {
        self.recent.len()
    }

    /// The user started the backend again themselves: it gets a full budget.
    pub fn reset(&mut self) {
        self.recent.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_preferred_port_is_used_and_a_taken_one_is_not() {
        let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let taken = held.local_addr().unwrap().port();
        let other = choose_port(taken);
        assert_ne!(other, taken);
        assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, other)).is_ok());
        drop(held);
        assert_eq!(choose_port(taken), taken);
    }

    #[test]
    fn restarts_wait_longer_each_time_and_stop_after_three() {
        let t0 = Instant::now();
        let mut b = RestartBudget::default();
        assert_eq!(b.next_delay(t0), Some(Duration::from_secs(1)));
        assert_eq!(b.next_delay(t0 + Duration::from_secs(5)), Some(Duration::from_secs(3)));
        assert_eq!(b.next_delay(t0 + Duration::from_secs(20)), Some(Duration::from_secs(10)));
        assert_eq!(b.next_delay(t0 + Duration::from_secs(60)), None);
        assert_eq!(b.used(), 3);
    }

    #[test]
    fn old_crashes_stop_counting() {
        let t0 = Instant::now();
        let mut b = RestartBudget::default();
        for _ in 0..RestartBudget::MAX {
            b.next_delay(t0).unwrap();
        }
        assert_eq!(b.next_delay(t0 + RestartBudget::WINDOW - Duration::from_secs(1)), None);
        // ten minutes on, the earlier crashes no longer count: the first delay again
        assert_eq!(b.next_delay(t0 + RestartBudget::WINDOW + Duration::from_secs(1)), Some(Duration::from_secs(1)));
    }

    #[test]
    fn a_reset_gives_a_full_budget() {
        let t0 = Instant::now();
        let mut b = RestartBudget::default();
        for _ in 0..RestartBudget::MAX {
            b.next_delay(t0).unwrap();
        }
        b.reset();
        assert_eq!(b.next_delay(t0), Some(Duration::from_secs(1)));
    }
}
