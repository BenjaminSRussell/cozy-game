//! Port of the logic in `src/systems/SeasonalAudioSystem.ts`: season/weather/hour classification, indoor
//! detection, and sample synthesis (BGM bed, thunder, noise). Stays in TypeScript: the `SeasonalAudioSystem`
//! class (AudioContext graph, gain fades, source nodes, mute button DOM, thunder cooldown against
//! `ctx.currentTime`). Thunder/noise take an explicit rng instead of `Math.random`.
use crate::math::{js_max, js_min};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BgmSeason {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl BgmSeason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Spring => "spring",
            Self::Summer => "summer",
            Self::Autumn => "autumn",
            Self::Winter => "winter",
        }
    }
}

pub fn bgm_notes(season: BgmSeason) -> [f64; 3] {
    match season {
        BgmSeason::Spring => [262.0, 330.0, 392.0],
        BgmSeason::Summer => [330.0, 415.0, 494.0],
        BgmSeason::Autumn => [196.0, 247.0, 294.0],
        BgmSeason::Winter => [174.0, 220.0, 262.0],
    }
}

pub const OUTDOOR_MUSIC_GAIN: f64 = 0.22;
pub const INDOOR_MUSIC_GAIN: f64 = 0.05;
pub const MUSIC_FADE_SECONDS: f64 = 0.8;
/// Seconds between thunder one-shots (`nextThunderAt = now + 7`).
pub const THUNDER_COOLDOWN_SECONDS: f64 = 7.0;

pub fn canonical_season(season: &str) -> BgmSeason {
    match season.trim().to_lowercase().as_str() {
        "fall" | "autumn" => BgmSeason::Autumn,
        "summer" => BgmSeason::Summer,
        "winter" => BgmSeason::Winter,
        _ => BgmSeason::Spring,
    }
}

/// Night window 8 PM through 2 AM, exclusive of 2:00.
pub fn is_cricket_hour(hour: f64) -> bool {
    if !hour.is_finite() {
        return false;
    }
    let wrapped = ((hour % 24.0) + 24.0) % 24.0;
    wrapped >= 20.0 || wrapped < 2.0
}

pub fn is_rainy_weather(weather: &str) -> bool {
    matches!(
        weather.trim().to_lowercase().as_str(),
        "rain" | "rainy" | "storm" | "flood"
    )
}

#[derive(Debug, Clone, Copy)]
pub struct StructureFootprint {
    pub position: (f64, f64),
    pub dimensions: Option<(f64, f64)>,
    pub size: Option<(f64, f64)>,
}

pub fn is_player_indoors(position: (f64, f64), buildings: Option<&[StructureFootprint]>) -> bool {
    let Some(buildings) = buildings else {
        return false;
    };
    let tx = position.0.floor();
    let ty = position.1.floor();
    buildings.iter().any(|b| {
        let dim = b.dimensions.or(b.size).unwrap_or((1.0, 1.0));
        let w = js_max(1.0, dim.0.floor());
        let h = js_max(1.0, dim.1.floor());
        let ox = b.position.0.floor();
        let oy = b.position.1.floor();
        tx >= ox && tx < ox + w && ty >= oy && ty < oy + h
    })
}

fn clamp1(v: f64) -> f64 {
    js_max(-1.0, js_min(1.0, v))
}

/// Deterministic seasonal bed (Float32Array semantics: each sample rounded to f32).
pub fn render_bgm(data: &mut [f32], sample_rate: f64, season: BgmSeason) {
    let notes = bgm_notes(season);
    let harmonic = match season {
        BgmSeason::Summer => 0.35,
        BgmSeason::Autumn => 0.12,
        _ => 0.0,
    };
    let amp = match season {
        BgmSeason::Winter => 0.2,
        BgmSeason::Autumn => 0.28,
        _ => 0.34,
    };
    let rate = if sample_rate > 0.0 {
        sample_rate
    } else {
        44100.0
    };
    for (i, out) in data.iter_mut().enumerate() {
        let t = i as f64 / rate;
        let mut sample = 0.0;
        for note in notes {
            sample += (2.0 * PI * note * t).sin();
            if harmonic != 0.0 {
                sample += harmonic * (2.0 * PI * note * 2.0 * t).sin();
            }
        }
        sample = (sample / notes.len() as f64) * amp;
        if season == BgmSeason::Winter {
            let beat = t % 2.0;
            if beat < 0.08 {
                sample += (2.0 * PI * 880.0 * t).sin() * (1.0 - beat / 0.08) * 0.15;
            }
        }
        *out = clamp1(sample) as f32;
    }
}

/// White noise in [-1, 1): `Math.random() * 2 - 1` per sample (used by rain and wind beds, which filter later).
pub fn white_noise(data: &mut [f32], rng: &mut dyn FnMut() -> f64) {
    for out in data.iter_mut() {
        *out = (rng() * 2.0 - 1.0) as f32;
    }
}

/// Rain bed (`startRain` fill): one-pole low-passed white noise, one rng draw per sample.
pub fn render_rain(data: &mut [f32], rng: &mut dyn FnMut() -> f64) {
    let mut low = 0.0_f64;
    for out in data.iter_mut() {
        let white = rng() * 2.0 - 1.0;
        low += 0.05 * (white - low);
        *out = clamp1(low * 3.5) as f32;
    }
}

/// Wind bed (`startWind` fill): low-passed noise with a slow gust envelope, one rng draw per sample.
pub fn render_wind(data: &mut [f32], rng: &mut dyn FnMut() -> f64) {
    let mut low = 0.0_f64;
    let n = data.len() as f64;
    for (i, out) in data.iter_mut().enumerate() {
        let white = rng() * 2.0 - 1.0;
        low += 0.03 * (white - low);
        let gust = 0.25 + 0.75 * (0.5 + 0.5 * ((2.0 * PI * i as f64) / n).sin());
        *out = clamp1(low * 6.0 * gust) as f32;
    }
}

/// Cricket bed (`startCrickets` fill): deterministic gated 4.7 kHz chirps.
pub fn render_crickets(data: &mut [f32], sample_rate: f64) {
    let rate = if sample_rate > 0.0 {
        sample_rate
    } else {
        44100.0
    };
    for (i, out) in data.iter_mut().enumerate() {
        let t = i as f64 / rate;
        let gate = (2.0 * PI * 14.0 * t).sin();
        let chirp = if gate > 0.85 {
            (gate - 0.85) / 0.15
        } else {
            0.0
        };
        *out = ((2.0 * PI * 4700.0 * t).sin() * chirp * 0.5) as f32;
    }
}

/// Thunder one-shot: decaying noise plus a 55 Hz boom. One rng draw per sample.
pub fn render_thunder(data: &mut [f32], sample_rate: f64, rng: &mut dyn FnMut() -> f64) {
    let rate = if sample_rate > 0.0 {
        sample_rate
    } else {
        44100.0
    };
    for (i, out) in data.iter_mut().enumerate() {
        let t = i as f64 / rate;
        let env = (-t * 4.0).exp();
        let noise = (rng() * 2.0 - 1.0) * env;
        let boom = (2.0 * PI * 55.0 * t).sin() * env;
        *out = clamp1(boom * 0.8 + noise * 0.5) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_fall_onto_autumn() {
        assert_eq!(canonical_season("Fall"), BgmSeason::Autumn);
        assert_eq!(canonical_season(" autumn "), BgmSeason::Autumn);
        assert_eq!(canonical_season("SUMMER"), BgmSeason::Summer);
        assert_eq!(canonical_season("winter"), BgmSeason::Winter);
        assert_eq!(canonical_season("spring"), BgmSeason::Spring);
        assert_eq!(canonical_season(""), BgmSeason::Spring);
    }

    #[test]
    fn cricket_hours() {
        for h in [20.0, 23.5, 0.0, 1.5, 24.0] {
            assert!(is_cricket_hour(h), "{h}");
        }
        for h in [2.0, 19.99, 8.0, f64::NAN] {
            assert!(!is_cricket_hour(h), "{h}");
        }
    }

    #[test]
    fn rainy_weather() {
        for w in ["rain", "Rainy", "storm", "flood"] {
            assert!(is_rainy_weather(w));
        }
        assert!(!is_rainy_weather("drought") && !is_rainy_weather("clear"));
    }

    #[test]
    fn indoors_footprint() {
        let house = [StructureFootprint {
            position: (1.0, 1.0),
            dimensions: Some((2.0, 1.0)),
            size: None,
        }];
        assert!(is_player_indoors((1.2, 1.2), Some(&house)));
        assert!(!is_player_indoors((3.0, 1.0), Some(&house)));
        assert!(!is_player_indoors((0.0, 0.0), None));
    }

    #[test]
    fn four_distinct_beds() {
        let seasons = [
            BgmSeason::Spring,
            BgmSeason::Summer,
            BgmSeason::Autumn,
            BgmSeason::Winter,
        ];
        let beds: Vec<Vec<f32>> = seasons
            .iter()
            .map(|s| {
                let mut d = vec![0.0f32; 800];
                render_bgm(&mut d, 400.0, *s);
                d
            })
            .collect();
        for i in 0..4 {
            for j in i + 1..4 {
                assert_ne!(beds[i], beds[j]);
            }
        }
        let mut again = vec![0.0f32; 800];
        render_bgm(&mut again, 400.0, canonical_season("fall"));
        assert_eq!(again, beds[2]);
    }

    #[test]
    fn thunder_in_range_and_draws_per_sample() {
        let mut n = 0;
        let mut d = vec![0.0f32; 64];
        render_thunder(&mut d, 0.0, &mut || {
            n += 1;
            0.75
        });
        assert_eq!(n, 64);
        assert!(d.iter().all(|s| (-1.0..=1.0).contains(s)));
    }
}
