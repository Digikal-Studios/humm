//! GigaAM Multilingual-v2 INT8 transcription on ONNX Runtime CPU.
//!
//! Ported from Buzz `buzz/plugins/gigaam/runtime.py`.

use std::path::Path;

use humm_core::error::EngineError;
use ort::session::Session;
use ort::value::Tensor;
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use sentencepiece_rs::SentencePieceProcessor;

use crate::model::LANGUAGES;
use crate::npy::npz_f32;

const SAMPLE_RATE: usize = 16_000;

/// Loaded Multilingual-v2 RNNT snapshot.
pub struct MultilingualRnnt {
    encoder: Session,
    advance: Session,
    encoder_inputs: Vec<String>,
    tokenizer: SentencePieceProcessor,
    window: Vec<f32>,
    filterbank: Vec<f32>,
    n_fft: usize,
    win_length: usize,
    hop_length: usize,
    n_mels: usize,
    language_vector: Vec<f32>,
    languages: Vec<String>,
    slots: usize,
    head: usize,
}

impl MultilingualRnnt {
    /// Loads encoder, decoder, tokenizer, and mel filters from `package`.
    pub fn load(package: &Path, language: Option<&str>, threads: u32) -> Result<Self, EngineError> {
        let manifest: serde_json::Value = read_json(&package.join("manifest.json"))?;
        let config: serde_json::Value = read_json(&package.join("config.json"))?;
        let cfg = config
            .get("cfg")
            .ok_or_else(|| load_err(package, "config.json is missing cfg"))?;
        let prefix = manifest
            .get("model_name")
            .and_then(|value| value.as_str())
            .ok_or_else(|| load_err(package, "manifest.json is missing model_name"))?;
        let head_order = manifest
            .get("head_order")
            .and_then(|value| value.as_array())
            .ok_or_else(|| load_err(package, "manifest.json is missing head_order"))?;
        let head = head_order
            .iter()
            .position(|value| value.as_str() == Some("e2e"))
            .ok_or_else(|| load_err(package, "manifest.json has no e2e head"))?;
        let preprocessor = cfg
            .get("preprocessor")
            .ok_or_else(|| load_err(package, "config.json is missing preprocessor"))?;
        let sample_rate = preprocessor
            .get("sample_rate")
            .and_then(|value| value.as_u64())
            .unwrap_or(0);
        if sample_rate != SAMPLE_RATE as u64 {
            return Err(load_err(
                package,
                "Expected a GigaAM Multilingual-v2 16 kHz snapshot.",
            ));
        }
        let conditioning = cfg
            .get("language_conditioning")
            .ok_or_else(|| load_err(package, "config.json is missing language_conditioning"))?;
        let mut languages = vec!["auto".to_string()];
        if let Some(list) = conditioning
            .get("languages")
            .and_then(|value| value.as_array())
        {
            for item in list {
                if let Some(code) = item.as_str() {
                    languages.push(code.to_string());
                }
            }
        }
        let mut language = language.unwrap_or("").trim().to_ascii_lowercase();
        if language.is_empty() {
            language = "auto".to_string();
        }
        if language == "kz" {
            language = "kk".to_string();
        }
        let Some(index) = languages.iter().position(|code| code == &language) else {
            return Err(EngineError::Inference {
                detail: format!(
                    "GigaAM does not support language '{language}'. Choose from {}.",
                    languages.join(", ")
                ),
            });
        };
        let slots = conditioning
            .get("num_slots")
            .and_then(|value| value.as_u64())
            .unwrap_or(32) as usize;
        let mut language_vector = vec![0.0f32; slots];
        if index < slots {
            language_vector[index] = 1.0;
        }
        let _ = LANGUAGES;

        let mel_bytes = std::fs::read(package.join(format!("{prefix}_mel.npz")))
            .map_err(|err| load_err(package, &err.to_string()))?;
        let (window_shape, window) =
            npz_f32(&mel_bytes, "window").map_err(|err| load_err(package, &err))?;
        let (fb_shape, filterbank) =
            npz_f32(&mel_bytes, "filterbank").map_err(|err| load_err(package, &err))?;
        let _ = (window_shape, fb_shape);

        let tokenizer_bytes = std::fs::read(package.join(format!("{prefix}_e2e_tokenizer.model")))
            .map_err(|err| load_err(package, &err.to_string()))?;
        let tokenizer = SentencePieceProcessor::from_serialized_model(&tokenizer_bytes)
            .map_err(|err| load_err(package, &err.to_string()))?;

        let encoder = onnx_session(
            &package.join(format!("{prefix}_encoder.int8.onnx")),
            threads,
        )?;
        let encoder_inputs = encoder
            .inputs()
            .iter()
            .map(|input| input.name().to_string())
            .collect();
        let advance = onnx_session(&package.join(format!("{prefix}_advance.onnx")), threads)?;

        Ok(Self {
            encoder,
            advance,
            encoder_inputs,
            tokenizer,
            window,
            filterbank,
            n_fft: preprocessor
                .get("n_fft")
                .and_then(|value| value.as_u64())
                .unwrap_or(320) as usize,
            win_length: preprocessor
                .get("win_length")
                .and_then(|value| value.as_u64())
                .unwrap_or(320) as usize,
            hop_length: preprocessor
                .get("hop_length")
                .and_then(|value| value.as_u64())
                .unwrap_or(160) as usize,
            n_mels: preprocessor
                .get("features")
                .and_then(|value| value.as_u64())
                .unwrap_or(64) as usize,
            language_vector,
            languages,
            slots,
            head,
        })
    }

    /// Updates the language conditioning vector without reloading ONNX.
    pub fn set_language(&mut self, language: Option<&str>) -> Result<(), EngineError> {
        let mut language = language.unwrap_or("").trim().to_ascii_lowercase();
        if language.is_empty() {
            language = "auto".to_string();
        }
        if language == "kz" {
            language = "kk".to_string();
        }
        let Some(index) = self.languages.iter().position(|code| code == &language) else {
            return Err(EngineError::Inference {
                detail: format!(
                    "GigaAM does not support language '{language}'. Choose from {}.",
                    self.languages.join(", ")
                ),
            });
        };
        self.language_vector.fill(0.0);
        if index < self.slots {
            self.language_vector[index] = 1.0;
        }
        Ok(())
    }

    /// Transcribes at most 30 s of mono float32 16 kHz audio.
    pub fn transcribe(&mut self, audio: &[f32]) -> Result<String, EngineError> {
        let features = self.features(audio);
        let frames = features.len() / self.n_mels.max(1);
        let features_tensor = Tensor::from_array(([1usize, self.n_mels, frames], features))
            .map_err(|err| infer_err(&err.to_string()))?;
        let lengths_tensor = Tensor::from_array(([1usize], vec![frames as i64]))
            .map_err(|err| infer_err(&err.to_string()))?;
        let language_tensor = Tensor::from_array((
            [1usize, self.language_vector.len()],
            self.language_vector.clone(),
        ))
        .map_err(|err| infer_err(&err.to_string()))?;

        let encoder_inputs = ort::inputs![
            self.encoder_inputs[0].as_str() => features_tensor,
            self.encoder_inputs[1].as_str() => lengths_tensor,
            self.encoder_inputs[2].as_str() => language_tensor,
        ];
        let encoder_outputs = self
            .encoder
            .run(encoder_inputs)
            .map_err(|err| infer_err(&err.to_string()))?;
        let (len_shape, lengths) = encoder_outputs[0]
            .try_extract_tensor::<i64>()
            .map_err(|err| infer_err(&err.to_string()))?;
        let (proj_shape, projected) = encoder_outputs[1]
            .try_extract_tensor::<f32>()
            .map_err(|err| infer_err(&err.to_string()))?;
        let projected_dims: Vec<usize> = proj_shape.iter().map(|dim| *dim as usize).collect();
        let length_dims: Vec<usize> = len_shape.iter().map(|dim| *dim as usize).collect();
        let projected_tensor = Tensor::from_array((projected_dims, projected.to_vec()))
            .map_err(|err| infer_err(&err.to_string()))?;
        let length_tensor = Tensor::from_array((length_dims, lengths.to_vec()))
            .map_err(|err| infer_err(&err.to_string()))?;
        let advance_outputs = self
            .advance
            .run(ort::inputs![
                "projected" => projected_tensor,
                "lengths" => length_tensor,
            ])
            .map_err(|err| infer_err(&err.to_string()))?;
        let (token_shape, tokens) = advance_outputs[0]
            .try_extract_tensor::<i64>()
            .map_err(|err| infer_err(&err.to_string()))?;
        let ids = select_head_tokens(token_shape, tokens, self.head);
        let text = self
            .tokenizer
            .decode_ids(&ids)
            .map_err(|err| infer_err(&err.to_string()))?;
        Ok(text.trim().to_string())
    }

    fn features(&self, audio: &[f32]) -> Vec<f32> {
        let mut samples = audio.to_vec();
        let missing = self.win_length.saturating_sub(samples.len())
            + (self.win_length.saturating_sub(samples.len()) % self.hop_length.max(1));
        if missing > 0 && samples.len() < self.win_length {
            samples.resize(samples.len() + missing, 0.0);
        } else if samples.len() >= self.win_length {
            let extra = (samples.len() - self.win_length) % self.hop_length.max(1);
            if extra != 0 {
                samples.resize(samples.len() + (self.hop_length - extra), 0.0);
            }
        }
        if samples.len() < self.win_length {
            samples.resize(self.win_length, 0.0);
        }
        let frames = 1 + (samples.len() - self.win_length) / self.hop_length.max(1);
        let bins = self.n_fft / 2 + 1;
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(self.n_fft);
        let mut spectrum = vec![Complex::new(0.0, 0.0); self.n_fft];
        let mut features = vec![0.0f32; self.n_mels * frames];
        for frame in 0..frames {
            let start = frame * self.hop_length;
            for slot in spectrum.iter_mut().take(self.n_fft) {
                *slot = Complex::new(0.0, 0.0);
            }
            for i in 0..self.win_length {
                let window = self.window.get(i).copied().unwrap_or(1.0);
                spectrum[i] = Complex::new(samples[start + i] * window, 0.0);
            }
            fft.process(&mut spectrum);
            for mel in 0..self.n_mels {
                let mut power = 0.0f32;
                for (bin, value) in spectrum.iter().enumerate().take(bins) {
                    let mag = value.re * value.re + value.im * value.im;
                    let weight = self
                        .filterbank
                        .get(bin * self.n_mels + mel)
                        .copied()
                        .or_else(|| self.filterbank.get(mel * bins + bin).copied())
                        .unwrap_or(0.0);
                    power += mag * weight;
                }
                features[mel * frames + frame] = power.clamp(1e-9, 1e9).ln();
            }
        }
        features
    }
}

fn select_head_tokens(shape: &ort::value::Shape, tokens: &[i64], head: usize) -> Vec<usize> {
    // Buzz: `row = tokens[:, self.head, 0]` then `row[row >= 0]`.
    let dims: Vec<usize> = shape.iter().map(|dim| *dim as usize).collect();
    if dims.len() == 3 {
        let heads = dims[1];
        let time = dims[2];
        let mut ids = Vec::new();
        for t in 0..time {
            let index = head.min(heads.saturating_sub(1)) * time + t;
            if let Some(value) = tokens.get(index)
                && *value >= 0
            {
                ids.push(*value as usize);
            }
        }
        return ids;
    }
    tokens
        .iter()
        .copied()
        .filter(|value| *value >= 0)
        .map(|value| value as usize)
        .collect()
}

fn onnx_session(path: &Path, threads: u32) -> Result<Session, EngineError> {
    let builder = Session::builder().map_err(|err| load_err(path, &err.to_string()))?;
    let builder = builder
        .with_intra_threads(threads.max(1) as usize)
        .map_err(|err| load_err(path, &err.to_string()))?;
    let builder = builder
        .with_inter_threads(1)
        .map_err(|err| load_err(path, &err.to_string()))?;
    let mut builder = builder
        .with_config_entry("session.intra_op.allow_spinning", "0")
        .map_err(|err| load_err(path, &err.to_string()))?;
    builder
        .commit_from_file(path)
        .map_err(|err| load_err(path, &err.to_string()))
}

fn read_json(path: &Path) -> Result<serde_json::Value, EngineError> {
    let text = std::fs::read_to_string(path).map_err(|err| load_err(path, &err.to_string()))?;
    serde_json::from_str(&text).map_err(|err| load_err(path, &err.to_string()))
}

fn load_err(path: &Path, detail: &str) -> EngineError {
    EngineError::ModelLoad {
        path: path.to_path_buf(),
        detail: detail.to_string(),
    }
}

fn infer_err(detail: &str) -> EngineError {
    EngineError::Inference {
        detail: detail.to_string(),
    }
}
