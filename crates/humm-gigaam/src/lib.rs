//! GigaAM Multilingual-v2 transcription engine (Buzz bundled plugin
//! `buzz/plugins/gigaam`). ONNX Runtime CPU inference lives in this adapter
//! crate; `humm-core` only sees [`humm_core::boundary::TranscriptionEngine`].

mod chunk;
mod model;
mod npy;
mod runtime;

use std::path::{Path, PathBuf};

use humm_core::boundary::{EngineCaps, EngineOptions, Pcm, SegmentSink, TranscriptionEngine};
use humm_core::cancel::CancelToken;
use humm_core::domain::{Millis, Segment};
use humm_core::error::EngineError;

pub use model::{
    GigaAmDownloadProgress, LANGUAGES, MODEL_ID, REPO_ID, REVISION, SIZE_MB, cached_snapshot,
    download_snapshot, snapshot_dir,
};
pub use runtime::MultilingualRnnt;

/// File and live GigaAM engine.
pub struct GigaAmEngine {
    model: MultilingualRnnt,
    max_segment_seconds: u32,
}

impl GigaAmEngine {
    /// Loads a verified snapshot directory.
    pub fn load(
        snapshot: &Path,
        language: Option<&str>,
        threads: u32,
        max_segment_seconds: u32,
    ) -> Result<Self, EngineError> {
        let model = MultilingualRnnt::load(snapshot, language, threads.max(1))?;
        Ok(Self {
            model,
            max_segment_seconds: max_segment_seconds.clamp(10, 30),
        })
    }

    /// Updates the language conditioning vector without reloading ONNX.
    pub fn set_language(&mut self, language: Option<&str>) -> Result<(), EngineError> {
        self.model.set_language(language)
    }

    /// Transcribes one live chunk, splitting anything longer than 30 s.
    pub fn transcribe_live(&mut self, samples: &[f32]) -> Result<String, EngineError> {
        let max_samples = 30 * 16_000;
        let mut texts = Vec::new();
        for chunk in samples.chunks(max_samples) {
            if chunk.iter().any(|sample| *sample != 0.0) {
                let text = self.model.transcribe(chunk)?;
                if !text.is_empty() {
                    texts.push(text);
                }
            }
        }
        Ok(texts.join(" "))
    }
}

impl TranscriptionEngine for GigaAmEngine {
    fn transcribe(
        &mut self,
        audio: &Pcm,
        _options: &EngineOptions,
        sink: &mut dyn SegmentSink,
        cancel: &CancelToken,
    ) -> Result<(), EngineError> {
        if cancel.is_canceled() {
            return Err(EngineError::Canceled);
        }
        let language = _options.language.map(|language| language.code());
        if language.is_some()
            && let Err(err) = self.model.set_language(language)
        {
            log::warn!("{err}; detecting language instead");
            self.model.set_language(None)?;
        }
        sink.on_progress(0.0);
        let max_samples = (self.max_segment_seconds.clamp(1, 30) as usize) * 16_000;
        let samples = audio.samples();
        let total = samples.len().max(1);
        for piece in chunk::split(samples, max_samples) {
            if cancel.is_canceled() {
                return Err(EngineError::Canceled);
            }
            let clip = &samples[piece.start..piece.end];
            let text = if clip.iter().any(|sample| *sample != 0.0) {
                self.model.transcribe(clip)?
            } else {
                String::new()
            };
            if !text.is_empty() {
                let (start_ms, end_ms) = chunk::segment_bounds(piece.start, clip, &piece.power);
                if end_ms > start_ms {
                    sink.on_segment(Segment {
                        start: Millis(start_ms),
                        end: Millis(end_ms),
                        text,
                        translation: String::new(),
                        speaker: String::new(),
                    });
                }
            }
            sink.on_progress((piece.end as f32 / total as f32).min(1.0));
        }
        sink.on_progress(1.0);
        Ok(())
    }

    fn capabilities(&self) -> EngineCaps {
        EngineCaps {
            word_timestamps: false,
            translate: false,
            vad: false,
        }
    }
}

/// Snapshot path under `model_root`.
pub fn default_snapshot_dir(model_root: &Path) -> PathBuf {
    snapshot_dir(model_root)
}
