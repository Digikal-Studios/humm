//! Prevent system sleep while transcriptions are queued.
//!
//! Ported from Buzz `buzz/sleep_inhibitor.py`. Linux is a no-op backend.

#[cfg(target_os = "macos")]
use std::process::{Child, Command};

/// Holds a platform sleep assertion while the queue is busy.
pub struct SleepInhibitor {
    enabled: bool,
    busy: bool,
    active: bool,
    #[cfg(target_os = "macos")]
    child: Option<Child>,
}

impl SleepInhibitor {
    /// Creates an inhibitor. `enabled` is the Preferences checkbox.
    pub fn new(enabled: bool) -> Self {
        SleepInhibitor {
            enabled,
            busy: false,
            active: false,
            #[cfg(target_os = "macos")]
            child: None,
        }
    }

    /// Updates whether any transcription is queued or running.
    pub fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
        self.sync();
    }

    /// Updates the preference.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.sync();
    }

    /// Releases any held assertion.
    pub fn close(&mut self) {
        self.busy = false;
        self.sync();
    }

    fn sync(&mut self) {
        let should_be_active = self.enabled && self.busy;
        if should_be_active == self.active {
            return;
        }
        let result = if should_be_active {
            self.acquire()
        } else {
            self.release()
        };
        if let Err(err) = result {
            log::error!("Failed to update the system sleep assertion: {err}");
            return;
        }
        self.active = should_be_active;
    }

    fn acquire(&mut self) -> std::io::Result<()> {
        #[cfg(target_os = "macos")]
        {
            self.child = Some(
                Command::new("caffeinate")
                    .args(["-i", "-w", &std::process::id().to_string()])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()?,
            );
        }
        #[cfg(target_os = "windows")]
        {
            humm_whisper::set_windows_execution_state(true)?;
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = self;
        }
        Ok(())
    }

    fn release(&mut self) -> std::io::Result<()> {
        #[cfg(target_os = "macos")]
        {
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        #[cfg(target_os = "windows")]
        {
            humm_whisper::set_windows_execution_state(false)?;
        }
        Ok(())
    }
}

impl Drop for SleepInhibitor {
    fn drop(&mut self) {
        self.close();
    }
}
