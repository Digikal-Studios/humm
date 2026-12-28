//! Pause-aware splitting of decoded 16 kHz PCM, ported from Buzz
//! `buzz/plugins/gigaam/runtime.py`.

const SAMPLE_RATE: usize = 16_000;
const FRAME_SAMPLES: usize = SAMPLE_RATE / 50;

/// One decoded chunk ready for the model.
pub struct Piece {
    /// Start sample in the source PCM.
    pub start: usize,
    /// End sample in the source PCM.
    pub end: usize,
    /// Per-frame power of the unpadded clip, used for display bounds.
    pub power: Vec<f32>,
}

/// Splits `audio` at pauses into pieces of at most `max_samples`.
pub fn split(audio: &[f32], max_samples: usize) -> Vec<Piece> {
    let max_samples = max_samples.max(1);
    let mut pieces = Vec::new();
    let mut start = 0usize;
    while start < audio.len() {
        let remaining = &audio[start..];
        let (limit, power) = cut(remaining, max_samples);
        let end = start + limit.max(1).min(remaining.len());
        pieces.push(Piece { start, end, power });
        if end <= start {
            break;
        }
        start = end;
    }
    pieces
}

/// Display bounds in milliseconds, trimming near-digital silence.
pub fn segment_bounds(start: usize, clip: &[f32], power: &[f32]) -> (i64, i64) {
    let end = start + clip.len();
    let mut first = start;
    let mut last = end;
    let max_power = power.iter().copied().fold(0.0f32, f32::max);
    let floor = (0.0001f32 * 0.0001).min(max_power / 900.0);
    if let Some(first_frame) = power.iter().position(|value| *value > floor) {
        let margin = SAMPLE_RATE / 10;
        first = start
            .saturating_add(first_frame * FRAME_SAMPLES)
            .saturating_sub(margin)
            .max(start);
        let tail = &clip[power.len() * FRAME_SAMPLES..];
        if tail.iter().all(|sample| *sample == 0.0)
            && let Some(last_frame) = power.iter().rposition(|value| *value > floor)
        {
            last = (start + (last_frame + 1) * FRAME_SAMPLES + margin).min(end);
        }
    }
    (
        (first as i64 * 1000) / SAMPLE_RATE as i64,
        (last as i64 * 1000) / SAMPLE_RATE as i64,
    )
}

fn cut(audio: &[f32], max_samples: usize) -> (usize, Vec<f32>) {
    let limit = audio.len().min(max_samples);
    let frame_count = limit / FRAME_SAMPLES;
    let mut power = Vec::with_capacity(frame_count);
    for frame in 0..frame_count {
        let slice = &audio[frame * FRAME_SAMPLES..(frame + 1) * FRAME_SAMPLES];
        let mean = slice.iter().map(|sample| sample * sample).sum::<f32>() / FRAME_SAMPLES as f32;
        power.push(mean);
    }
    let max_power = power.iter().copied().fold(0.0f32, f32::max);
    let relative_floor = max_power / 900.0;
    let quiet_limit = (0.0001f32 * 0.0001).min(relative_floor);
    let pauses = pause_centers(&power, quiet_limit, 25, 250);
    let mut chosen = limit;
    if let Some(center) = pauses.first() {
        chosen = *center * FRAME_SAMPLES;
    } else if audio.len() > max_samples && relative_floor > 0.0 {
        let window = power.len().min(250);
        let start = power.len() - window;
        let quiet_limit = (0.01f32 * 0.01).min(relative_floor);
        let late = pause_centers(&power[start..], quiet_limit, 8, 0);
        if let Some(center) = late.last() {
            chosen = (start + *center) * FRAME_SAMPLES;
        }
    }
    let power_len = chosen / FRAME_SAMPLES;
    (chosen.max(1), power[..power_len.min(power.len())].to_vec())
}

fn pause_centers(power: &[f32], quiet_limit: f32, min_len: usize, min_center: usize) -> Vec<usize> {
    let mut centers = Vec::new();
    let mut index = 0usize;
    while index < power.len() {
        if power[index] > quiet_limit {
            index += 1;
            continue;
        }
        let start = index;
        while index < power.len() && power[index] <= quiet_limit {
            index += 1;
        }
        let end = index;
        let center = (start + end) / 2;
        if end - start >= min_len && start > 0 && end < power.len() && center >= min_center {
            centers.push(center);
        }
    }
    centers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_keeps_short_audio_in_one_piece() {
        let audio = vec![0.1f32; 1600];
        let pieces = split(&audio, 30 * SAMPLE_RATE);
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].end, 1600);
    }
}
