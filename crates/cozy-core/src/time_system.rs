//! Port of `src/systems/TimeSystem.ts`.
//! Wall-clock input is explicit: every call that used `Date.now()` takes `now_ms` (UTC epoch ms) and a
//! `tz_offset_min` (minutes EAST of UTC, i.e. `-Date.getTimezoneOffset()`), so results are deterministic.
//! `local_midnight_ms` is `new Date(now).setHours(0,0,0,0)` (UTC ms of local midnight): game time is the REAL elapsed
//! time since then, so a DST day is 23/25 hours long, exactly like the original.
use crate::types::{Season, Vector2D};
use serde::{Deserialize, Serialize};

pub const DAYS_PER_SEASON: u32 = 28;
pub const SEASON_ORDER: [Season; 4] = [
    Season::Spring,
    Season::Summer,
    Season::Autumn,
    Season::Winter,
];

const DAY_DURATION_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
const GAME_MINUTES_PER_REAL_SECOND: f64 = 0.1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTime {
    pub real_time: f64,
    pub game_time: f64,
    pub day: f64,
    pub season: Season,
    pub year: f64,
    pub is_new_day: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonCalendar {
    pub season: Season,
    pub day: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonAdvance {
    pub season_changed: bool,
    pub previous: SeasonCalendar,
    pub current: SeasonCalendar,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RockNode {
    pub id: String,
    pub position: Vector2D,
    pub resource_type: String,
    pub available: bool,
    pub last_harvested: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FossilLocation {
    pub id: String,
    pub position: Vector2D,
    pub resource_type: String,
    pub fossil_type: String,
    pub available: bool,
    pub last_harvested: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopStock {
    pub item_id: String,
    pub quantity: f64,
    pub price: f64,
    pub daily_restock: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialoguePool {
    pub npc_id: String,
    pub dialogue_ids: Vec<String>,
    pub last_used: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyResetSystem {
    pub last_reset: f64,
    pub rock_resources: Vec<RockNode>,
    pub fossil_spots: Vec<FossilLocation>,
    pub shop_inventory: Vec<ShopStock>,
    pub villager_dialogues: Vec<DialoguePool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeSave {
    pub time: GameTime,
    pub daily_reset: DailyResetSystem,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<SeasonCalendar>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeSystem {
    pub current_time: GameTime,
    pub daily_reset: DailyResetSystem,
    pub season_calendar: SeasonCalendar,
    /// Zone offset in effect at `daily_reset.last_reset` (JS recomputes the local date of that instant). `None` after
    /// `load()`: the current offset is assumed.
    #[serde(default)]
    pub last_reset_tz: Option<f64>,
}

type Rand<'a> = &'a mut dyn FnMut() -> f64;

/// Days since 1970-01-01 -> (year, month 0..=11, day-of-month 1..=31).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m - 1, d)
}

fn local_ms(now_ms: f64, tz_offset_min: f64) -> i64 {
    (now_ms + tz_offset_min * 60_000.0).floor() as i64
}

/// Local (year, month 0..=11, date) for a UTC timestamp and zone offset.
pub fn local_ymd(now_ms: f64, tz_offset_min: f64) -> (i64, u32, u32) {
    civil_from_days(local_ms(now_ms, tz_offset_min).div_euclid(86_400_000))
}

pub fn calculate_game_time(now_ms: f64, local_midnight_ms: f64) -> f64 {
    let minutes = (now_ms - local_midnight_ms) / (1000.0 * 60.0);
    (minutes * GAME_MINUTES_PER_REAL_SECOND).floor() % (24.0 * 60.0)
}

pub fn calculate_season(now_ms: f64, tz_offset_min: f64) -> Season {
    let (_, month, _) = local_ymd(now_ms, tz_offset_min);
    match month {
        2..=4 => Season::Spring,
        5..=7 => Season::Summer,
        8..=10 => Season::Autumn,
        _ => Season::Winter,
    }
}

fn season_index(s: Season) -> usize {
    SEASON_ORDER.iter().position(|x| *x == s).unwrap_or(0)
}

fn pick(len: usize, r: f64) -> usize {
    (r * len as f64).floor() as usize
}

fn generate_rock_nodes(rng: Rand) -> Vec<RockNode> {
    let types = ["stone", "stone", "stone", "iron", "iron", "gold", "diamond"];
    (0..6)
        .map(|i| {
            let x = rng() * 100.0;
            let y = rng() * 100.0;
            let t = types[pick(types.len(), rng())];
            RockNode {
                id: format!("rock_{i}"),
                position: Vector2D { x, y },
                resource_type: t.to_string(),
                available: true,
                last_harvested: 0.0,
            }
        })
        .collect()
}

fn generate_fossil_locations(rng: Rand) -> Vec<FossilLocation> {
    let types = [
        "triceratops",
        "trex",
        "stegosaurus",
        "pterodactyl",
        "mammoth",
    ];
    (0..4)
        .map(|i| {
            let x = rng() * 100.0;
            let y = rng() * 100.0;
            let t = types[pick(types.len(), rng())];
            FossilLocation {
                id: format!("fossil_{i}"),
                position: Vector2D { x, y },
                resource_type: "fossil".into(),
                fossil_type: t.to_string(),
                available: true,
                last_harvested: 0.0,
            }
        })
        .collect()
}

fn generate_shop_stock(rng: Rand) -> Vec<ShopStock> {
    let items = [
        ("wheat_seeds", 10.0),
        ("carrot_seeds", 15.0),
        ("tomato_seeds", 20.0),
        ("corn_seeds", 25.0),
        ("basic_fertilizer", 30.0),
        ("watering_can", 50.0),
    ];
    items
        .iter()
        .map(|(id, base)| {
            let quantity = (rng() * 5.0).floor() + 3.0;
            let price = (base * (0.8 + rng() * 0.4)).floor();
            ShopStock {
                item_id: (*id).to_string(),
                quantity,
                price,
                daily_restock: true,
            }
        })
        .collect()
}

fn generate_dialogue_pools() -> Vec<DialoguePool> {
    ["villager_1", "villager_2", "villager_3"]
        .iter()
        .map(|npc| DialoguePool {
            npc_id: (*npc).to_string(),
            dialogue_ids: (0..5).map(|i| format!("{npc}_dialogue_{i}")).collect(),
            last_used: 0.0,
        })
        .collect()
}

impl TimeSystem {
    pub fn new(now_ms: f64, tz_offset_min: f64, local_midnight_ms: f64, rng: Rand) -> Self {
        let current_time = GameTime {
            real_time: now_ms,
            game_time: calculate_game_time(now_ms, local_midnight_ms),
            day: (now_ms / DAY_DURATION_MS).floor(),
            season: calculate_season(now_ms, tz_offset_min),
            year: local_ymd(now_ms, tz_offset_min).0 as f64,
            is_new_day: true,
        };
        let rock_resources = generate_rock_nodes(rng);
        let fossil_spots = generate_fossil_locations(rng);
        let shop_inventory = generate_shop_stock(rng);
        let daily_reset = DailyResetSystem {
            last_reset: now_ms,
            rock_resources,
            fossil_spots,
            shop_inventory,
            villager_dialogues: generate_dialogue_pools(),
        };
        Self {
            current_time,
            daily_reset,
            season_calendar: SeasonCalendar {
                season: Season::Spring,
                day: 1,
            },
            last_reset_tz: Some(tz_offset_min),
        }
    }

    /// Called every frame with the current wall clock.
    pub fn update(&mut self, now_ms: f64, tz_offset_min: f64, local_midnight_ms: f64, rng: Rand) {
        let previous_day = self.current_time.day;
        let t = &mut self.current_time;
        t.real_time = now_ms;
        t.game_time = calculate_game_time(now_ms, local_midnight_ms);
        t.day = (now_ms / DAY_DURATION_MS).floor();
        t.season = calculate_season(now_ms, tz_offset_min);
        t.year = local_ymd(now_ms, tz_offset_min).0 as f64;
        t.is_new_day = t.day > previous_day;
        if self.should_perform_daily_reset(now_ms, tz_offset_min) {
            self.perform_daily_reset(now_ms, tz_offset_min, rng);
        }
    }

    fn should_perform_daily_reset(&self, now_ms: f64, tz: f64) -> bool {
        local_ymd(now_ms, tz)
            != local_ymd(
                self.daily_reset.last_reset,
                self.last_reset_tz.unwrap_or(tz),
            )
    }

    fn perform_daily_reset(&mut self, now_ms: f64, tz: f64, rng: Rand) {
        for r in &mut self.daily_reset.rock_resources {
            r.available = true;
            r.last_harvested = 0.0;
        }
        for f in &mut self.daily_reset.fossil_spots {
            f.available = true;
            f.last_harvested = 0.0;
        }
        self.daily_reset.shop_inventory = generate_shop_stock(rng);
        self.daily_reset.villager_dialogues = generate_dialogue_pools();
        self.daily_reset.last_reset = now_ms;
        self.last_reset_tz = Some(tz);
    }

    pub fn get_current_time(&self) -> GameTime {
        self.current_time.clone()
    }

    pub fn get_daily_reset(&self) -> DailyResetSystem {
        self.daily_reset.clone()
    }

    pub fn mine_rock(&mut self, rock_id: &str, now_ms: f64) -> bool {
        match self
            .daily_reset
            .rock_resources
            .iter_mut()
            .find(|r| r.id == rock_id)
        {
            Some(r) if r.available => {
                r.available = false;
                r.last_harvested = now_ms;
                true
            }
            _ => false,
        }
    }

    pub fn excavate_fossil(&mut self, fossil_id: &str, now_ms: f64) -> bool {
        match self
            .daily_reset
            .fossil_spots
            .iter_mut()
            .find(|f| f.id == fossil_id)
        {
            Some(f) if f.available => {
                f.available = false;
                f.last_harvested = now_ms;
                true
            }
            _ => false,
        }
    }

    pub fn get_available_rocks(&self) -> Vec<RockNode> {
        self.daily_reset
            .rock_resources
            .iter()
            .filter(|r| r.available)
            .cloned()
            .collect()
    }

    pub fn get_available_fossils(&self) -> Vec<FossilLocation> {
        self.daily_reset
            .fossil_spots
            .iter()
            .filter(|f| f.available)
            .cloned()
            .collect()
    }

    pub fn get_shop_inventory(&self) -> Vec<ShopStock> {
        self.daily_reset.shop_inventory.clone()
    }

    pub fn get_dialogue_pool(&self, npc_id: &str) -> Option<DialoguePool> {
        self.daily_reset
            .villager_dialogues
            .iter()
            .find(|p| p.npc_id == npc_id)
            .cloned()
    }

    /// e.g. "6:00 AM". Minute is taken modulo 60 so an hour boundary is :00, never :60.
    pub fn get_time_string(&self) -> String {
        let total = self.current_time.game_time.rem_euclid(1440.0);
        let hour = ((total / 60.0).floor() as i64) % 24;
        let minute = (total % 60.0).floor() as i64;
        let period = if hour >= 12 { "PM" } else { "AM" };
        let display = if hour % 12 == 0 { 12 } else { hour % 12 };
        format!("{display}:{minute:02} {period}")
    }

    pub fn format_game_time(&self) -> String {
        self.get_time_string()
    }

    pub fn is_morning(&self) -> bool {
        let h = (self.current_time.game_time / 60.0).floor();
        (6.0..12.0).contains(&h)
    }

    pub fn is_evening(&self) -> bool {
        let h = (self.current_time.game_time / 60.0).floor();
        (18.0..22.0).contains(&h)
    }

    pub fn get_season_calendar(&self) -> SeasonCalendar {
        self.season_calendar
    }

    /// Day is floored and clamped to 1..=28; non-finite is ignored.
    pub fn set_season_calendar(&mut self, season: Season, day: f64) {
        let whole = day.floor();
        if !whole.is_finite() {
            return;
        }
        let clamped = whole.clamp(1.0, DAYS_PER_SEASON as f64) as u32;
        self.season_calendar = SeasonCalendar {
            season,
            day: clamped,
        };
    }

    /// Day 28 rolls into day 1 of the next season: spring -> summer -> autumn -> winter -> spring.
    pub fn advance_season_calendar(&mut self) -> SeasonAdvance {
        let previous = self.season_calendar;
        self.season_calendar = if previous.day >= DAYS_PER_SEASON {
            let next = SEASON_ORDER[(season_index(previous.season) + 1) % SEASON_ORDER.len()];
            SeasonCalendar {
                season: next,
                day: 1,
            }
        } else {
            SeasonCalendar {
                season: previous.season,
                day: previous.day + 1,
            }
        };
        let current = self.season_calendar;
        SeasonAdvance {
            season_changed: previous.season != current.season,
            previous,
            current,
        }
    }

    pub fn save(&self) -> TimeSave {
        TimeSave {
            time: self.current_time.clone(),
            daily_reset: self.daily_reset.clone(),
            calendar: Some(self.season_calendar),
        }
    }

    pub fn load(&mut self, data: TimeSave) {
        self.current_time = data.time;
        self.daily_reset = data.daily_reset;
        self.last_reset_tz = None;
        if let Some(c) = data.calendar {
            self.set_season_calendar(c.season, c.day as f64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng() -> impl FnMut() -> f64 {
        let mut s = 0.37_f64;
        move || {
            s = (s * 9301.0 + 0.49297).fract();
            s
        }
    }

    fn at_minutes(total: f64) -> TimeSystem {
        let mut r = rng();
        let mut sys = TimeSystem::new(0.0, 0.0, 0.0, &mut r);
        sys.load(TimeSave {
            time: GameTime {
                real_time: 0.0,
                game_time: total,
                day: 1.0,
                season: Season::Spring,
                year: 1.0,
                is_new_day: false,
            },
            daily_reset: DailyResetSystem {
                last_reset: 0.0,
                rock_resources: vec![],
                fossil_spots: vec![],
                shop_inventory: vec![],
                villager_dialogues: vec![],
            },
            calendar: None,
        });
        sys
    }

    #[test]
    fn time_string_never_emits_minute_60() {
        assert_eq!(at_minutes(839.0).get_time_string(), "1:59 PM");
        assert_eq!(at_minutes(840.0).get_time_string(), "2:00 PM");
        assert_eq!(at_minutes(0.0).get_time_string(), "12:00 AM");
        assert_eq!(at_minutes(1440.0).get_time_string(), "12:00 AM");
        for hour in 0..24 {
            let h = f64::from(hour);
            let at59 = at_minutes(h * 60.0 + 59.0).get_time_string();
            let next = at_minutes(h * 60.0 + 60.0);
            assert!(at59.contains(":59 "));
            assert!(next.get_time_string().contains(":00 "));
            assert!(!at59.contains(":60"));
            assert_eq!(next.get_time_string(), next.format_game_time());
        }
    }

    #[test]
    fn season_rolls_over_at_day_28() {
        let mut r = rng();
        let mut sys = TimeSystem::new(0.0, 0.0, 0.0, &mut r);
        assert_eq!(
            sys.get_season_calendar(),
            SeasonCalendar {
                season: Season::Spring,
                day: 1
            }
        );
        let b = [
            (Season::Spring, Season::Summer),
            (Season::Summer, Season::Autumn),
            (Season::Autumn, Season::Winter),
            (Season::Winter, Season::Spring),
        ];
        for (from, to) in b {
            sys.set_season_calendar(from, 27.0);
            let same = sys.advance_season_calendar();
            assert!(!same.season_changed);
            assert_eq!(
                same.previous,
                SeasonCalendar {
                    season: from,
                    day: 27
                }
            );
            assert_eq!(
                same.current,
                SeasonCalendar {
                    season: from,
                    day: 28
                }
            );
            let next = sys.advance_season_calendar();
            assert!(next.season_changed);
            assert_eq!(
                next.previous,
                SeasonCalendar {
                    season: from,
                    day: 28
                }
            );
            assert_eq!(next.current, SeasonCalendar { season: to, day: 1 });
            assert_eq!(
                sys.get_season_calendar(),
                SeasonCalendar { season: to, day: 1 }
            );
        }
    }

    #[test]
    fn calendar_restores_from_save() {
        let mut r = rng();
        let mut sys = TimeSystem::new(0.0, 0.0, 0.0, &mut r);
        sys.set_season_calendar(Season::Autumn, 28.0);
        let saved = sys.save();
        let mut loaded = TimeSystem::new(0.0, 0.0, 0.0, &mut r);
        loaded.load(saved);
        assert_eq!(
            loaded.get_season_calendar(),
            SeasonCalendar {
                season: Season::Autumn,
                day: 28
            }
        );
        assert_eq!(
            loaded.advance_season_calendar().current,
            SeasonCalendar {
                season: Season::Winter,
                day: 1
            }
        );
    }

    #[test]
    fn civil_dates_and_daily_reset() {
        assert_eq!(civil_from_days(0), (1970, 0, 1));
        assert_eq!(civil_from_days(19_723), (2024, 0, 1));
        assert_eq!(civil_from_days(-1), (1969, 11, 31));
        let mut r = rng();
        let t0 = 1_700_000_000_000.0;
        let mut sys = TimeSystem::new(t0, 0.0, t0 - t0.rem_euclid(86_400_000.0), &mut r);
        assert!(sys.mine_rock("rock_0", t0));
        assert!(!sys.mine_rock("rock_0", t0));
        sys.update(
            t0 + 3_600_000.0,
            0.0,
            t0 - t0.rem_euclid(86_400_000.0),
            &mut r,
        );
        assert!(sys.get_available_rocks().len() == 5);
        sys.update(
            t0 + 86_400_000.0,
            0.0,
            t0 - t0.rem_euclid(86_400_000.0) + 86_400_000.0,
            &mut r,
        );
        assert_eq!(sys.get_available_rocks().len(), 6);
        assert_eq!(calculate_season(t0, 0.0), Season::Autumn);
    }
}
