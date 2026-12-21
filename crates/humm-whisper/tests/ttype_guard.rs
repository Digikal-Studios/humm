//! CVE-2026-110810: whisper.cpp 1.8.3 indexes `type_traits` with the file's
//! `ttype` and does not range-check it. `vendor/whisper-rs-sys/build.rs`
//! inserts the upstream 1.9.5 check (`ttype < 0 || ttype >= GGML_TYPE_COUNT`)
//! on both weight loops before that index.
//!
//! These tests load crafted files through the real vendored loader. A bad
//! `ttype` must come back as a failed load whose log says `invalid ttype`.
//! The unpatched loop never prints that line: once the tensor name and shape
//! match, it calls `ggml_type_size` on the raw id. Dropping the guard makes
//! this test fail (the log assertion, or an abort if the bad index faults).
//! An in-range `ttype` and an empty ASR model still get past the guard.

use std::ffi::{CStr, c_void};
use std::os::raw::c_char;
use std::path::Path;
use std::sync::Mutex;

use tempfile::NamedTempFile;
use whisper_rs::whisper_rs_sys::ggml_log_level;
use whisper_rs::{
    WhisperContext, WhisperContextParameters, WhisperError, WhisperVadContext,
    WhisperVadContextParams, set_log_callback,
};

const GGML_MAGIC: i32 = 0x6767_6d6c;
/// `GGML_TYPE_F32` in this ggml. In range.
const TTYPE_F32: i32 = 0;
/// `GGML_TYPE_COUNT` in this ggml. First out-of-range id.
const TTYPE_PAST_COUNT: i32 = 40;

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG: Mutex<String> = Mutex::new(String::new());

unsafe extern "C" fn capture_log(_level: ggml_log_level, text: *const c_char, _user: *mut c_void) {
    if text.is_null() {
        return;
    }
    let Ok(text) = unsafe { CStr::from_ptr(text) }.to_str() else {
        return;
    };
    if let Ok(mut log) = LOG.lock() {
        log.push_str(text);
    }
}

fn with_log<T>(load: impl FnOnce() -> T) -> (T, String) {
    let _guard = LOG_LOCK.lock().expect("log lock");
    LOG.lock().expect("log buffer").clear();
    unsafe {
        set_log_callback(Some(capture_log), std::ptr::null_mut());
    }
    let value = load();
    let text = LOG.lock().expect("log buffer").clone();
    (value, text)
}

fn push_i32(buf: &mut Vec<u8>, value: i32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn tensor_record(buf: &mut Vec<u8>, name: &str, n_dims: i32, ne0: i32, ttype: i32) {
    push_i32(buf, n_dims);
    push_i32(buf, name.len() as i32);
    push_i32(buf, ttype);
    push_i32(buf, ne0);
    buf.extend_from_slice(name.as_bytes());
    // One f32, so an in-range F32 tensor of length 1 can be copied.
    buf.extend_from_slice(&0f32.to_le_bytes());
}

/// Header that reaches the ASR weight loop. Dimensions are 1 and there are
/// no layers, so the created tensors stay tiny. `ftype` 0 is `GGML_FTYPE_ALL_F32`,
/// which `ggml_ftype_to_ggml_type` accepts. `n_text_state` equals `n_audio_state`
/// because 1.8.3 asserts that.
fn asr_header() -> Vec<u8> {
    let mut buf = Vec::new();
    push_i32(&mut buf, GGML_MAGIC);
    for value in [1, 1, 1, 1, 0, 1, 1, 1, 0, 1, 0] {
        push_i32(&mut buf, value);
    }
    // Mel filters: empty.
    push_i32(&mut buf, 0);
    push_i32(&mut buf, 0);
    // Vocab: empty. The hparams vocab size above is 1; the loader fills the gap.
    push_i32(&mut buf, 0);
    buf
}

/// Header that reaches the VAD weight loop. The loader indexes encoder slots
/// 0..3 unconditionally, so there are four layers of size 1.
fn vad_header() -> Vec<u8> {
    let mut buf = Vec::new();
    push_i32(&mut buf, GGML_MAGIC);
    push_i32(&mut buf, 0); // model-type string length
    push_i32(&mut buf, 0); // major
    push_i32(&mut buf, 0); // minor
    push_i32(&mut buf, 0); // patch
    push_i32(&mut buf, 1); // n_window
    push_i32(&mut buf, 1); // n_context
    push_i32(&mut buf, 4); // n_encoder_layers
    for _ in 0..4 {
        push_i32(&mut buf, 1); // in channels
        push_i32(&mut buf, 1); // out channels
        push_i32(&mut buf, 1); // kernel
    }
    push_i32(&mut buf, 1); // lstm input
    push_i32(&mut buf, 1); // lstm hidden
    push_i32(&mut buf, 1); // final conv in
    push_i32(&mut buf, 1); // final conv out
    buf
}

fn write_model(bytes: &[u8]) -> NamedTempFile {
    let mut file = NamedTempFile::new().expect("temp model");
    std::io::Write::write_all(&mut file, bytes).expect("write model");
    file
}

fn load_asr(path: &Path) -> Result<WhisperContext, WhisperError> {
    let mut params = WhisperContextParameters::new();
    params.use_gpu(false);
    WhisperContext::new_with_params(path, params)
}

fn load_vad(path: &Path) -> Result<WhisperVadContext, WhisperError> {
    let mut params = WhisperVadContextParams::new();
    params.set_n_threads(1);
    params.set_use_gpu(false);
    WhisperVadContext::new(path.to_str().expect("temp path is utf-8"), params)
}

fn asr_with_ttype(ttype: i32) -> Vec<u8> {
    let mut buf = asr_header();
    // 1-d bias, ne[0] = n_audio_state = 1. The other ne[] slots stay 1,
    // which is what a 1-d ggml tensor stores.
    tensor_record(&mut buf, "encoder.ln_post.bias", 1, 1, ttype);
    buf
}

fn vad_with_ttype(ttype: i32) -> Vec<u8> {
    let mut buf = vad_header();
    tensor_record(&mut buf, "_model.encoder.0.reparam_conv.bias", 1, 1, ttype);
    buf
}

#[test]
fn out_of_range_and_negative_ttype_fail_on_both_loaders() {
    for ttype in [TTYPE_PAST_COUNT, -1] {
        let asr = write_model(&asr_with_ttype(ttype));
        let (result, log) = with_log(|| load_asr(asr.path()));
        assert!(result.is_err(), "ASR ttype {ttype} loaded; log:\n{log}");
        assert!(
            log.contains("invalid ttype"),
            "ASR ttype {ttype} was not rejected by the ttype guard.\n\
             Without that guard this file reaches ggml_type_size.\n{log}"
        );

        let vad = write_model(&vad_with_ttype(ttype));
        let (result, log) = with_log(|| load_vad(vad.path()));
        assert!(result.is_err(), "VAD ttype {ttype} loaded; log:\n{log}");
        assert!(
            log.contains("invalid ttype"),
            "VAD ttype {ttype} was not rejected by the ttype guard.\n\
             Without that guard this file reaches ggml_type_size.\n{log}"
        );
    }
}

#[test]
fn in_range_ttype_passes_the_guard_and_an_empty_asr_model_loads() {
    let asr = write_model(&asr_with_ttype(TTYPE_F32));
    let (result, log) = with_log(|| load_asr(asr.path()));
    assert!(
        result.is_err(),
        "a one-tensor ASR file should still fail closed for the missing weights"
    );
    assert!(
        !log.contains("invalid ttype"),
        "in-range F32 ttype was rejected:\n{log}"
    );
    assert!(
        log.contains("not all tensors loaded"),
        "in-range F32 ttype did not get past the guard into the weight check:\n{log}"
    );

    let empty = write_model(&asr_header());
    let (result, log) = with_log(|| load_asr(empty.path()));
    assert!(
        result.is_ok(),
        "empty ASR model (the loader's own no-tensor test path) failed:\n{log}"
    );

    let vad = write_model(&vad_with_ttype(TTYPE_F32));
    let (result, log) = with_log(|| load_vad(vad.path()));
    assert!(
        result.is_err(),
        "a one-tensor VAD file should still fail closed for the missing weights"
    );
    assert!(
        !log.contains("invalid ttype"),
        "in-range VAD F32 ttype was rejected:\n{log}"
    );
    assert!(
        log.contains("not all tensors loaded"),
        "in-range VAD F32 ttype did not get past the guard into the weight check:\n{log}"
    );
}
