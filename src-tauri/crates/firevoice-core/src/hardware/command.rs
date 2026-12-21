//! Running a system tool for its output, without ever hanging on it and without a console window flashing up.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The tool's standard output when it ran and succeeded within `timeout`; None otherwise (not installed, failed, or
/// killed for taking too long).
pub fn output(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    // read on another thread: a tool that fills the pipe would otherwise never exit
    let reader = std::thread::spawn(move || {
        let mut bytes = vec![];
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let bytes = reader.join().ok()?;
    status.filter(|s| s.success()).map(|_| String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_that_is_not_installed_is_just_no_output() {
        assert!(output("firevoice-no-such-tool", &[], Duration::from_secs(1)).is_none());
    }

    #[test]
    fn a_tool_that_takes_too_long_is_stopped() {
        let started = Instant::now();
        let out = if cfg!(windows) {
            output("ping", &["-n", "20", "127.0.0.1"], Duration::from_millis(300))
        } else {
            output("sleep", &["20"], Duration::from_millis(300))
        };
        assert!(out.is_none());
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
