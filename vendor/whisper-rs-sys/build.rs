//! Unpack pinned whisper-rs-sys 0.15.0 and compile it with the humm source patches.
//!
//! `upstream.rs` is that crate's `build.rs` with `main` renamed to `run`.
//! It still expects to be executed with the crate root as the process
//! working directory (`./whisper.cpp`, `wrapper.h`, `src/bindings.rs`).

mod upstream;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// crates.io SHA-256 of whisper-rs-sys 0.15.0 (same value as Cargo.lock
/// before this path patch).
const CRATE_SHA256: &str = "6986c0fe081241d391f09b9a071fbcbb59720c3563628c3c829057cf69f2a56f";

/// Bump when a whisper.cpp source patch changes, so a stale OUT_DIR cmake
/// tree is rebuilt. The stamp also includes the crate digest.
const PATCH_ID: &str =
    "skip-coreml-when-use-gpu-false-v1+n-dims-guard-v1+ttype-guard-v1+header-bounds-v1";

/// The ungated CoreML block in whisper.cpp 1.8.3 `whisper_init_state`.
const COREML_INIT_UNCONDITIONAL: &str = r#"#ifdef WHISPER_USE_COREML
    const auto path_coreml = whisper_get_coreml_path_encoder(ctx->path_model);

    WHISPER_LOG_INFO("%s: loading Core ML model from '%s'\n", __func__, path_coreml.c_str());
    WHISPER_LOG_INFO("%s: first run on a device may take a while ...\n", __func__);

    state->ctx_coreml = whisper_coreml_init(path_coreml.c_str());
    if (!state->ctx_coreml) {
        WHISPER_LOG_ERROR("%s: failed to load Core ML model from '%s'\n", __func__, path_coreml.c_str());
#ifndef WHISPER_COREML_ALLOW_FALLBACK
        whisper_free_state(state);
        return nullptr;
#endif
    } else {
        WHISPER_LOG_INFO("%s: Core ML model loaded\n", __func__);
    }
#endif"#;

/// Same block, skipped when the context was opened with `use_gpu = false`.
const COREML_INIT_WITH_GPU_GATE: &str = r#"#ifdef WHISPER_USE_COREML
    // humm: use_gpu == false is HUMM_FORCE_CPU / settings.models.force_cpu.
    // whisper.cpp 1.8.3 otherwise calls whisper_coreml_init here even when
    // the ggml backend is CPU-only. That probe SIGSEGVs on Apple Silicon
    // both when the encoder is missing and when it is present. Metal is
    // already skipped in whisper_backend_init_gpu via params.use_gpu.
    if (!ctx->params.use_gpu) {
        state->ctx_coreml = nullptr;
        WHISPER_LOG_INFO("%s: skipping Core ML because use_gpu = 0\n", __func__);
    } else {
        const auto path_coreml = whisper_get_coreml_path_encoder(ctx->path_model);

        WHISPER_LOG_INFO("%s: loading Core ML model from '%s'\n", __func__, path_coreml.c_str());
        WHISPER_LOG_INFO("%s: first run on a device may take a while ...\n", __func__);

        state->ctx_coreml = whisper_coreml_init(path_coreml.c_str());
        if (!state->ctx_coreml) {
            WHISPER_LOG_ERROR("%s: failed to load Core ML model from '%s'\n", __func__, path_coreml.c_str());
#ifndef WHISPER_COREML_ALLOW_FALLBACK
            whisper_free_state(state);
            return nullptr;
#endif
        } else {
            WHISPER_LOG_INFO("%s: Core ML model loaded\n", __func__);
        }
    }
#endif"#;

fn main() {
    let src_root = prepare_patched_sources();
    env::set_current_dir(&src_root).unwrap_or_else(|err| {
        panic!(
            "failed to enter unpacked whisper-rs-sys at {}: {err}",
            src_root.display()
        )
    });
    upstream::run();
}

fn prepare_patched_sources() -> PathBuf {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=upstream.rs");
    println!("cargo:rerun-if-changed=wrapper.h");
    println!("cargo:rerun-if-changed=whisper-rs-sys-0.15.0.crate");

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let crate_bytes = fs::read(manifest.join("whisper-rs-sys-0.15.0.crate"))
        .expect("read vendored whisper-rs-sys-0.15.0.crate");
    let digest = sha256_hex(&crate_bytes);
    if digest != CRATE_SHA256 {
        panic!(
            "whisper-rs-sys-0.15.0.crate sha256 {digest} does not match the pinned {CRATE_SHA256}"
        );
    }

    let stamp_text = format!("{digest}\n{PATCH_ID}\n");
    let stamp_path = out.join("humm-coreml-skip.stamp");
    let unpacked = out.join("unpacked");
    let src_root = unpacked.join("whisper-rs-sys-0.15.0");
    let patched_cpp = src_root.join("whisper.cpp/src/whisper.cpp");
    let stamp_ok = fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp_text.as_str());
    if !stamp_ok || !patched_cpp.is_file() {
        let _ = fs::remove_dir_all(&unpacked);
        // upstream.rs copies into OUT_DIR/whisper.cpp only when that directory
        // is absent, and cmake reuses OUT_DIR/build. Drop both so a patch
        // change cannot keep compiling the previous whisper.cpp.
        let _ = fs::remove_dir_all(out.join("whisper.cpp"));
        let _ = fs::remove_dir_all(out.join("build"));
        fs::create_dir_all(&unpacked).expect("create unpack directory");
        unpack_crate(&crate_bytes, &unpacked);
        patch_whisper_cpp(&patched_cpp);
        fs::write(&stamp_path, &stamp_text).expect("write patch stamp");
    }
    src_root
}

fn unpack_crate(bytes: &[u8], dest: &Path) {
    let decoder = flate2::read::GzDecoder::new(bytes);
    let mut archive = tar::Archive::new(decoder);
    archive
        .unpack(dest)
        .expect("unpack whisper-rs-sys-0.15.0.crate");
}

fn patch_whisper_cpp(path: &Path) {
    let original = fs::read_to_string(path).unwrap_or_else(|err| {
        panic!(
            "read {} to apply the CoreML use_gpu gate: {err}",
            path.display()
        )
    });
    let matches = original.matches(COREML_INIT_UNCONDITIONAL).count();
    if matches != 1 {
        panic!(
            "expected exactly one ungated CoreML init block in {}, found {matches} — \
             whisper-rs-sys 0.15.0 / whisper.cpp 1.8.3 moved; update the patch in build.rs",
            path.display()
        );
    }
    let patched = original.replacen(COREML_INIT_UNCONDITIONAL, COREML_INIT_WITH_GPU_GATE, 1);
    let patched = patch_tensor_header_guards(&patched, path);
    let patched = patch_header_bounds(&patched, path);
    fs::write(path, patched)
        .unwrap_or_else(|err| panic!("write patched {}: {err}", path.display()));
}

/// whisper.cpp 1.8.3 reads `n_dims` and `ttype` from the tensor header and
/// uses them with no range check. A crafted model can overflow the 4-slot
/// `ne` array, or index `type_traits` off the end (`CVE-2026-110810`).
/// Valid models use `0 <= n_dims <= 4` and `0 <= ttype < GGML_TYPE_COUNT`,
/// so these guards do not change their load path. Upstream added the
/// `n_dims` check in `df1547b` and the `ttype` check in `60c0be6` (v1.9.5).
///
/// The build panics when either original loop is missing or no longer unique,
/// so a whisper.cpp bump cannot keep compiling the unpatched loader.
fn patch_tensor_header_guards(source: &str, path: &Path) -> String {
    const MODEL_OLD: &str = r#"            if (loader->eof(loader->context)) {
                break;
            }

            int32_t nelements = 1;
            int32_t ne[4] = { 1, 1, 1, 1 };
            for (int i = 0; i < n_dims; ++i) {
                read_safe(loader, ne[i]);
                nelements *= ne[i];
            }

            std::string name;
            std::vector<char> tmp(length); // create a buffer
            loader->read(loader->context, &tmp[0], tmp.size()); // read to buffer
            name.assign(&tmp[0], tmp.size());

            if (model.tensors.find(name) == model.tensors.end()) {
                WHISPER_LOG_ERROR("%s: unknown tensor '%s' in model file\n", __func__, name.data());
                return false;
            }"#;
    const MODEL_NEW: &str = r#"            if (loader->eof(loader->context)) {
                break;
            }

            if (n_dims < 0 || n_dims > 4) {
                WHISPER_LOG_ERROR("%s: invalid n_dims %d in model file (expected 0 <= n_dims <= 4)\n", __func__, n_dims);
                return false;
            }

            if (ttype < 0 || ttype >= GGML_TYPE_COUNT) {
                WHISPER_LOG_ERROR("%s: invalid ttype %d in model file (expected 0 <= ttype < %d)\n", __func__, ttype, GGML_TYPE_COUNT);
                return false;
            }

            if (length <= 0 || length > 1024) {
                WHISPER_LOG_ERROR("%s: invalid tensor name length %d\n", __func__, length);
                return false;
            }

            int32_t nelements = 1;
            int32_t ne[4] = { 1, 1, 1, 1 };
            for (int i = 0; i < n_dims; ++i) {
                read_safe(loader, ne[i]);
                if (ne[i] <= 0 || nelements > 0x7fffffff / ne[i]) {
                    WHISPER_LOG_ERROR("%s: invalid ne[%d] %d in model file\n", __func__, i, ne[i]);
                    return false;
                }
                nelements *= ne[i];
            }

            std::string name;
            std::vector<char> tmp(length); // create a buffer
            loader->read(loader->context, &tmp[0], tmp.size()); // read to buffer
            name.assign(&tmp[0], tmp.size());

            if (model.tensors.find(name) == model.tensors.end()) {
                WHISPER_LOG_ERROR("%s: unknown tensor '%s' in model file\n", __func__, name.data());
                return false;
            }"#;
    const VAD_OLD: &str = r#"            if (loader->eof(loader->context)) {
                break;
            }

            int32_t nelements = 1;
            int32_t ne[4] = { 1, 1, 1, 1 };
            for (int i = 0; i < n_dims; ++i) {
                read_safe(loader, ne[i]);
                nelements *= ne[i];
            }

            std::string name;
            std::vector<char> tmp(length);
            loader->read(loader->context, &tmp[0], tmp.size());
            name.assign(&tmp[0], tmp.size());

            if (model.tensors.find(name) == model.tensors.end()) {
                WHISPER_LOG_ERROR("%s: unknown tensor '%s' in model file\n", __func__, name.data());
                return nullptr;
            }"#;
    const VAD_NEW: &str = r#"            if (loader->eof(loader->context)) {
                break;
            }

            if (n_dims < 0 || n_dims > 4) {
                WHISPER_LOG_ERROR("%s: invalid n_dims %d in model file (expected 0 <= n_dims <= 4)\n", __func__, n_dims);
                return nullptr;
            }

            if (ttype < 0 || ttype >= GGML_TYPE_COUNT) {
                WHISPER_LOG_ERROR("%s: invalid ttype %d in model file (expected 0 <= ttype < %d)\n", __func__, ttype, GGML_TYPE_COUNT);
                return nullptr;
            }

            if (length <= 0 || length > 1024) {
                WHISPER_LOG_ERROR("%s: invalid tensor name length %d\n", __func__, length);
                return nullptr;
            }

            int32_t nelements = 1;
            int32_t ne[4] = { 1, 1, 1, 1 };
            for (int i = 0; i < n_dims; ++i) {
                read_safe(loader, ne[i]);
                if (ne[i] <= 0 || nelements > 0x7fffffff / ne[i]) {
                    WHISPER_LOG_ERROR("%s: invalid ne[%d] %d in model file\n", __func__, i, ne[i]);
                    return nullptr;
                }
                nelements *= ne[i];
            }

            std::string name;
            std::vector<char> tmp(length);
            loader->read(loader->context, &tmp[0], tmp.size());
            name.assign(&tmp[0], tmp.size());

            if (model.tensors.find(name) == model.tensors.end()) {
                WHISPER_LOG_ERROR("%s: unknown tensor '%s' in model file\n", __func__, name.data());
                return nullptr;
            }"#;

    let mut patched = source.to_string();
    for (old, new, label) in [
        (MODEL_OLD, MODEL_NEW, "model"),
        (VAD_OLD, VAD_NEW, "VAD"),
    ] {
        let matches = patched.matches(old).count();
        if matches != 1 {
            panic!(
                "expected exactly one {label} tensor-header load loop in {}, found {matches} — \
                 whisper.cpp 1.8.3 moved; update the patch in build.rs",
                path.display()
            );
        }
        patched = patched.replacen(old, new, 1);
    }
    patched
}

fn replace_once(source: impl AsRef<str>, old: &str, new: &str, label: &str, path: &Path) -> String {
    let source = source.as_ref();
    let matches = source.matches(old).count();
    if matches != 1 {
        panic!(
            "expected exactly one {label} in {}, found {matches} — \
             whisper.cpp 1.8.3 moved; update the patch in build.rs",
            path.display()
        );
    }
    source.replacen(old, new, 1)
}

/// Reject file fields that whisper.cpp 1.8.3 uses as an allocation size, a
/// loop limit, or an index into a buffer whose size does not come from that
/// field. Each check returns a load error. `NDEBUG` removes the `assert`s
/// that used to be the only check (`upstream.rs` builds RelWithDebInfo and
/// Release, and both pass `-DNDEBUG`).
fn patch_header_bounds(source: &str, path: &Path) -> String {
    let source = replace_once(
        source,
        r#"        read_safe(loader, hparams.ftype);

        assert(hparams.n_text_state == hparams.n_audio_state);"#,
        r#"        read_safe(loader, hparams.ftype);

        // humm: these become tensor dimensions, vector sizes, or divisors.
        // A negative value converts to a huge size_t. n_text_state is only
        // checked against n_audio_state by a cassert, which NDEBUG removes.
        if (hparams.n_vocab <= 0 || hparams.n_vocab > 1000000) {
            WHISPER_LOG_ERROR("%s: invalid n_vocab %d\n", __func__, hparams.n_vocab);
            return false;
        }
        if (hparams.n_audio_ctx <= 0 || hparams.n_audio_ctx > 8192) {
            WHISPER_LOG_ERROR("%s: invalid n_audio_ctx %d\n", __func__, hparams.n_audio_ctx);
            return false;
        }
        if (hparams.n_text_ctx <= 0 || hparams.n_text_ctx > 8192) {
            WHISPER_LOG_ERROR("%s: invalid n_text_ctx %d\n", __func__, hparams.n_text_ctx);
            return false;
        }
        if (hparams.n_audio_state <= 0 || hparams.n_audio_state > 8192) {
            WHISPER_LOG_ERROR("%s: invalid n_audio_state %d\n", __func__, hparams.n_audio_state);
            return false;
        }
        if (hparams.n_text_state != hparams.n_audio_state) {
            WHISPER_LOG_ERROR("%s: invalid n_text_state %d (expected n_audio_state %d)\n", __func__, hparams.n_text_state, hparams.n_audio_state);
            return false;
        }
        if (hparams.n_audio_head <= 0 || hparams.n_audio_state % hparams.n_audio_head != 0) {
            WHISPER_LOG_ERROR("%s: invalid n_audio_head %d for n_audio_state %d\n", __func__, hparams.n_audio_head, hparams.n_audio_state);
            return false;
        }
        if (hparams.n_text_head <= 0 || hparams.n_text_state % hparams.n_text_head != 0) {
            WHISPER_LOG_ERROR("%s: invalid n_text_head %d for n_text_state %d\n", __func__, hparams.n_text_head, hparams.n_text_state);
            return false;
        }
        if (hparams.n_audio_layer < 0 || hparams.n_audio_layer > 128) {
            WHISPER_LOG_ERROR("%s: invalid n_audio_layer %d\n", __func__, hparams.n_audio_layer);
            return false;
        }
        if (hparams.n_text_layer < 0 || hparams.n_text_layer > 128) {
            WHISPER_LOG_ERROR("%s: invalid n_text_layer %d\n", __func__, hparams.n_text_layer);
            return false;
        }
        if (hparams.n_mels <= 0 || hparams.n_mels > 1024) {
            WHISPER_LOG_ERROR("%s: invalid n_mels %d\n", __func__, hparams.n_mels);
            return false;
        }

        assert(hparams.n_text_state == hparams.n_audio_state);"#,
        "ASR hparams",
        path,
    );
    let source = replace_once(
        source,
        r#"        wctx.wtype = ggml_ftype_to_ggml_type((ggml_ftype) (model.hparams.ftype));"#,
        r#"        // ggml_ftype_to_ggml_type aborts on an unknown ftype (GGML_ASSERT
        // is not under NDEBUG). Reject it here instead.
        switch (hparams.ftype) {
            case 0: case 1: case 2: case 3:
            case 7: case 8: case 9: case 10: case 11: case 12: case 13: case 14:
            case 15: case 16: case 17: case 18: case 19: case 20: case 21: case 22:
            case 23: case 24: case 25:
                break;
            default:
                WHISPER_LOG_ERROR("%s: invalid ftype %d\n", __func__, hparams.ftype);
                return false;
        }
        wctx.wtype = ggml_ftype_to_ggml_type((ggml_ftype) (model.hparams.ftype));"#,
        "ASR ftype",
        path,
    );
    let source = replace_once(
        source,
        r#"        read_safe(loader, filters.n_mel);
        read_safe(loader, filters.n_fft);

        filters.data.resize(filters.n_mel * filters.n_fft);"#,
        r#"        read_safe(loader, filters.n_mel);
        read_safe(loader, filters.n_fft);

        // humm: log_mel_spectrogram_worker_thread sizes fft_out from
        // WHISPER_N_FFT (400) and then writes fft_out[2 * j + 1] for
        // j < n_fft. The only check was assert(n_fft == 1 + frame_size / 2),
        // and this build defines NDEBUG, so n_fft >= 1601 overflows that
        // buffer. The encode copy also indexes a buffer sized to
        // hparams.n_mels with filters.n_mel as the loop limit; that assert
        // is compiled out too. The product is a signed multiply used as the
        // allocation size.
        if (filters.n_fft != 1 + (WHISPER_N_FFT / 2)) {
            WHISPER_LOG_ERROR("%s: invalid n_fft %d (expected %d)\n", __func__, filters.n_fft, 1 + (WHISPER_N_FFT / 2));
            return false;
        }
        if (filters.n_mel != model.hparams.n_mels || filters.n_mel > (0x7fffffff / filters.n_fft)) {
            WHISPER_LOG_ERROR("%s: invalid n_mel %d (expected n_mels %d)\n", __func__, filters.n_mel, model.hparams.n_mels);
            return false;
        }

        filters.data.resize(filters.n_mel * filters.n_fft);"#,
        "mel filters",
        path,
    );
    let source = replace_once(
        source,
        r#"        int32_t n_vocab = 0;
        read_safe(loader, n_vocab);"#,
        r#"        int32_t n_vocab = 0;
        read_safe(loader, n_vocab);
        if (n_vocab < 0 || n_vocab > model.hparams.n_vocab) {
            WHISPER_LOG_ERROR("%s: invalid vocab size %d (hparams n_vocab %d)\n", __func__, n_vocab, model.hparams.n_vocab);
            return false;
        }"#,
        "ASR vocab count",
        path,
    );
    let source = replace_once(
        source,
        r#"        int32_t str_len;
        read_safe(loader, str_len);
        std::vector<char> buffer(str_len + 1, 0);
        loader->read(loader->context, buffer.data(), str_len);"#,
        r#"        int32_t str_len;
        read_safe(loader, str_len);
        // humm: str_len + 1 overflows int32 at INT_MAX, and a negative
        // str_len becomes a huge size_t on the read while the buffer is tiny.
        if (str_len < 0 || str_len > 1024) {
            WHISPER_LOG_ERROR("%s: invalid model type length %d\n", __func__, str_len);
            delete vctx;
            return nullptr;
        }
        std::vector<char> buffer(str_len + 1, 0);
        loader->read(loader->context, buffer.data(), str_len);"#,
        "VAD model-type length",
        path,
    );
    let source = replace_once(
        source,
        r#"        read_safe(loader, vctx->n_window);
        read_safe(loader, vctx->n_context);"#,
        r#"        read_safe(loader, vctx->n_window);
        read_safe(loader, vctx->n_context);
        // humm: whisper_vad_detect_speech divides by n_window and allocates
        // a window of that length. Zero faults; a negative value is a huge
        // size_t. n_context is stored and never used as a bound.
        if (vctx->n_window <= 0 || vctx->n_window > 65536) {
            WHISPER_LOG_ERROR("%s: invalid n_window %d\n", __func__, vctx->n_window);
            delete vctx;
            return nullptr;
        }"#,
        "VAD n_window",
        path,
    );
    let source = replace_once(
        source,
        r#"        read_safe(loader, hparams.n_encoder_layers);

        hparams.encoder_in_channels = new int32_t[hparams.n_encoder_layers];"#,
        r#"        read_safe(loader, hparams.n_encoder_layers);
        // humm: tensor creation indexes encoder slots 0..3 with no check.
        // Fewer than 4 layers reads off the heap arrays.
        if (hparams.n_encoder_layers != 4) {
            WHISPER_LOG_ERROR("%s: invalid n_encoder_layers %d (expected 4)\n", __func__, hparams.n_encoder_layers);
            delete vctx;
            return nullptr;
        }

        hparams.encoder_in_channels = new int32_t[hparams.n_encoder_layers];"#,
        "VAD encoder layer count",
        path,
    );
    replace_once(
        &source,
        r#"        read_safe(loader, hparams.lstm_input_size);
        read_safe(loader, hparams.lstm_hidden_size);
        read_safe(loader, hparams.final_conv_in);
        read_safe(loader, hparams.final_conv_out);"#,
        r#"        read_safe(loader, hparams.lstm_input_size);
        read_safe(loader, hparams.lstm_hidden_size);
        read_safe(loader, hparams.final_conv_in);
        read_safe(loader, hparams.final_conv_out);

        // humm: the VAD graph hardcodes the Silero shapes (encoder biases
        // reshaped to 128/64/64/128, LSTM width 128, final conv width 128).
        // A mismatch fails later in GGML_ASSERT, which aborts. final_conv_out
        // is only logged; the bias length is the literal 1.
        const int32_t expect_in[4]  = { 129, 128, 64, 64 };
        const int32_t expect_out[4] = { 128, 64, 64, 128 };
        const int32_t expect_k[4]   = { 3, 3, 3, 3 };
        for (int32_t i = 0; i < 4; ++i) {
            if (hparams.encoder_in_channels[i] != expect_in[i] ||
                hparams.encoder_out_channels[i] != expect_out[i] ||
                hparams.kernel_sizes[i] != expect_k[i]) {
                WHISPER_LOG_ERROR("%s: invalid encoder shape at layer %d (in %d out %d kernel %d)\n",
                    __func__, i, hparams.encoder_in_channels[i], hparams.encoder_out_channels[i], hparams.kernel_sizes[i]);
                whisper_vad_free(vctx);
                return nullptr;
            }
        }
        if (hparams.lstm_input_size <= 0 || hparams.lstm_input_size > 65536) {
            WHISPER_LOG_ERROR("%s: invalid lstm_input_size %d\n", __func__, hparams.lstm_input_size);
            whisper_vad_free(vctx);
            return nullptr;
        }
        if (hparams.lstm_hidden_size != 128) {
            WHISPER_LOG_ERROR("%s: invalid lstm_hidden_size %d (expected 128)\n", __func__, hparams.lstm_hidden_size);
            whisper_vad_free(vctx);
            return nullptr;
        }
        if (hparams.final_conv_in != 128) {
            WHISPER_LOG_ERROR("%s: invalid final_conv_in %d (expected 128)\n", __func__, hparams.final_conv_in);
            whisper_vad_free(vctx);
            return nullptr;
        }"#,
        "VAD Silero shapes",
        path,
    )
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}
