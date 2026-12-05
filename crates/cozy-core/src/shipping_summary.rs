//! Port of `src/components/shippingSummary.ts` (pure logic only; `matchMedia` / rolling-total timers stay in TS).
use crate::types::ShippedTodayEntry;
use serde::{Deserialize, Serialize};

/// 6:00 AM. New games start here, and end-of-day Continue lands here.
pub const SUNRISE_MINUTE: f64 = 360.0;
pub const DAY_MINUTES: f64 = 1440.0;
/// Last hour before the midnight day roll, while shippedToday is still this day's list.
pub const END_OF_DAY_MINUTE: f64 = 23.0 * 60.0;
pub const EMPTY_SHIPMENT_TALLY: &str = "Nothing shipped today.";

pub fn normalize_day_time(day_time: f64) -> f64 {
    if !day_time.is_finite() {
        return 0.0;
    }
    let wrapped = day_time % DAY_MINUTES;
    if wrapped < 0.0 {
        wrapped + DAY_MINUTES
    } else {
        wrapped
    }
}

pub fn is_end_of_day(day_time: f64) -> bool {
    normalize_day_time(day_time) >= END_OF_DAY_MINUTE
}

/// Minutes advanceTime needs to reach the next 6:00 AM.
pub fn minutes_until_next_sunrise(day_time: f64) -> f64 {
    let current = normalize_day_time(day_time);
    if current < SUNRISE_MINUTE {
        return SUNRISE_MINUTE - current;
    }
    (DAY_MINUTES - current) + SUNRISE_MINUTE
}

pub fn continue_end_of_day(day_time: f64, mut advance_time: impl FnMut(f64)) {
    advance_time(minutes_until_next_sunrise(day_time));
}

pub fn shipment_gold_total(rows: &[ShippedTodayEntry]) -> f64 {
    rows.iter().fold(0.0, |sum, row| {
        sum + if row.gold.is_finite() { row.gold } else { 0.0 }
    })
}

/// JS `Math.round`: ties go toward +infinity.
fn js_round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}

/// `rounded.toLocaleString('en-US')` after rounding to 2 decimals.
pub fn format_shipment_gold(gold: f64) -> String {
    if !gold.is_finite() {
        return "0".into();
    }
    let rounded = js_round(gold * 100.0) / 100.0;
    let negative = rounded < 0.0;
    let text = format!("{:.2}", rounded.abs());
    let (int_part, frac) = text.split_once('.').unwrap_or((&text, ""));
    let mut grouped = String::new();
    for (i, ch) in int_part.chars().enumerate() {
        if i > 0 && (int_part.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let frac = frac.trim_end_matches('0');
    let mut out = String::new();
    if negative && (grouped != "0" || !frac.is_empty()) {
        out.push('-');
    }
    out.push_str(&grouped);
    if !frac.is_empty() {
        out.push('.');
        out.push_str(frac);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShippingSummaryLine {
    pub name: String,
    pub quantity: f64,
    pub gold: f64,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShippingSummaryView {
    pub lines: Vec<ShippingSummaryLine>,
    pub total: f64,
    pub empty: bool,
}

/// Item lines plus a total equal to the sum of row gold. An empty list stays empty.
pub fn shipping_summary_view(rows: &[ShippedTodayEntry]) -> ShippingSummaryView {
    let lines: Vec<ShippingSummaryLine> = rows
        .iter()
        .map(|row| ShippingSummaryLine {
            name: row.name.clone(),
            quantity: row.quantity,
            gold: row.gold,
            label: format!(
                "{}x {}  +{}g",
                crate::js_fmt::num(row.quantity),
                row.name,
                format_shipment_gold(row.gold)
            ),
        })
        .collect();
    ShippingSummaryView {
        total: shipment_gold_total(rows),
        empty: lines.is_empty(),
        lines,
    }
}

pub fn shipping_total_label(rows: &[ShippedTodayEntry]) -> String {
    format!(
        "Total: +{}g",
        format_shipment_gold(shipment_gold_total(rows))
    )
}

/// One step of the total. Reduced motion jumps straight to the final number.
pub fn next_rolling_total(current: f64, target: f64, reduced_motion: bool) -> f64 {
    if reduced_motion || !target.is_finite() {
        return target;
    }
    if !current.is_finite() || current == target {
        return target;
    }
    let delta = target - current;
    let step = f64::max(1.0, delta.abs() / 20.0);
    let sign = if delta > 0.0 {
        1.0
    } else if delta < 0.0 {
        -1.0
    } else {
        0.0
    };
    let next = current + sign * f64::min(step, delta.abs());
    if (target - next).abs() < 0.01 {
        return target;
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<ShippedTodayEntry> {
        vec![
            ShippedTodayEntry {
                name: "Wheat".into(),
                quantity: 2.0,
                gold: 30.0,
            },
            ShippedTodayEntry {
                name: "Milk (silver)".into(),
                quantity: 1.0,
                gold: 125.0,
            },
        ]
    }

    #[test]
    fn total_is_the_sum_of_row_gold() {
        let rows = rows();
        let view = shipping_summary_view(&rows);
        let sum: f64 = rows.iter().map(|r| r.gold).sum();
        assert_eq!(view.lines.len(), rows.len());
        assert_eq!(shipment_gold_total(&rows), sum);
        assert_eq!(view.total, sum);
        assert_eq!(view.lines.iter().map(|l| l.gold).sum::<f64>(), view.total);
        assert_eq!(shipping_total_label(&rows), "Total: +155g");
        assert!(view.lines[0].label.contains("Wheat") && view.lines[0].label.contains("30"));
        assert!(view.lines[1].label.contains("125"));
        assert!(!view.empty);
        assert_eq!(view.lines[0].label, "2x Wheat  +30g");
    }

    #[test]
    fn empty_tally_has_no_sample_lines() {
        let view = shipping_summary_view(&[]);
        assert!(view.empty && view.lines.is_empty());
        assert_eq!(view.total, 0.0);
        assert_eq!(shipping_total_label(&[]), "Total: +0g");
        assert_eq!(EMPTY_SHIPMENT_TALLY, "Nothing shipped today.");
    }

    #[test]
    fn rolling_total_jumps_with_reduced_motion_and_steps_otherwise() {
        let sum = shipment_gold_total(&rows());
        assert_eq!(next_rolling_total(0.0, sum, true), sum);
        let step = next_rolling_total(0.0, sum, false);
        assert!(step < sum && step > 0.0);
    }

    #[test]
    fn continue_advances_to_next_sunrise() {
        let mut calls = vec![];
        assert_eq!(minutes_until_next_sunrise(23.0 * 60.0), 420.0);
        continue_end_of_day(23.0 * 60.0, |m| calls.push(m));
        assert_eq!(calls, vec![420.0]);
        assert_eq!(minutes_until_next_sunrise(100.0), 260.0);
        assert!(is_end_of_day(1439.0) && !is_end_of_day(100.0));
    }

    #[test]
    fn gold_formats_with_grouping_and_two_decimals() {
        assert_eq!(format_shipment_gold(1234567.891), "1,234,567.89");
        assert_eq!(format_shipment_gold(15.5), "15.5");
        assert_eq!(format_shipment_gold(f64::NAN), "0");
        assert_eq!(format_shipment_gold(0.1 + 0.2), "0.3");
    }
}
