//! Windows sleep assertion via `SetThreadExecutionState`.
//!
//! Lives in `humm-whisper` because that is the only workspace crate allowed
//! to use `unsafe`. The GUI sleep inhibitor calls this safe wrapper.

/// Holds or releases the Windows system-required execution state.
///
/// # Errors
///
/// Returns an error when the OS rejects the request.
#[cfg(target_os = "windows")]
pub fn set_windows_execution_state(acquire: bool) -> std::io::Result<()> {
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }
    let flags = if acquire {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: `SetThreadExecutionState` is a kernel32 FFI call with a plain
    // flag bitmask and no pointers. A zero return means the OS refused it.
    let result = unsafe { SetThreadExecutionState(flags) };
    if result == 0 {
        Err(std::io::Error::other("SetThreadExecutionState failed"))
    } else {
        Ok(())
    }
}
