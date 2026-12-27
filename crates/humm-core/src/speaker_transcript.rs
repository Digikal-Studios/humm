//! Speaker grouping shared by the Speakers view and the speaker DOCX export.
//!
//! Ported from Buzz `buzz/speaker_transcript.py` (`group_speaker_segments`,
//! `SPEAKER_COLORS`). Adjacent segments with the same speaker join with a
//! space, or a newline when the gap since the previous group's end is at
//! least `paragraph_split_time`. An empty segment does not insert a leading
//! separator (Buzz `743317c`).

use crate::domain::{Millis, Segment};

/// Buzz `SPEAKER_COLORS`, in first-appearance order.
pub const SPEAKER_COLORS: [&str; 12] = [
    "#1976D2", "#C62828", "#2E7D32", "#6A1B9A", "#EF6C00", "#00838F", "#AD1457", "#5D4037",
    "#455A64", "#558B2F", "#283593", "#9E6C00",
];

/// Unassigned speaker label color used when a group has no speaker.
pub const UNASSIGNED_COLOR: &str = "#757575";

/// One adjacent same-speaker run, as the Speakers view displays it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeakerGroup {
    /// Trimmed speaker name, or empty for Unassigned.
    pub speaker: String,
    /// Joined segment text.
    pub text: String,
    /// First segment start.
    pub start: Millis,
    /// Last segment end.
    pub end: Millis,
}

/// Groups adjacent segments exactly as Buzz's Speakers view displays them.
///
/// Returns the groups and the speakers in order of first appearance.
pub fn group_speaker_segments(
    segments: &[Segment],
    paragraph_split_time: Millis,
) -> (Vec<SpeakerGroup>, Vec<String>) {
    let mut groups: Vec<SpeakerGroup> = Vec::new();
    let mut speaker_order: Vec<String> = Vec::new();

    for segment in segments {
        let speaker = segment.speaker.trim().to_string();
        let text = segment.text.trim().to_string();
        if !speaker.is_empty() && !speaker_order.iter().any(|known| known == &speaker) {
            speaker_order.push(speaker.clone());
        }

        if let Some(last) = groups.last_mut()
            && last.speaker == speaker
        {
            if !text.is_empty() {
                if !last.text.is_empty() {
                    let separator = if segment.start.0 - last.end.0 >= paragraph_split_time.0 {
                        "\n"
                    } else {
                        " "
                    };
                    last.text.push_str(separator);
                    last.text.push_str(&text);
                } else {
                    last.text = text;
                }
            }
            // Buzz always extends the group end, including an empty segment.
            last.end = segment.end;
        } else {
            groups.push(SpeakerGroup {
                speaker,
                text,
                start: segment.start,
                end: segment.end,
            });
        }
    }

    (groups, speaker_order)
}

/// Speakers present on `segments`, in first-appearance order, plus whether
/// any segment is unassigned.
pub fn speaker_names(segments: &[Segment]) -> (Vec<String>, bool) {
    let mut names = Vec::new();
    let mut has_unassigned = false;
    for segment in segments {
        let speaker = segment.speaker.trim();
        if speaker.is_empty() {
            has_unassigned = true;
        } else if !names.iter().any(|known| known == speaker) {
            names.push(speaker.to_string());
        }
    }
    (names, has_unassigned)
}

/// Color for `speaker` given first-appearance `order`. Empty speakers use
/// [`UNASSIGNED_COLOR`].
pub fn speaker_color(speaker: &str, order: &[String]) -> &'static str {
    if speaker.is_empty() {
        return UNASSIGNED_COLOR;
    }
    let index = order.iter().position(|known| known == speaker).unwrap_or(0);
    SPEAKER_COLORS[index % SPEAKER_COLORS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn seg(start: i64, end: i64, text: &str, speaker: &str) -> Segment {
        Segment {
            start: Millis(start),
            end: Millis(end),
            text: text.to_string(),
            translation: String::new(),
            speaker: speaker.to_string(),
        }
    }

    #[test]
    fn groups_adjacent_same_speaker_with_space() {
        let segments = vec![
            seg(0, 1000, "hello", "Alice"),
            seg(1000, 2000, "there", "Alice"),
            seg(2000, 3000, "hi", "Bob"),
        ];
        let (groups, order) = group_speaker_segments(&segments, Millis(2000));
        assert_eq!(order, vec!["Alice".to_string(), "Bob".to_string()]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].text, "hello there");
        assert_eq!(groups[0].speaker, "Alice");
        assert_eq!(groups[1].text, "hi");
    }

    #[test]
    fn paragraph_gap_inserts_newline() {
        let segments = vec![
            seg(0, 1000, "hello", "Alice"),
            seg(3000, 4000, "again", "Alice"),
        ];
        let (groups, _) = group_speaker_segments(&segments, Millis(2000));
        assert_eq!(groups[0].text, "hello\nagain");
    }

    #[test]
    fn empty_segment_does_not_insert_a_leading_separator() {
        let segments = vec![seg(0, 1000, "", "Alice"), seg(1000, 2000, "hello", "Alice")];
        let (groups, _) = group_speaker_segments(&segments, Millis(2000));
        assert_eq!(groups[0].text, "hello");
    }

    #[test]
    fn empty_trailing_segment_extends_the_group_end() {
        let segments = vec![seg(0, 1000, "hello", "Alice"), seg(1000, 2500, "", "Alice")];
        let (groups, _) = group_speaker_segments(&segments, Millis(2000));
        assert_eq!(groups[0].end, Millis(2500));
    }
}
