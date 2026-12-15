//! Lifetime management for a running scrcpy child process.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use async_channel::Sender;

use crate::backend::{self, BackendEvent, LogLevel};
use crate::scrcpy::CommandSpec;

/// Handle kept by the UI while scrcpy is running.
///
/// The child itself is owned by a waiter thread (which reaps it and reports
/// `SessionExited`); the UI only needs the PID to send SIGTERM/SIGKILL.
pub struct SessionHandle {
    pid: i32,
    alive: Arc<AtomicBool>,
}

impl SessionHandle {
    pub fn pid(&self) -> i32 {
        self.pid
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Gracefully terminate scrcpy, escalating to SIGKILL after two seconds.
    pub fn stop(&self, tx: Sender<BackendEvent>) {
        if !self.is_alive() {
            return;
        }

        backend::send_log(
            &tx,
            LogLevel::Warn,
            format!("[castdroid] sending SIGTERM to scrcpy (pid {})", self.pid),
        );
        unsafe {
            libc::kill(self.pid, libc::SIGTERM);
        }

        let pid = self.pid;
        let alive = Arc::clone(&self.alive);
        let tx = tx;
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(2));
            if alive.load(Ordering::SeqCst) {
                backend::send_log(
                    &tx,
                    LogLevel::Warn,
                    format!("[castdroid] scrcpy did not exit; sending SIGKILL (pid {pid})"),
                );
                unsafe {
                    libc::kill(pid, libc::SIGKILL);
                }
            }
        });
    }
}

/// Spawn scrcpy, stream its output, and return a stoppable handle.
pub fn start_session(spec: CommandSpec, tx: Sender<BackendEvent>) -> Result<SessionHandle, String> {
    let mut child = backend::spawn_streaming(&spec, "scrcpy", &tx)?;
    let pid = child.id() as i32;
    let alive = Arc::new(AtomicBool::new(true));
    let waiter_alive = Arc::clone(&alive);

    thread::spawn(move || {
        let status = child.wait();
        waiter_alive.store(false, Ordering::SeqCst);
        let (code, signal) = match status {
            Ok(status) => {
                use std::os::unix::process::ExitStatusExt;
                (status.code(), status.signal())
            }
            Err(_) => (None, None),
        };
        let _ = tx.send_blocking(BackendEvent::SessionExited { code, signal });
    });

    Ok(SessionHandle { pid, alive })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for_exit(rx: &async_channel::Receiver<BackendEvent>) -> (Option<i32>, Option<i32>) {
        loop {
            if let BackendEvent::SessionExited { code, signal } = rx.recv_blocking().expect("event")
            {
                return (code, signal);
            }
        }
    }

    #[test]
    fn streams_output_and_reports_exit() {
        let (tx, rx) = async_channel::unbounded();
        let spec = CommandSpec::new("sh")
            .arg("-c")
            .arg("echo hello; echo err >&2; exit 0");
        let handle = start_session(spec, tx).expect("spawn session");
        assert!(handle.pid() > 0);
        let (code, _) = wait_for_exit(&rx);
        assert_eq!(code, Some(0));
    }

    #[test]
    fn stop_sends_sigterm() {
        let (tx, rx) = async_channel::unbounded();
        let spec = CommandSpec::new("sh").arg("-c").arg("sleep 30");
        let handle = start_session(spec, tx.clone()).expect("spawn session");
        handle.stop(tx);
        let (code, signal) = wait_for_exit(&rx);
        assert!(
            signal == Some(libc::SIGTERM) || code.is_some(),
            "expected SIGTERM or an exit code, got code={code:?} signal={signal:?}"
        );
    }
}
