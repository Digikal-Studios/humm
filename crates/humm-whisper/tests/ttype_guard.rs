//! Vendored whisper.cpp 1.8.3 reads model-file counts and uses them as
//! allocation sizes and loop limits. `vendor/whisper-rs-sys/build.rs`
//! rejects the ones that can walk off a buffer:
//!
//! - `ttype` outside `0..GGML_TYPE_COUNT` (CVE-2026-110810), both weight loops
//! - `n_fft` other than `1 + WHISPER_N_FFT / 2` (201). The spectrogram worker
//!   sizes `fft_out` to `WHISPER_N_FFT * 8` floats (3200) and reads
//!   `fft_out[2 * j + 1]` for `j < n_fft`. The only check is `assert`, and
//!   this build defines `NDEBUG`, so `n_fft >= 1601` reads past the buffer.
//! - `n_mel` not equal to `n_mels`. The encode copy loops on `filters.n_mel`
//!   into a buffer sized to `hparams.n_mels`; that `assert` is compiled out too.
//! - hparams that become a `vector` size, a tensor dimension, or a divisor
//! - an `ftype` `ggml_ftype_to_ggml_type` would abort on
//! - a vocab count above `hparams.n_vocab` (that count is the token loop limit)
//! - a tensor name length outside `1..=1024`, or a non-positive / overflowing `ne[i]`
//! - VAD model-type length, `n_window`, encoder-layer count, and the Silero
//!   shapes the graph hardcodes
//!
//! Each test loads a crafted file through the real loader and requires the
//! matching `invalid …` log line. An in-range file and Buzz's ggml-tiny stub
//! still get past the guards.

use std::ffi::{CStr, c_void};
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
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
/// `1 + WHISPER_N_FFT / 2` with `WHISPER_N_FFT == 400`.
const N_FFT_OK: i32 = 201;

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

/// `n_vocab`, `n_audio_ctx`, `n_audio_state`, `n_audio_head`, `n_audio_layer`,
/// `n_text_ctx`, `n_text_state`, `n_text_head`, `n_text_layer`, `n_mels`, `ftype`.
fn asr_hparams() -> [i32; 11] {
    [1, 1, 1, 1, 0, 1, 1, 1, 0, 1, 0]
}

fn asr_file(hparams: [i32; 11], n_mel: i32, n_fft: i32, vocab: i32) -> Vec<u8> {
    let mut buf = Vec::new();
    push_i32(&mut buf, GGML_MAGIC);
    for value in hparams {
        push_i32(&mut buf, value);
    }
    push_i32(&mut buf, n_mel);
    push_i32(&mut buf, n_fft);
    // A consistent filter blob, so a value the guard rejects would otherwise
    // be loaded. Skip a product that the loader never reads.
    let floats = i64::from(n_mel).saturating_mul(i64::from(n_fft));
    if (0..200_000).contains(&floats) {
        buf.extend(std::iter::repeat_n(0u8, (floats as usize) * 4));
    }
    push_i32(&mut buf, vocab);
    buf
}

fn asr_header() -> Vec<u8> {
    let hparams = asr_hparams();
    asr_file(hparams, hparams[9], N_FFT_OK, 0)
}

struct VadHeader {
    str_len: i32,
    n_window: i32,
    n_encoder_layers: i32,
    /// `(in, out, kernel)` for the four Silero layers.
    enc: [(i32, i32, i32); 4],
    lstm_input: i32,
    lstm_hidden: i32,
    final_conv_in: i32,
    final_conv_out: i32,
}

fn vad_header() -> VadHeader {
    VadHeader {
        str_len: 0,
        n_window: 512,
        n_encoder_layers: 4,
        enc: [(129, 128, 3), (128, 64, 3), (64, 64, 3), (64, 128, 3)],
        lstm_input: 128,
        lstm_hidden: 128,
        final_conv_in: 128,
        final_conv_out: 1,
    }
}

fn vad_bytes(header: &VadHeader) -> Vec<u8> {
    let mut buf = Vec::new();
    push_i32(&mut buf, GGML_MAGIC);
    push_i32(&mut buf, header.str_len);
    if (1..=1024).contains(&header.str_len) {
        buf.extend(std::iter::repeat_n(b'v', header.str_len as usize));
    }
    push_i32(&mut buf, 0);
    push_i32(&mut buf, 0);
    push_i32(&mut buf, 0);
    push_i32(&mut buf, header.n_window);
    push_i32(&mut buf, 0); // n_context is stored and never used as a bound
    push_i32(&mut buf, header.n_encoder_layers);
    if header.n_encoder_layers == 4 {
        for (inn, out, kernel) in header.enc {
            push_i32(&mut buf, inn);
            push_i32(&mut buf, out);
            push_i32(&mut buf, kernel);
        }
    }
    push_i32(&mut buf, header.lstm_input);
    push_i32(&mut buf, header.lstm_hidden);
    push_i32(&mut buf, header.final_conv_in);
    push_i32(&mut buf, header.final_conv_out);
    buf
}

fn tensor_record(
    buf: &mut Vec<u8>,
    name: &str,
    n_dims: i32,
    ne: &[i32],
    ttype: i32,
    weights: bool,
) {
    push_i32(buf, n_dims);
    push_i32(buf, name.len() as i32);
    push_i32(buf, ttype);
    for dim in ne.iter().take(n_dims.max(0) as usize) {
        push_i32(buf, *dim);
    }
    buf.extend_from_slice(name.as_bytes());
    if weights {
        let elems: i32 = ne.iter().take(n_dims.max(0) as usize).product();
        buf.extend(std::iter::repeat_n(0u8, elems.max(0) as usize * 4));
    }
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
    // 1-d bias, ne[0] = n_audio_state = 1.
    tensor_record(&mut buf, "encoder.ln_post.bias", 1, &[1], ttype, true);
    buf
}

fn vad_with_ttype(ttype: i32) -> Vec<u8> {
    let mut buf = vad_bytes(&vad_header());
    // encoder 0 bias is 1-d of the layer's out channels (128).
    tensor_record(
        &mut buf,
        "_model.encoder.0.reparam_conv.bias",
        1,
        &[128],
        ttype,
        true,
    );
    buf
}

fn reject_asr(bytes: &[u8], needle: &str) {
    let file = write_model(bytes);
    let (result, log) = with_log(|| load_asr(file.path()));
    assert!(
        result.is_err(),
        "ASR file loaded; expected `{needle}`\n{log}"
    );
    assert!(
        log.contains(needle),
        "ASR load was not rejected with `{needle}`.\n{log}"
    );
}

fn reject_vad(bytes: &[u8], needle: &str) {
    let file = write_model(bytes);
    let (result, log) = with_log(|| load_vad(file.path()));
    assert!(
        result.is_err(),
        "VAD file loaded; expected `{needle}`\n{log}"
    );
    assert!(
        log.contains(needle),
        "VAD load was not rejected with `{needle}`.\n{log}"
    );
}

#[test]
fn out_of_range_and_negative_ttype_fail_on_both_loaders() {
    for ttype in [TTYPE_PAST_COUNT, -1] {
        reject_asr(&asr_with_ttype(ttype), "invalid ttype");
        reject_vad(&vad_with_ttype(ttype), "invalid ttype");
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
        !log.contains("invalid "),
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
        !log.contains("invalid "),
        "in-range VAD F32 ttype was rejected:\n{log}"
    );
    assert!(
        log.contains("not all tensors loaded"),
        "in-range VAD F32 ttype did not get past the guard into the weight check:\n{log}"
    );
}

#[test]
fn crafted_header_fields_are_rejected() {
    let ok = asr_hparams();

    let mut vocab = ok;
    vocab[0] = 0;
    reject_asr(&asr_file(vocab, 1, N_FFT_OK, 0), "invalid n_vocab");
    vocab[0] = 1_000_001;
    reject_asr(&asr_file(vocab, 1, N_FFT_OK, 0), "invalid n_vocab");

    let mut audio_ctx = ok;
    audio_ctx[1] = 0;
    reject_asr(&asr_file(audio_ctx, 1, N_FFT_OK, 0), "invalid n_audio_ctx");
    audio_ctx[1] = 8193;
    reject_asr(&asr_file(audio_ctx, 1, N_FFT_OK, 0), "invalid n_audio_ctx");

    let mut text_ctx = ok;
    text_ctx[5] = -1;
    reject_asr(&asr_file(text_ctx, 1, N_FFT_OK, 0), "invalid n_text_ctx");

    let mut audio_state = ok;
    audio_state[2] = 0;
    reject_asr(
        &asr_file(audio_state, 1, N_FFT_OK, 0),
        "invalid n_audio_state",
    );

    let mut text_state = ok;
    text_state[6] = 2;
    reject_asr(
        &asr_file(text_state, 1, N_FFT_OK, 0),
        "invalid n_text_state",
    );

    let mut audio_head = ok;
    audio_head[3] = 0;
    reject_asr(
        &asr_file(audio_head, 1, N_FFT_OK, 0),
        "invalid n_audio_head",
    );
    audio_head[3] = 3;
    reject_asr(
        &asr_file(audio_head, 1, N_FFT_OK, 0),
        "invalid n_audio_head",
    );

    let mut text_head = ok;
    text_head[7] = 0;
    reject_asr(&asr_file(text_head, 1, N_FFT_OK, 0), "invalid n_text_head");

    let mut audio_layer = ok;
    audio_layer[4] = -1;
    reject_asr(
        &asr_file(audio_layer, 1, N_FFT_OK, 0),
        "invalid n_audio_layer",
    );

    let mut text_layer = ok;
    text_layer[8] = 129;
    reject_asr(
        &asr_file(text_layer, 1, N_FFT_OK, 0),
        "invalid n_text_layer",
    );

    let mut n_mels = ok;
    n_mels[9] = 0;
    reject_asr(&asr_file(n_mels, 0, N_FFT_OK, 0), "invalid n_mels");
    n_mels[9] = 1025;
    reject_asr(&asr_file(n_mels, 1025, N_FFT_OK, 0), "invalid n_mels");

    let mut ftype = ok;
    ftype[10] = 4;
    reject_asr(&asr_file(ftype, 1, N_FFT_OK, 0), "invalid ftype");
    ftype[10] = -1;
    reject_asr(&asr_file(ftype, 1, N_FFT_OK, 0), "invalid ftype");

    // The review's file: a consistent 80×2000 filter blob. n_fft 1601 is the
    // first value whose read of fft_out[2 * j + 1] passes 3200 floats.
    reject_asr(&asr_file(ok, 80, 2000, 0), "invalid n_fft");
    reject_asr(&asr_file(ok, 1, 1601, 0), "invalid n_fft");
    reject_asr(&asr_file(ok, 0, N_FFT_OK, 0), "invalid n_mel");
    reject_asr(&asr_file(ok, 2, N_FFT_OK, 0), "invalid n_mel");

    reject_asr(&asr_file(ok, 1, N_FFT_OK, -1), "invalid vocab size");
    reject_asr(&asr_file(ok, 1, N_FFT_OK, 2), "invalid vocab size");

    let mut short_name = asr_header();
    push_i32(&mut short_name, 1);
    push_i32(&mut short_name, -1);
    push_i32(&mut short_name, TTYPE_F32);
    reject_asr(&short_name, "invalid tensor name length");

    let mut long_name = asr_header();
    push_i32(&mut long_name, 1);
    push_i32(&mut long_name, 1025);
    push_i32(&mut long_name, TTYPE_F32);
    reject_asr(&long_name, "invalid tensor name length");

    let mut zero_ne = asr_header();
    push_i32(&mut zero_ne, 1);
    push_i32(&mut zero_ne, 4);
    push_i32(&mut zero_ne, TTYPE_F32);
    push_i32(&mut zero_ne, 0);
    reject_asr(&zero_ne, "invalid ne");

    let mut overflowing_ne = asr_header();
    push_i32(&mut overflowing_ne, 2);
    push_i32(&mut overflowing_ne, 4);
    push_i32(&mut overflowing_ne, TTYPE_F32);
    push_i32(&mut overflowing_ne, 46341);
    push_i32(&mut overflowing_ne, 46341);
    reject_asr(&overflowing_ne, "invalid ne");

    let mut vad = vad_header();
    vad.str_len = -1;
    reject_vad(&vad_bytes(&vad), "invalid model type length");
    vad.str_len = 1025;
    reject_vad(&vad_bytes(&vad), "invalid model type length");

    vad = vad_header();
    vad.n_window = 0;
    reject_vad(&vad_bytes(&vad), "invalid n_window");
    vad.n_window = -5;
    reject_vad(&vad_bytes(&vad), "invalid n_window");
    vad.n_window = 65537;
    reject_vad(&vad_bytes(&vad), "invalid n_window");

    vad = vad_header();
    vad.n_encoder_layers = 3;
    reject_vad(&vad_bytes(&vad), "invalid n_encoder_layers");
    vad.n_encoder_layers = 0;
    reject_vad(&vad_bytes(&vad), "invalid n_encoder_layers");

    vad = vad_header();
    vad.enc[0].1 = 127;
    reject_vad(&vad_bytes(&vad), "invalid encoder shape");
    vad = vad_header();
    vad.enc[2].2 = 5;
    reject_vad(&vad_bytes(&vad), "invalid encoder shape");

    vad = vad_header();
    vad.lstm_input = 0;
    reject_vad(&vad_bytes(&vad), "invalid lstm_input_size");
    vad.lstm_input = -1;
    reject_vad(&vad_bytes(&vad), "invalid lstm_input_size");

    vad = vad_header();
    vad.lstm_hidden = 64;
    reject_vad(&vad_bytes(&vad), "invalid lstm_hidden_size");

    vad = vad_header();
    vad.final_conv_in = 64;
    reject_vad(&vad_bytes(&vad), "invalid final_conv_in");

    let mut vad_name = vad_bytes(&vad_header());
    push_i32(&mut vad_name, 1);
    push_i32(&mut vad_name, 0);
    push_i32(&mut vad_name, TTYPE_F32);
    reject_vad(&vad_name, "invalid tensor name length");

    let mut vad_ne = vad_bytes(&vad_header());
    push_i32(&mut vad_ne, 1);
    push_i32(&mut vad_ne, 4);
    push_i32(&mut vad_ne, TTYPE_F32);
    push_i32(&mut vad_ne, -3);
    reject_vad(&vad_ne, "invalid ne");
}

#[test]
fn buzz_tiny_stub_still_loads() {
    let dir = std::env::var_os("HUMM_BUZZ_TESTDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Users/jawad/RustroverProjects/buzz/testdata"));
    let stub = dir.join("ggml-tiny.bin");
    assert!(
        stub.is_file(),
        "missing Buzz stub model fixture: {} (set HUMM_BUZZ_TESTDATA)",
        stub.display()
    );
    let (result, log) = with_log(|| load_asr(&stub));
    assert!(
        result.is_ok(),
        "ggml-tiny stub was rejected by a header guard:\n{log}"
    );
    assert!(
        !log.contains("invalid "),
        "ggml-tiny stub logged a header rejection:\n{log}"
    );
}
