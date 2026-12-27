//! Minimal `.npy` / `.npz` reader for GigaAM's mel window and filterbank.

use std::io::{Cursor, Read};

use zip::ZipArchive;

/// Loads a named float32 array from an `.npz` archive.
pub fn npz_f32(bytes: &[u8], name: &str) -> Result<(Vec<usize>, Vec<f32>), String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|err| err.to_string())?;
    let file_name = if name.ends_with(".npy") {
        name.to_string()
    } else {
        format!("{name}.npy")
    };
    let mut file = archive
        .by_name(&file_name)
        .map_err(|err| format!("{file_name}: {err}"))?;
    let mut data = Vec::new();
    file.read_to_end(&mut data).map_err(|err| err.to_string())?;
    npy_f32(&data)
}

fn npy_f32(bytes: &[u8]) -> Result<(Vec<usize>, Vec<f32>), String> {
    if bytes.len() < 10 || &bytes[..6] != b"\x93NUMPY" {
        return Err("not a .npy file".to_string());
    }
    let major = bytes[6];
    let (header_len, header_start) = if major == 1 {
        (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10)
    } else {
        if bytes.len() < 12 {
            return Err("truncated .npy header".to_string());
        }
        (
            u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize,
            12,
        )
    };
    let header_end = header_start + header_len;
    if bytes.len() < header_end {
        return Err("truncated .npy header".to_string());
    }
    let header =
        std::str::from_utf8(&bytes[header_start..header_end]).map_err(|err| err.to_string())?;
    if !header.contains("'descr': '<f4'") && !header.contains("\"descr\": \"<f4\"") {
        return Err(format!("expected little-endian float32, header {header}"));
    }
    let shape = parse_shape(header)?;
    let count: usize = shape.iter().product();
    let payload = &bytes[header_end..];
    if payload.len() < count * 4 {
        return Err("truncated .npy payload".to_string());
    }
    let mut values = Vec::with_capacity(count);
    for chunk in payload[..count * 4].as_chunks::<4>().0 {
        values.push(f32::from_le_bytes(*chunk));
    }
    Ok((shape, values))
}

fn parse_shape(header: &str) -> Result<Vec<usize>, String> {
    let start = header
        .find("'shape':")
        .or_else(|| header.find("\"shape\":"))
        .ok_or_else(|| "missing shape".to_string())?;
    let rest = &header[start..];
    let open = rest
        .find('(')
        .ok_or_else(|| "missing shape tuple".to_string())?;
    let close = rest
        .find(')')
        .ok_or_else(|| "missing shape tuple".to_string())?;
    let inner = rest[open + 1..close].trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    inner
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| part.parse::<usize>().map_err(|err| err.to_string()))
        .collect()
}
