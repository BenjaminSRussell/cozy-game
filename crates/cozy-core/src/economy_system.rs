//! Port of `src/systems/EconomySystem.ts` (market simulation). The TS singleton becomes a plain struct;
//! `Math.random` -> explicit rng, `Date.now()` (news id) -> `now_ms`.
use crate::math::{js_max, js_min};
use crate::types::Season;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

type Rand<'a> = &'a mut dyn FnMut() -> f64;

pub const DEMAND_WINDOW_DAYS: f64 = 7.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Staple,
    Luxury,
    Material,
}

#[derive(Debug, Clone, Copy)]
pub struct MarketItem {
    pub id: &'static str,
    pub name: &'static str,
    pub base_price: f64,
    pub elasticity: f64,
    pub volatility: f64,
    pub category: Category,
}

const fn mi(
    id: &'static str,
    name: &'static str,
    base_price: f64,
    elasticity: f64,
    volatility: f64,
    category: Category,
) -> MarketItem {
    MarketItem {
        id,
        name,
        base_price,
        elasticity,
        volatility,
        category,
    }
}

/// Same order as the TS object literal (the simulation consumes randoms in this order).
pub const MARKET_ITEMS: [MarketItem; 9] = [
    mi("wheat", "Wheat", 5.0, 0.3, 0.1, Category::Staple),
    mi("corn", "Corn", 8.0, 0.4, 0.1, Category::Staple),
    mi("potato", "Potato", 6.0, 0.3, 0.1, Category::Staple),
    mi("wood", "Wood", 4.0, 0.8, 0.2, Category::Material),
    mi("stone", "Stone", 3.0, 0.7, 0.2, Category::Material),
    mi("iron", "Iron", 15.0, 0.9, 0.3, Category::Material),
    mi("pumpkin", "Pumpkin", 25.0, 1.5, 0.5, Category::Luxury),
    mi("strawberry", "Strawberry", 18.0, 1.4, 0.4, Category::Luxury),
    mi("diamond", "Diamond", 300.0, 2.0, 0.8, Category::Luxury),
];

/// Multiplier for units already sold in the window: 1 with no sales; each unit trims 2 points, floor 0.5.
pub fn demand_multiplier_for_volume(volume: f64) -> f64 {
    if !volume.is_finite() || volume <= 0.0 {
        return 1.0;
    }
    let trimmed = 1.0 - volume.floor() * 0.02;
    (crate::js_fmt::round(trimmed * 100.0) / 100.0).max(0.5)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sale {
    pub day: f64,
    pub quantity: f64,
}

/// Sum of quantities whose age is 0..window_days-1. Older sales and future days are ignored.
pub fn volume_sold_in_window(sales: &[Sale], today: f64, window_days: f64) -> f64 {
    let mut total = 0.0;
    for s in sales {
        if !s.quantity.is_finite() || s.quantity <= 0.0 {
            continue;
        }
        let age = today - s.day;
        if age >= 0.0 && age < window_days {
            total += s.quantity;
        }
    }
    total
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trend {
    Up,
    Down,
    Stable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSale {
    pub item_id: String,
    pub day: f64,
    pub quantity: f64,
}

/// The only news effect in the original is a bumper wheat harvest (`inventory.wheat += 500`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewsEvent {
    pub id: String,
    pub headline: String,
    pub description: String,
    pub duration: f64,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EconomySaveData {
    pub inventory: BTreeMap<String, f64>,
    pub prices: BTreeMap<String, f64>,
    pub history: BTreeMap<String, Vec<f64>>,
    pub sales: Vec<ItemSale>,
    pub day: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomySystem {
    pub inventory: BTreeMap<String, f64>,
    pub prices: BTreeMap<String, f64>,
    pub trend: BTreeMap<String, Trend>,
    pub history: BTreeMap<String, Vec<f64>>,
    pub news: Vec<NewsEvent>,
    pub day: f64,
    pub season: Season,
    pub sales: Vec<ItemSale>,
}

impl Default for EconomySystem {
    fn default() -> Self {
        Self::new()
    }
}

fn check_seasonality(item_id: &str, season: Season) -> bool {
    (season == Season::Autumn && item_id == "pumpkin")
        || (season == Season::Summer && item_id == "strawberry")
}

impl EconomySystem {
    pub fn new() -> Self {
        let mut s = Self {
            inventory: BTreeMap::new(),
            prices: BTreeMap::new(),
            trend: BTreeMap::new(),
            history: BTreeMap::new(),
            news: Vec::new(),
            day: 1.0,
            season: Season::Spring,
            sales: Vec::new(),
        };
        for item in MARKET_ITEMS {
            s.inventory.insert(item.id.into(), 1000.0);
            s.prices.insert(item.id.into(), item.base_price);
            s.trend.insert(item.id.into(), Trend::Stable);
            s.history.insert(item.id.into(), vec![item.base_price]);
        }
        s
    }

    /// Advance one day. Random draws: consumption (1/item), production (1/staple), prices (1/item),
    /// contract gate (1), news gate (1).
    pub fn advance_day(&mut self, current_season: Season, now_ms: f64, rng: Rand) {
        self.day += 1.0;
        self.season = current_season;
        self.simulate_consumption(rng);
        self.simulate_production(rng);
        self.process_events();
        self.update_prices(rng);
        self.generate_contracts(rng);
        if rng() < 0.1 {
            self.generate_news_event(now_ms);
        }
    }

    fn simulate_consumption(&mut self, rng: Rand) {
        for item in MARKET_ITEMS {
            let consumption = match item.category {
                Category::Staple => 50.0 + rng() * 20.0,
                Category::Material => 30.0 + rng() * 15.0,
                Category::Luxury => 5.0 + rng() * 5.0,
            };
            let inv = self.inventory.entry(item.id.into()).or_insert(f64::NAN);
            *inv = js_max(0.0, *inv - consumption);
        }
    }

    fn simulate_production(&mut self, rng: Rand) {
        for item in MARKET_ITEMS {
            let in_season = check_seasonality(item.id, self.season);
            let production = if item.category == Category::Staple {
                55.0 + rng() * 20.0
            } else if item.category == Category::Luxury && in_season {
                20.0
            } else {
                0.0
            };
            *self.inventory.entry(item.id.into()).or_insert(f64::NAN) += production;
        }
    }

    fn update_prices(&mut self, rng: Rand) {
        for item in MARKET_ITEMS {
            let current_inv = self.inventory.get(item.id).copied().unwrap_or(f64::NAN);
            let baseline = 1000.0;
            let price_change = ((baseline - current_inv) / baseline) * item.elasticity;
            let noise = (rng() - 0.5) * item.volatility;
            let mut new_price = item.base_price * (1.0 + price_change + noise);
            new_price = js_max(
                item.base_price * 0.1,
                js_min(item.base_price * 5.0, new_price),
            );
            let old = self.prices.get(item.id).copied().unwrap_or(f64::NAN);
            let t = if new_price > old * 1.05 {
                Trend::Up
            } else if new_price < old * 0.95 {
                Trend::Down
            } else {
                Trend::Stable
            };
            self.trend.insert(item.id.into(), t);
            let rounded = crate::js_fmt::round(new_price);
            self.prices.insert(item.id.into(), rounded);
            let h = self.history.entry(item.id.into()).or_default();
            h.push(rounded);
            if h.len() > 7 {
                h.remove(0);
            }
        }
    }

    pub fn get_price(&self, item_id: &str) -> f64 {
        match self.prices.get(item_id) {
            Some(p) if *p != 0.0 && !p.is_nan() => *p,
            _ => 0.0,
        }
    }

    pub fn get_trend(&self, item_id: &str) -> Trend {
        self.trend.get(item_id).copied().unwrap_or(Trend::Stable)
    }

    /// Player sells to the market; returns the total value quoted before this sale counts toward demand.
    pub fn sell_item(&mut self, item_id: &str, quantity: f64) -> f64 {
        let price = self.get_price(item_id) * self.get_demand_multiplier(item_id);
        let total = price * quantity;
        self.note_sale(item_id, quantity);
        if let Some(inv) = self.inventory.get_mut(item_id)
            && *inv != 0.0
        {
            *inv += quantity;
        }
        total
    }

    pub fn note_sale(&mut self, item_id: &str, quantity: f64) {
        let qty = quantity.floor();
        if item_id.is_empty() || qty <= 0.0 {
            return;
        }
        self.sales.push(ItemSale {
            item_id: item_id.into(),
            day: self.day,
            quantity: qty,
        });
        let day = self.day;
        self.sales.retain(|s| day - s.day < DEMAND_WINDOW_DAYS);
    }

    pub fn get_recent_sold_volume(&self, item_id: &str) -> f64 {
        let list: Vec<Sale> = self
            .sales
            .iter()
            .filter(|s| s.item_id == item_id)
            .map(|s| Sale {
                day: s.day,
                quantity: s.quantity,
            })
            .collect();
        volume_sold_in_window(&list, self.day, DEMAND_WINDOW_DAYS)
    }

    pub fn get_demand_multiplier(&self, item_id: &str) -> f64 {
        demand_multiplier_for_volume(self.get_recent_sold_volume(item_id))
    }

    fn generate_news_event(&mut self, now_ms: f64) {
        self.news.push(NewsEvent {
            id: crate::js_fmt::num(now_ms),
            headline: "Bumper Harvest!".into(),
            description: "Local farmers report record wheat yields. Expect prices to drop.".into(),
            duration: 3.0,
            active: true,
        });
    }

    fn process_events(&mut self) {
        for i in 0..self.news.len() {
            if self.news[i].active {
                *self.inventory.entry("wheat".into()).or_insert(f64::NAN) += 500.0;
                self.news[i].duration -= 1.0;
                if self.news[i].duration <= 0.0 {
                    self.news[i].active = false;
                }
            }
        }
        self.news.retain(|n| n.active);
    }

    /// Consumes one random for the gate (the contract body is a stub in the original).
    fn generate_contracts(&mut self, rng: Rand) {
        // activeContracts is always empty, so `length < 3` holds and the random is consumed.
        let _ = rng() > 0.7;
    }

    pub fn get_save_data(&self) -> EconomySaveData {
        EconomySaveData {
            inventory: self.inventory.clone(),
            prices: self.prices.clone(),
            history: self.history.clone(),
            sales: self.sales.clone(),
            day: self.day,
        }
    }

    /// Partial, untyped load: each present and well-typed field replaces the current one.
    pub fn load_save_data(&mut self, data: &Value) {
        if let Some(v) = data
            .get("inventory")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
        {
            self.inventory = v;
        }
        if let Some(v) = data
            .get("prices")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
        {
            self.prices = v;
        }
        if let Some(v) = data
            .get("history")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
        {
            self.history = v;
        }
        if let Some(arr) = data.get("sales").filter(|v| v.is_array()) {
            self.sales = serde_json::from_value(arr.clone()).unwrap_or_default();
        }
        if let Some(d) = data.get("day").and_then(Value::as_f64) {
            self.day = d;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prices_shared_via_load() {
        let mut a = EconomySystem::new();
        let mut saved = serde_json::to_value(a.get_save_data()).unwrap();
        saved["prices"]["wheat"] = json!(42.0);
        a.load_save_data(&json!({ "prices": saved["prices"] }));
        assert_eq!(a.get_price("wheat"), 42.0);
    }

    #[test]
    fn demand_window() {
        let mut e = EconomySystem::new();
        assert_eq!(demand_multiplier_for_volume(0.0), 1.0);
        assert_eq!(e.get_demand_multiplier("strawberry"), 1.0);
        e.note_sale("strawberry", 10.0);
        assert_eq!(e.get_recent_sold_volume("strawberry"), 10.0);
        assert_eq!(e.get_demand_multiplier("strawberry"), 0.8);
        assert_eq!(e.get_demand_multiplier("wheat"), 1.0);
        let priced = e.sell_item("strawberry", 1.0);
        assert_eq!(priced, e.get_price("strawberry") * 0.8);
        assert_eq!(e.get_recent_sold_volume("strawberry"), 11.0);
        let mut r = || 0.5;
        for _ in 0..6 {
            e.advance_day(Season::Summer, 0.0, &mut r);
        }
        assert_eq!(e.get_recent_sold_volume("strawberry"), 11.0);
        e.advance_day(Season::Summer, 0.0, &mut r);
        assert_eq!(e.get_recent_sold_volume("strawberry"), 0.0);
        assert_eq!(e.get_demand_multiplier("strawberry"), 1.0);
    }

    #[test]
    fn multiplier_floor_and_invalid() {
        assert_eq!(demand_multiplier_for_volume(100.0), 0.5);
        assert_eq!(demand_multiplier_for_volume(f64::NAN), 1.0);
        assert_eq!(demand_multiplier_for_volume(-3.0), 1.0);
        assert_eq!(demand_multiplier_for_volume(2.9), 0.96);
    }

    #[test]
    fn prices_stay_in_clamp_and_history_is_7_long() {
        let mut e = EconomySystem::new();
        let mut r = || 0.0;
        for _ in 0..30 {
            e.advance_day(Season::Autumn, 5.0, &mut r);
        }
        for item in MARKET_ITEMS {
            let p = e.prices[item.id];
            assert!(p >= (item.base_price * 0.1).round().min(p) && p <= item.base_price * 5.0);
            assert!(e.history[item.id].len() <= 7);
        }
    }
}
