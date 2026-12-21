//! The parts of looking after the backend process that do not need a running app: its access token, the port it
//! listens on, and how often it may be restarted after a crash. `backend.rs` uses them; the tests below cover them.

use std::fs;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::time::{Duration, Instant};

/// The port the backend has always used, which scripts and other programs expect.
pub const PREFERRED_PORT: u16 = 8787;

/// The token every request to the backend must carry, kept in a file only this user can read.
///
/// One per installation rather than one per launch: Settings → API shows it so the user's own scripts can use the
/// engine, and a token that changed at every start would break them. A file that is missing or does not hold a valid
/// token gets a new one.
pub fn load_or_create_token(path: &Path) -> io::Result<String> {
    if let Ok(s) = fs::read_to_string(path) {
        let t = s.trim();
        if is_token(t) {
            return Ok(t.to_string());
        }
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(format!("no random source: {e}")))?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    write_private(path, &token)?;
    Ok(token)
}

/// 64 lowercase hex characters: what `load_or_create_token` writes (safe in a URL and a header as it is).
pub fn is_token(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(unix)]
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    // a file that already existed keeps its old mode through open(): set it again
    f.set_permissions(fs::Permissions::from_mode(0o600))?;
    f.write_all(text.as_bytes())
}

#[cfg(not(unix))]
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    // Windows: the app's local data folder is in the user's profile, which only they (and administrators) can read
    fs::write(path, text)
}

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

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("firevoice-supervise-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_token_is_made_once_and_then_kept() {
        let d = temp("token");
        let p = d.join("nested").join("api-token");
        let a = load_or_create_token(&p).unwrap();
        assert!(is_token(&a), "{a}");
        assert_eq!(load_or_create_token(&p).unwrap(), a);
        assert_eq!(fs::read_to_string(&p).unwrap(), a);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn a_damaged_token_file_gets_a_new_token() {
        let d = temp("damaged");
        fs::create_dir_all(&d).unwrap();
        let p = d.join("api-token");
        fs::write(&p, "not a token").unwrap();
        let t = load_or_create_token(&p).unwrap();
        assert!(is_token(&t));
        // surrounding whitespace (an editor's newline) is not damage
        fs::write(&p, format!("{t}\n")).unwrap();
        assert_eq!(load_or_create_token(&p).unwrap(), t);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn two_installations_get_different_tokens() {
        let d = temp("unique");
        let a = load_or_create_token(&d.join("a")).unwrap();
        let b = load_or_create_token(&d.join("b")).unwrap();
        assert_ne!(a, b);
        let _ = fs::remove_dir_all(d);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_the_token() {
        use std::os::unix::fs::PermissionsExt;
        let d = temp("mode");
        fs::create_dir_all(&d).unwrap();
        let p = d.join("api-token");
        fs::write(&p, "old").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
        load_or_create_token(&p).unwrap();
        assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn token_shape() {
        assert!(is_token(&"a1".repeat(32)));
        assert!(!is_token(&"A1".repeat(32)));
        assert!(!is_token(&"a1".repeat(31)));
        assert!(!is_token(&"g1".repeat(32)));
    }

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
