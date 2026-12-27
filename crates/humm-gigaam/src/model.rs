//! Pinned, checksum-verified download of the GigaAM Multilingual-v2 ONNX model.
//!
//! Ported from Buzz `buzz/plugins/gigaam/model.py`.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use humm_core::cancel::CancelToken;
use sha2::{Digest, Sha256};

/// Hugging Face repo id.
pub const REPO_ID: &str = "ai-babai/gigaam-multilingual-v2-onnx";
/// Pinned revision.
pub const REVISION: &str = "2ba2f3882940b11703320abcbf3163b0247a57ef";
/// Engine model id.
pub const MODEL_ID: &str = "multilingual-v2-int8";
/// Approximate download size in megabytes.
pub const SIZE_MB: u32 = 811;

/// Languages of the model's language conditioning.
pub const LANGUAGES: [&str; 21] = [
    "ru", "en", "kk", "ky", "uz", "be", "fr", "es", "ba", "ka", "hy", "ro", "tk", "az", "tg", "de",
    "it", "nl", "pl", "pt", "tt",
];

const FILES: &[(&str, &str, u64)] = &[
    (
        "config.json",
        "a5d0b02874ba2956558a43a230b74faa71ae4dc491c26b68caf4f6c3cc862dda",
        3561,
    ),
    (
        "manifest.json",
        "2a0d9e9b270ad855be1488befd5afc3bded88cc15c6b593609d4402f1989de5b",
        2713,
    ),
    (
        "multilingual_v2_rnnt_advance.onnx",
        "7cba5f1245f9c14d2b9ec70c33d49b83babd864bb6753e8b6031dd4d7f1e80cc",
        23009508,
    ),
    (
        "multilingual_v2_rnnt_e2e_tokenizer.model",
        "3b049685e51a893350452f31613b47f4bd7640857f53facdf32266de82df3c0a",
        54214,
    ),
    (
        "multilingual_v2_rnnt_encoder.int8.onnx",
        "0c460231ed0d57e2f6251601d5459dd05cf55ab6a50b55ae2de9333f5bf58d3d",
        787823851,
    ),
    (
        "multilingual_v2_rnnt_mel.npz",
        "8c6fe983296b38324dc41bff809d65dd9199d064f7873936d0b9e71f2e53784d",
        43014,
    ),
    (
        "LICENSE",
        "d02ed0afc408cb4ed5eb34b233096ad8c3db8b6751cd9385276a6725dbf92925",
        1061,
    ),
    (
        "LICENSE-APACHE-2.0",
        "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
        11358,
    ),
    (
        "NOTICE",
        "3c8a3a8477970a4306a9af076b85fd2f0064a3bb59466a3fe7f9114fbba7f412",
        208,
    ),
];

const VERIFIED_MARKER: &str = ".humm_verified";
const CHUNK: usize = 1024 * 1024;
const ATTEMPTS: u32 = 3;

/// Byte progress for a snapshot download.
#[derive(Debug, Clone, Copy)]
pub struct GigaAmDownloadProgress {
    /// Bytes finished or in flight.
    pub downloaded: u64,
    /// Total snapshot bytes.
    pub total: u64,
}

/// Snapshot directory under `model_root`.
pub fn snapshot_dir(model_root: &Path) -> PathBuf {
    model_root.join("gigaam").join(REVISION)
}

/// Returns the snapshot folder if every file was verified and is unchanged.
pub fn cached_snapshot(model_root: &Path) -> Option<PathBuf> {
    let snapshot = snapshot_dir(model_root);
    let marker = fs::read_to_string(snapshot.join(VERIFIED_MARKER)).ok()?;
    if marker == snapshot_signature(&snapshot).ok()? {
        Some(snapshot)
    } else {
        None
    }
}

/// Downloads and verifies every file. Returns `Ok(None)` when canceled.
pub fn download_snapshot(
    model_root: &Path,
    progress: &mut dyn FnMut(GigaAmDownloadProgress),
    cancel: &CancelToken,
) -> Result<Option<PathBuf>, String> {
    let snapshot = snapshot_dir(model_root);
    fs::create_dir_all(&snapshot).map_err(|err| err.to_string())?;
    let total: u64 = FILES.iter().map(|(_, _, size)| *size).sum();
    let mut done = 0u64;
    let mut signatures = Vec::new();
    let client = download_client();

    for (name, digest, size) in FILES {
        if cancel.is_canceled() {
            return Ok(None);
        }
        let path = snapshot.join(name);
        let signature = match verified_signature(&path, digest, cancel) {
            Ok(Some(signature)) => signature,
            Ok(None) => match download_file(DownloadFile {
                client: &client,
                name,
                path: &path,
                digest,
                done,
                total,
                progress,
                cancel,
            }) {
                Ok(signature) => signature,
                Err(err) if err == "canceled" => return Ok(None),
                Err(err) => return Err(err),
            },
            Err(err) if err == "canceled" => return Ok(None),
            Err(err) => return Err(err),
        };
        done += size;
        progress(GigaAmDownloadProgress {
            downloaded: done.min(total),
            total,
        });
        signatures.push(signature);
    }

    let verified = signatures.join("\n");
    if snapshot_signature(&snapshot)? != verified {
        return Err("GigaAM model files changed during verification. Please retry.".to_string());
    }
    fs::write(snapshot.join(VERIFIED_MARKER), verified).map_err(|err| err.to_string())?;
    Ok(Some(snapshot))
}

/// Buzz GigaAM download GET uses `timeout=60` (`model.py`). That bound is
/// connect plus inactivity, not a cap on the whole transfer.
fn download_client() -> reqwest::Client {
    let timeout = std::time::Duration::from_secs(60);
    loop {
        match humm_core::http::async_client_builder()
            .connect_timeout(timeout)
            .read_timeout(timeout)
            .build()
        {
            Ok(client) => return client,
            Err(err) => {
                log::error!("failed to build a GigaAM download client ({err}); retrying");
            }
        }
    }
}

fn download_runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| err.to_string())
}

fn snapshot_signature(snapshot: &Path) -> Result<String, String> {
    let mut signatures = Vec::new();
    for (name, digest, _) in FILES {
        let path = snapshot.join(name);
        let info = fs::metadata(&path).map_err(|err| err.to_string())?;
        if !info.is_file() {
            return Err(format!("Expected a regular file: {name}"));
        }
        signatures.push(file_signature(&info, digest));
    }
    Ok(signatures.join("\n"))
}

fn file_signature(info: &fs::Metadata, digest: &str) -> String {
    let modified = info
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{} {modified} {digest}", info.len())
}

fn verified_signature(
    path: &Path,
    digest: &str,
    cancel: &CancelToken,
) -> Result<Option<String>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    if hash_file(path, cancel)? == digest {
        let info = fs::metadata(path).map_err(|err| err.to_string())?;
        Ok(Some(file_signature(&info, digest)))
    } else {
        Ok(None)
    }
}

fn hash_file(path: &Path, cancel: &CancelToken) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|err| err.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        if cancel.is_canceled() {
            return Err("canceled".to_string());
        }
        let n = file.read(&mut buf).map_err(|err| err.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

struct DownloadFile<'a> {
    client: &'a reqwest::Client,
    name: &'a str,
    path: &'a Path,
    digest: &'a str,
    done: u64,
    total: u64,
    progress: &'a mut dyn FnMut(GigaAmDownloadProgress),
    cancel: &'a CancelToken,
}

fn download_file(request: DownloadFile<'_>) -> Result<String, String> {
    let DownloadFile {
        client,
        name,
        path,
        digest,
        done,
        total,
        progress,
        cancel,
    } = request;
    let url = format!("https://huggingface.co/{REPO_ID}/resolve/{REVISION}/{name}");
    let part = path.with_file_name(format!("{name}.part"));
    let mut last_error = None;
    for attempt in 0..ATTEMPTS {
        if cancel.is_canceled() {
            return Err("canceled".to_string());
        }
        match download_once(DownloadOnce {
            client,
            url: &url,
            part: &part,
            digest,
            done,
            total,
            progress,
            cancel,
        }) {
            Ok(signature) => {
                fs::rename(&part, path).map_err(|err| err.to_string())?;
                let info = fs::metadata(path).map_err(|err| err.to_string())?;
                let _ = signature;
                return Ok(file_signature(&info, digest));
            }
            Err(err) if err == "canceled" => return Err(err),
            Err(err) => {
                last_error = Some(err);
                std::thread::sleep(std::time::Duration::from_secs(1 << attempt.min(3)));
            }
        }
    }
    Err(last_error.unwrap_or_else(|| format!("Failed to download {name}")))
}

struct DownloadOnce<'a> {
    client: &'a reqwest::Client,
    url: &'a str,
    part: &'a Path,
    digest: &'a str,
    done: u64,
    total: u64,
    progress: &'a mut dyn FnMut(GigaAmDownloadProgress),
    cancel: &'a CancelToken,
}

fn download_once(request: DownloadOnce<'_>) -> Result<String, String> {
    // One runtime for the whole transfer. Dropping it between `send` and
    // `chunk` leaves the response body without a driver.
    let runtime = download_runtime()?;
    runtime.block_on(download_once_async(request))
}

async fn download_once_async(request: DownloadOnce<'_>) -> Result<String, String> {
    let DownloadOnce {
        client,
        url,
        part,
        digest,
        done,
        total,
        progress,
        cancel,
    } = request;
    let offset = fs::metadata(part).map(|info| info.len()).unwrap_or(0);
    let mut request = client.get(url);
    if offset > 0 {
        request = request.header("Range", format!("bytes={offset}-"));
    }
    let mut response = request.send().await.map_err(|err| err.to_string())?;
    let status = response.status();
    let mut hasher = Sha256::new();
    let mut file;
    let mut written = offset;
    if offset > 0 && status.as_u16() == 416 {
        hash_into(part, &mut hasher, cancel)?;
        file = fs::OpenOptions::new()
            .append(true)
            .open(part)
            .map_err(|err| err.to_string())?;
    } else if offset > 0 && status.as_u16() == 206 {
        hash_into(part, &mut hasher, cancel)?;
        file = fs::OpenOptions::new()
            .append(true)
            .open(part)
            .map_err(|err| err.to_string())?;
    } else {
        if !status.is_success() {
            return Err(format!("download failed: HTTP {status}"));
        }
        hasher = Sha256::new();
        written = 0;
        file = fs::File::create(part).map_err(|err| err.to_string())?;
    }
    loop {
        if cancel.is_canceled() {
            return Err("canceled".to_string());
        }
        let Some(chunk) = response.chunk().await.map_err(|err| err.to_string())? else {
            break;
        };
        file.write_all(&chunk).map_err(|err| err.to_string())?;
        hasher.update(&chunk);
        written += chunk.len() as u64;
        progress(GigaAmDownloadProgress {
            downloaded: (done + written).min(total),
            total,
        });
    }
    if hex(&hasher.finalize()) != digest {
        let _ = fs::remove_file(part);
        return Err(format!(
            "GigaAM model checksum does not match: {}",
            part.display()
        ));
    }
    Ok(digest.to_string())
}

fn hash_into(path: &Path, hasher: &mut Sha256, cancel: &CancelToken) -> Result<(), String> {
    let mut file = fs::File::open(path).map_err(|err| err.to_string())?;
    let mut buf = vec![0u8; CHUNK];
    loop {
        if cancel.is_canceled() {
            return Err("canceled".to_string());
        }
        let n = file.read(&mut buf).map_err(|err| err.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
