//! humm-whisper: whisper-rs FFI adapter (Metal + CoreML) implementing the
//! `TranscriptionEngine` trait from `humm-core`. This is the sole crate in
//! the workspace permitted to use `unsafe`, and only at the FFI boundary,
//! each occurrence documented with a `// SAFETY:` invariant comment.

mod engine;
mod langdetect;
#[cfg(target_os = "windows")]
mod sleep;
mod words;

pub use engine::{LiveOptions, WhisperEngine};
pub use langdetect::WhisperLangDetector;
#[cfg(target_os = "windows")]
pub use sleep::set_windows_execution_state;
pub use words::{TokenInfo, group_words};
