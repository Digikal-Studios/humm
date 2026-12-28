//! humm domain library: domain types, boundary traits, export writers, model
//! registry/downloader, and the transcription pipeline. Zero UI/adapter
//! dependencies; adapters implement the traits defined here.
#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod abort;
pub mod boundary;
pub mod cancel;
pub mod diarize;
pub mod domain;
pub mod env;
pub mod error;
pub mod export;
pub mod folderwatch;
pub mod format;
pub mod http;
pub mod instance;
pub mod language;
pub mod live;
pub mod models;
pub mod openai;
pub mod paths;
pub mod pipeline;
pub mod platform;
pub mod postproc;
pub mod queue;
pub mod regroup;
pub mod resize;
pub mod secrets;
pub mod settings;
pub mod speaker_transcript;
pub mod telemetry;
pub mod update;
pub mod viewer;
pub mod wav;
