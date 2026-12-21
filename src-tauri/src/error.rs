//! The one error every command returns to the window: what kind of failure it is, and a message a person can read.
//!
//! The window receives it as `{ kind, message }` (`src/lib/bindings/CommandError.ts`) and turns it into a
//! `ShellError` (`src/lib/ipc.ts`), so code that shows `String(e)` or `e.message` keeps showing the message.

use serde::Serialize;
use ts_rs::TS;

/// What went wrong, as far as the window needs to know to decide what to offer.
#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorKind {
    /// The request itself is wrong: an unknown page, a value that is not allowed.
    InvalidInput,
    /// This copy of FireVoice or this computer cannot do it (no bundled voice engine, an unsupported system).
    Unsupported,
    /// Something else must finish first (a setup that is running).
    Busy,
    /// FireVoice's server or the release server could not be reached.
    Offline,
    /// FireVoice's server answered with a refusal or an error.
    Server,
    /// Anything that failed on this computer: a file, a process, a download.
    Failed,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[ts(export)]
pub struct CommandError {
    pub kind: ErrorKind,
    /// Written for the person using FireVoice.
    pub message: String,
}

impl CommandError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        CommandError { kind, message: message.into() }
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidInput, message)
    }
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Unsupported, message)
    }
    pub fn busy(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Busy, message)
    }
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

/// The many helpers that fail with a message (file and process errors) fail as `Failed`.
impl From<String> for CommandError {
    fn from(message: String) -> Self {
        Self::new(ErrorKind::Failed, message)
    }
}

impl From<&str> for CommandError {
    fn from(message: &str) -> Self {
        Self::new(ErrorKind::Failed, message)
    }
}

pub type CommandResult<T> = Result<T, CommandError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_receives_kind_and_message() {
        let e = CommandError::busy("Setup is already running.");
        assert_eq!(serde_json::to_value(&e).unwrap(), serde_json::json!({ "kind": "busy", "message": "Setup is already running." }));
        let e: CommandError = "disk full".into();
        assert_eq!(serde_json::to_value(&e).unwrap()["kind"], "failed");
        assert_eq!(e.to_string(), "disk full");
    }
}
