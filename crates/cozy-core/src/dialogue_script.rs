//! Typewriter reveal and press logic of the dialogue box (`dialogueScript.ts`). Lengths and
//! slice positions count UTF-16 code units, like JavaScript strings.
use crate::math::{js_max, js_min};
use serde::Serialize;

/// Characters revealed each second while a line types on.
pub const DIALOGUE_CHARS_PER_SECOND: f64 = 30.0;

/// Expression name: anything but the three known ones is `neutral`.
pub fn dialogue_expression(value: Option<&str>) -> &'static str {
    match value {
        Some("happy") => "happy",
        Some("surprised") => "surprised",
        Some("sad") => "sad",
        _ => "neutral",
    }
}

pub fn dialogue_chars_for_elapsed(elapsed_ms: f64) -> f64 {
    if !elapsed_ms.is_finite() || elapsed_ms <= 0.0 {
        return 0.0;
    }
    ((elapsed_ms * DIALOGUE_CHARS_PER_SECOND) / 1000.0).floor()
}

/// Revealed slice of a line. Reduced motion shows the whole line at once.
pub fn revealed_dialogue_text(line: &str, typed: f64, reduced_motion: bool) -> String {
    if reduced_motion {
        return line.to_string();
    }
    if !typed.is_finite() || typed <= 0.0 {
        return String::new();
    }
    let units: Vec<u16> = line.encode_utf16().collect();
    let take = (typed.floor() as usize).min(units.len());
    String::from_utf16_lossy(&units[..take])
}

pub fn dialogue_option_label(index: f64, label: &str) -> String {
    format!("{}. {label}", crate::js_fmt::num(index + 1.0))
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PressResult {
    pub typed: f64,
    #[serde(rename = "continue")]
    pub continue_: bool,
}

fn clamp_count(value: f64, length: f64) -> f64 {
    if value.is_finite() {
        js_min(length, js_max(0.0, value.floor()))
    } else {
        0.0
    }
}

/// A press mid-line finishes the line. A press on a finished line continues, unless branching
/// options are the way forward.
pub fn dialogue_press_result(revealed: f64, line_length: f64, has_options: bool) -> PressResult {
    let length = js_max(0.0, line_length.floor());
    let shown = clamp_count(revealed, length);
    if shown < length {
        return PressResult {
            typed: length,
            continue_: false,
        };
    }
    PressResult {
        typed: length,
        continue_: !has_options,
    }
}

/// Elapsed typewriter count. Never rewinds a line that was skipped ahead.
pub fn next_typed_count(current: f64, elapsed_count: f64, line_length: f64) -> f64 {
    let length = js_max(0.0, line_length.floor());
    js_max(
        clamp_count(current, length),
        clamp_count(elapsed_count, length),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = "abcdefghijklmnopqrstuvwxyz0123";

    #[test]
    fn types_at_thirty_characters_per_second_and_does_not_rewind() {
        assert_eq!(LINE.len(), 30);
        assert_eq!(dialogue_chars_for_elapsed(0.0), 0.0);
        assert_eq!(dialogue_chars_for_elapsed(-5.0), 0.0);
        assert_eq!(dialogue_chars_for_elapsed(f64::NAN), 0.0);
        assert_eq!(dialogue_chars_for_elapsed(500.0), 15.0);
        assert_eq!(dialogue_chars_for_elapsed(999.0), 29.0);
        assert_eq!(dialogue_chars_for_elapsed(1000.0), 30.0);
        assert_eq!(
            revealed_dialogue_text(LINE, dialogue_chars_for_elapsed(500.0), false).len(),
            15
        );
        assert_eq!(
            revealed_dialogue_text(LINE, dialogue_chars_for_elapsed(1000.0), false),
            LINE
        );
        assert_eq!(revealed_dialogue_text(LINE, 0.0, true), LINE);
        assert_eq!(revealed_dialogue_text(LINE, 4.0, false), "abcd");
        assert_eq!(revealed_dialogue_text(LINE, 99.0, false), LINE);
        assert_eq!(next_typed_count(30.0, 5.0, 30.0), 30.0);
        assert_eq!(next_typed_count(4.0, 5.0, 30.0), 5.0);
        assert_eq!(next_typed_count(f64::NAN, 99.0, 30.0), 30.0);
    }

    #[test]
    fn press_finishes_the_line_then_continues_without_branches() {
        let r = dialogue_press_result(4.0, 30.0, false);
        assert_eq!((r.typed, r.continue_), (30.0, false));
        let r = dialogue_press_result(30.0, 30.0, false);
        assert_eq!((r.typed, r.continue_), (30.0, true));
        let r = dialogue_press_result(30.0, 30.0, true);
        assert_eq!((r.typed, r.continue_), (30.0, false));
        assert_eq!(
            dialogue_option_label(0.0, "First branch"),
            "1. First branch"
        );
        assert_eq!(
            dialogue_option_label(1.0, "Second branch"),
            "2. Second branch"
        );
        assert_eq!(dialogue_expression(Some("sad")), "sad");
        assert_eq!(dialogue_expression(Some("nope")), "neutral");
        assert_eq!(dialogue_expression(None), "neutral");
    }

    #[test]
    fn slices_by_utf16_units() {
        assert_eq!(revealed_dialogue_text("a\u{1F600}b", 1.0, false), "a");
        assert_eq!(
            revealed_dialogue_text("a\u{1F600}b", 3.0, false),
            "a\u{1F600}"
        );
    }
}
