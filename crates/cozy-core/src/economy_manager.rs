//! Port of `src/systems/EconomyManager.ts` (currencies, shops, buy/sell, price history, stats).
//! The TS class held live `InventoryManager` / `TimeSystem` references; here they are arguments.
//! `Date.now()` -> `now_ms`; `Math.random` -> explicit rng (shop demand, transaction ids).
use crate::economy_system::{
    DEMAND_WINDOW_DAYS, Sale, demand_multiplier_for_volume, volume_sold_in_window,
};
use crate::inventory_manager::InventoryManager;
use crate::time_system::{ShopStock, TimeSystem};
use crate::types::{Item, ItemType, Rarity};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type Rand<'a> = &'a mut dyn FnMut() -> f64;

const DAY_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

/// Insertion-ordered string map (JS `Map` / object semantics); serializes as a JSON object.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderedMap<T>(pub Vec<(String, T)>);

impl<T> Default for OrderedMap<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> OrderedMap<T> {
    pub fn get(&self, k: &str) -> Option<&T> {
        self.0.iter().find(|(key, _)| key == k).map(|(_, v)| v)
    }
    pub fn get_mut(&mut self, k: &str) -> Option<&mut T> {
        self.0.iter_mut().find(|(key, _)| key == k).map(|(_, v)| v)
    }
    pub fn set(&mut self, k: &str, v: T) {
        if let Some(slot) = self.get_mut(k) {
            *slot = v;
        } else {
            self.0.push((k.to_string(), v));
        }
    }
    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.0.iter().map(|(_, v)| v)
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

impl<T: Serialize> Serialize for OrderedMap<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for OrderedMap<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let m = serde_json::Map::<String, Value>::deserialize(d)?;
        let mut out = Vec::with_capacity(m.len());
        for (k, v) in m {
            out.push((k, T::deserialize(v).map_err(serde::de::Error::custom)?));
        }
        Ok(Self(out))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Currency {
    pub id: String,
    pub name: String,
    pub symbol: String,
    pub amount: f64,
    pub is_premium: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OpenHours {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopItem {
    pub item_id: String,
    pub quantity: f64,
    pub price: f64,
    pub daily_restock: bool,
    pub item: Item,
    pub demand: f64,
    pub last_sold: f64,
    pub total_sold: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shop {
    pub id: String,
    pub name: String,
    pub inventory: Vec<ShopItem>,
    pub buy_multiplier: f64,
    pub sell_multiplier: f64,
    pub open_hours: OpenHours,
    pub restock_frequency: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub item_id: String,
    pub quantity: f64,
    pub price: f64,
    pub currency_id: String,
    pub timestamp: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shop_id: Option<String>,
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PricePoint {
    pub price: f64,
    pub date: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceHistory {
    pub item_id: String,
    pub prices: Vec<PricePoint>,
    pub average_price: f64,
    pub volatility: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentSale {
    pub item_id: String,
    pub day: f64,
    pub quantity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EconomySave {
    pub currencies: OrderedMap<Currency>,
    pub shops: OrderedMap<Shop>,
    pub transactions: Vec<Transaction>,
    pub price_history: OrderedMap<PriceHistory>,
    /// Missing in old saves: treated as no demand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recent_sales: Option<Vec<RecentSale>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EconomyManager {
    pub currencies: OrderedMap<Currency>,
    pub shops: OrderedMap<Shop>,
    pub transactions: Vec<Transaction>,
    pub price_history: OrderedMap<PriceHistory>,
    pub recent_sales: Vec<RecentSale>,
}

fn create_shop_item(item_id: &str) -> Result<Item, String> {
    let (name, kind, sell, sprite, rarity) = match item_id {
        "wheat_seeds" => ("Wheat Seeds", ItemType::Seed, 5.0, "🌱", Rarity::Common),
        "carrot_seeds" => ("Carrot Seeds", ItemType::Seed, 8.0, "🥕", Rarity::Common),
        "tomato_seeds" => ("Tomato Seeds", ItemType::Seed, 12.0, "🍅", Rarity::Common),
        "corn_seeds" => ("Corn Seeds", ItemType::Seed, 15.0, "🌽", Rarity::Uncommon),
        "basic_fertilizer" => (
            "Basic Fertilizer",
            ItemType::Tool,
            25.0,
            "🌿",
            Rarity::Common,
        ),
        "watering_can" => ("Watering Can", ItemType::Tool, 50.0, "🪣", Rarity::Common),
        _ => return Err(format!("Unknown item ID: {item_id}")),
    };
    Ok(Item::new(item_id, name, kind, 1.0, sell, sprite, rarity))
}

impl EconomyManager {
    /// Starts with 500 coins, 0 gems and a restocked general store (draws one random per stocked item).
    pub fn new(time: &TimeSystem, rng: Rand) -> Result<Self, String> {
        let mut m = Self {
            currencies: OrderedMap::default(),
            shops: OrderedMap::default(),
            transactions: Vec::new(),
            price_history: OrderedMap::default(),
            recent_sales: Vec::new(),
        };
        m.currencies.set(
            "coins",
            Currency {
                id: "coins".into(),
                name: "Coins".into(),
                symbol: "🪙".into(),
                amount: 500.0,
                is_premium: false,
            },
        );
        m.currencies.set(
            "gems",
            Currency {
                id: "gems".into(),
                name: "Gems".into(),
                symbol: "💎".into(),
                amount: 0.0,
                is_premium: true,
            },
        );
        m.shops.set(
            "general_store",
            Shop {
                id: "general_store".into(),
                name: "General Store".into(),
                inventory: vec![],
                buy_multiplier: 1.0,
                sell_multiplier: 0.8,
                open_hours: OpenHours {
                    start: 8.0,
                    end: 20.0,
                },
                restock_frequency: "daily".into(),
            },
        );
        m.restock_shop("general_store", time, rng)?;
        Ok(m)
    }

    fn restock_shop(&mut self, shop_id: &str, time: &TimeSystem, rng: Rand) -> Result<(), String> {
        if self.shops.get(shop_id).is_none() {
            return Ok(());
        }
        let base: Vec<ShopStock> = time.get_shop_inventory();
        let mut inv = Vec::with_capacity(base.len());
        for s in base {
            let item = create_shop_item(&s.item_id)?;
            inv.push(ShopItem {
                item_id: s.item_id,
                quantity: s.quantity,
                price: s.price,
                daily_restock: s.daily_restock,
                item,
                demand: 0.5 + rng() * 0.5,
                last_sold: 0.0,
                total_sold: 0.0,
            });
        }
        self.shops.get_mut(shop_id).unwrap().inventory = inv;
        Ok(())
    }

    fn is_shop_open(shop: &Shop, time: &TimeSystem) -> bool {
        let hour = (time.current_time.game_time / 60.0).floor();
        hour >= shop.open_hours.start && hour < shop.open_hours.end
    }

    #[allow(clippy::too_many_arguments)]
    fn record(
        &mut self,
        kind: &str,
        item_id: &str,
        quantity: f64,
        price: f64,
        shop_id: &str,
        success: bool,
        reason: Option<&str>,
        now_ms: f64,
        rng: Rand,
    ) {
        let id = format!(
            "txn_{}_{}",
            crate::js_fmt::num(now_ms),
            crate::js_fmt::random_base36_suffix(rng())
        );
        self.transactions.push(Transaction {
            id,
            kind: kind.into(),
            item_id: item_id.into(),
            quantity,
            price,
            currency_id: "coins".into(),
            timestamp: now_ms,
            shop_id: Some(shop_id.into()),
            success,
            reason: reason.map(Into::into),
        });
        if self.transactions.len() > 1000 {
            let drop = self.transactions.len() - 1000;
            self.transactions.drain(..drop);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn buy_item(
        &mut self,
        shop_id: &str,
        item_id: &str,
        quantity: f64,
        inv: &mut InventoryManager,
        time: &TimeSystem,
        now_ms: f64,
        rng: Rand,
    ) -> bool {
        macro_rules! fail {
            ($price:expr, $why:expr) => {{
                self.record(
                    "buy",
                    item_id,
                    quantity,
                    $price,
                    shop_id,
                    false,
                    Some($why),
                    now_ms,
                    rng,
                );
                return false;
            }};
        }
        let Some(shop) = self.shops.get(shop_id) else {
            fail!(0.0, "Shop not found")
        };
        if !Self::is_shop_open(shop, time) {
            fail!(0.0, "Shop is closed");
        }
        let Some(pos) = shop.inventory.iter().position(|i| i.item_id == item_id) else {
            fail!(0.0, "Insufficient stock")
        };
        let si = &shop.inventory[pos];
        if si.quantity < quantity {
            fail!(0.0, "Insufficient stock");
        }
        let demand_multiplier = 1.0 + (si.demand - 0.5);
        let final_price = (si.price * shop.buy_multiplier * demand_multiplier * quantity).floor();
        match self.currencies.get("coins") {
            Some(c) if c.amount >= final_price => {}
            _ => fail!(final_price, "Insufficient funds"),
        }
        if !inv.has_space("player_main", item_id, quantity) {
            fail!(final_price, "No inventory space");
        }
        self.currencies.get_mut("coins").unwrap().amount -= final_price;
        let item_clone = {
            let shop = self.shops.get_mut(shop_id).unwrap();
            let si = &mut shop.inventory[pos];
            si.quantity -= quantity;
            si.last_sold = now_ms;
            si.total_sold += quantity;
            si.item.clone()
        };
        inv.now_ms = now_ms;
        inv.add_item("player_main", &item_clone, quantity);
        {
            let shop = self.shops.get_mut(shop_id).unwrap();
            let si = &mut shop.inventory[pos];
            si.demand = (si.demand + 0.05).min(1.0);
        }
        self.record(
            "buy",
            item_id,
            quantity,
            final_price,
            shop_id,
            true,
            None,
            now_ms,
            rng,
        );
        self.update_price_history(item_id, final_price / quantity, now_ms);
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sell_item(
        &mut self,
        shop_id: &str,
        item_id: &str,
        quantity: f64,
        inv: &mut InventoryManager,
        time: &TimeSystem,
        now_ms: f64,
        rng: Rand,
    ) -> bool {
        macro_rules! fail {
            ($why:expr) => {{
                self.record(
                    "sell",
                    item_id,
                    quantity,
                    0.0,
                    shop_id,
                    false,
                    Some($why),
                    now_ms,
                    rng,
                );
                return false;
            }};
        }
        let Some(shop) = self.shops.get(shop_id) else {
            fail!("Shop not found")
        };
        if !Self::is_shop_open(shop, time) {
            fail!("Shop is closed");
        }
        if inv.get_item_quantity("player_main", item_id) < quantity {
            fail!("Insufficient items");
        }
        let base_price = inv
            .get_inventory("player_main")
            .and_then(|i| {
                i.slots
                    .iter()
                    .find(|s| s.item.as_ref().is_some_and(|it| it.id == item_id))
            })
            .and_then(|s| s.item.as_ref())
            .map(|it| it.sell_value);
        let Some(base_price) = base_price else {
            fail!("Item not found")
        };
        let sell_mult = shop.sell_multiplier;
        let final_price =
            self.quote_sell_price(base_price, item_id, quantity, Some(sell_mult), time);
        inv.now_ms = now_ms;
        if !inv.remove_item("player_main", item_id, quantity) {
            fail!("Failed to remove item");
        }
        self.note_sale(item_id, quantity, None, time);
        if let Some(c) = self.currencies.get_mut("coins") {
            c.amount += final_price;
        }
        self.record(
            "sell",
            item_id,
            quantity,
            final_price,
            shop_id,
            true,
            None,
            now_ms,
            rng,
        );
        self.update_price_history(item_id, final_price / quantity, now_ms);
        true
    }

    /// `day` defaults to the time system's current day.
    pub fn note_sale(&mut self, item_id: &str, quantity: f64, day: Option<f64>, time: &TimeSystem) {
        let qty = quantity.floor();
        if item_id.is_empty() || qty <= 0.0 {
            return;
        }
        let day = day.unwrap_or(time.current_time.day);
        self.recent_sales.push(RecentSale {
            item_id: item_id.into(),
            day,
            quantity: qty,
        });
        let today = time.current_time.day;
        self.recent_sales
            .retain(|s| today - s.day < DEMAND_WINDOW_DAYS);
    }

    pub fn get_recent_sold_quantity(
        &self,
        item_id: &str,
        today: Option<f64>,
        time: &TimeSystem,
    ) -> f64 {
        let list: Vec<Sale> = self
            .recent_sales
            .iter()
            .filter(|s| s.item_id == item_id)
            .map(|s| Sale {
                day: s.day,
                quantity: s.quantity,
            })
            .collect();
        volume_sold_in_window(
            &list,
            today.unwrap_or(time.current_time.day),
            DEMAND_WINDOW_DAYS,
        )
    }

    pub fn get_demand_multiplier(&self, item_id: &str, time: &TimeSystem) -> f64 {
        demand_multiplier_for_volume(self.get_recent_sold_quantity(item_id, None, time))
    }

    /// Applies the shop sell multiplier and demand once; no quality multiplier. `sell_multiplier = None` uses the
    /// general store's (or 1).
    pub fn quote_sell_price(
        &self,
        base_sell_value: f64,
        item_id: &str,
        quantity: f64,
        sell_multiplier: Option<f64>,
        time: &TimeSystem,
    ) -> f64 {
        let mult = sell_multiplier.unwrap_or_else(|| {
            self.shops
                .get("general_store")
                .map(|s| s.sell_multiplier)
                .unwrap_or(1.0)
        });
        let q = if quantity.is_finite() { quantity } else { 0.0 };
        (base_sell_value * mult * self.get_demand_multiplier(item_id, time) * q).floor()
    }

    fn update_price_history(&mut self, item_id: &str, price: f64, now_ms: f64) {
        if self.price_history.get(item_id).is_none() {
            self.price_history.set(
                item_id,
                PriceHistory {
                    item_id: item_id.into(),
                    prices: vec![],
                    average_price: 0.0,
                    volatility: 0.0,
                },
            );
        }
        let h = self.price_history.get_mut(item_id).unwrap();
        h.prices.push(PricePoint {
            price,
            date: now_ms,
        });
        let cutoff = now_ms - 30.0 * DAY_MS;
        h.prices.retain(|p| p.date > cutoff);
        if !h.prices.is_empty() {
            let n = h.prices.len() as f64;
            h.average_price = h.prices.iter().fold(0.0, |s, p| s + p.price) / n;
            let avg = h.average_price;
            let variance = h
                .prices
                .iter()
                .fold(0.0, |s, p| s + (p.price - avg).powi(2))
                / n;
            h.volatility = variance.sqrt();
        }
    }

    pub fn get_currency_amount(&self, id: &str) -> f64 {
        match self.currencies.get(id) {
            Some(c) if c.amount != 0.0 && !c.amount.is_nan() => c.amount,
            _ => 0.0,
        }
    }

    pub fn add_currency(&mut self, id: &str, amount: f64) -> bool {
        match self.currencies.get_mut(id) {
            Some(c) => {
                c.amount += amount;
                true
            }
            None => false,
        }
    }

    pub fn remove_currency(&mut self, id: &str, amount: f64) -> bool {
        match self.currencies.get_mut(id) {
            Some(c) if c.amount >= amount => {
                c.amount -= amount;
                true
            }
            _ => false,
        }
    }

    pub fn get_shop(&self, id: &str) -> Option<&Shop> {
        self.shops.get(id)
    }

    pub fn get_all_shops(&self) -> Vec<&Shop> {
        self.shops.values().collect()
    }

    pub fn get_price_history(&self, id: &str) -> Option<&PriceHistory> {
        self.price_history.get(id)
    }

    pub fn get_economy_stats(&self) -> Value {
        let buys: Vec<&Transaction> = self
            .transactions
            .iter()
            .filter(|t| t.kind == "buy" && t.success)
            .collect();
        let sells: Vec<&Transaction> = self
            .transactions
            .iter()
            .filter(|t| t.kind == "sell" && t.success)
            .collect();
        let revenue = sells.iter().fold(0.0, |s, t| s + t.price);
        let expenses = buys.iter().fold(0.0, |s, t| s + t.price);
        let mut by_item: Vec<(String, f64)> = Vec::new();
        for t in &sells {
            match by_item.iter_mut().find(|(k, _)| *k == t.item_id) {
                Some(e) => e.1 += t.quantity,
                None => by_item.push((t.item_id.clone(), t.quantity)),
            }
        }
        let mut most_sold: Option<(String, f64)> = None;
        for (k, q) in by_item {
            if most_sold.as_ref().is_none_or(|m| q > m.1) {
                most_sold = Some((k, q));
            }
        }
        let mut profits: Vec<(String, f64)> = Vec::new();
        let mut bump = |id: &str, delta: f64| match profits.iter_mut().find(|(k, _)| k == id) {
            Some(e) => e.1 += delta,
            None => profits.push((id.to_string(), delta)),
        };
        for t in &buys {
            bump(&t.item_id, -t.price);
        }
        for t in &sells {
            bump(&t.item_id, t.price);
        }
        let mut most_profit: Option<(String, f64)> = None;
        for (k, p) in profits {
            if most_profit.as_ref().is_none_or(|m| p > m.1) {
                most_profit = Some((k, p));
            }
        }
        json!({
            "totalTransactions": self.transactions.len(),
            "totalRevenue": revenue,
            "totalExpenses": expenses,
            "netProfit": revenue - expenses,
            "mostSoldItem": most_sold.map(|(k, q)| json!({"itemId": k, "quantity": q})),
            "mostProfitableItem": most_profit.map(|(k, p)| json!({"itemId": k, "profit": p})),
        })
    }

    /// Called every frame; restocks and decays demand on a new day.
    pub fn update(&mut self, time: &TimeSystem, now_ms: f64, rng: Rand) -> Result<(), String> {
        if time.current_time.is_new_day {
            self.perform_daily_update(time, now_ms, rng)?;
        }
        Ok(())
    }

    fn perform_daily_update(
        &mut self,
        time: &TimeSystem,
        now_ms: f64,
        rng: Rand,
    ) -> Result<(), String> {
        let ids: Vec<String> = self
            .shops
            .values()
            .filter(|s| s.restock_frequency == "daily")
            .map(|s| s.id.clone())
            .collect();
        // forEach over a Map visits all shops in order; only daily ones restock.
        for id in ids {
            self.restock_shop(&id, time, rng)?;
        }
        for (_, shop) in &mut self.shops.0 {
            for item in &mut shop.inventory {
                if now_ms - item.last_sold > DAY_MS {
                    item.demand = (item.demand - 0.02).max(0.1);
                }
            }
        }
        Ok(())
    }

    /// Most recent first, at most `limit`.
    pub fn get_transaction_history(&self, limit: usize) -> Vec<Transaction> {
        let n = self.transactions.len();
        self.transactions[n.saturating_sub(limit)..]
            .iter()
            .rev()
            .cloned()
            .collect()
    }

    pub fn save(&self) -> EconomySave {
        EconomySave {
            currencies: self.currencies.clone(),
            shops: self.shops.clone(),
            transactions: self.transactions.clone(),
            price_history: self.price_history.clone(),
            recent_sales: Some(self.recent_sales.clone()),
        }
    }

    pub fn load(&mut self, data: EconomySave) {
        self.currencies = data.currencies;
        self.shops = data.shops;
        self.price_history = data.price_history;
        self.transactions = data.transactions;
        self.recent_sales = data.recent_sales.unwrap_or_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn manager() -> (EconomyManager, InventoryManager, TimeSystem) {
        let mut r = Rng::new(3);
        let t = TimeSystem::new(1_700_000_000_000.0, 0.0, 1_699_920_000_000.0, &mut || {
            r.next_f64()
        });
        let m = EconomyManager::new(&t, &mut || r.next_f64()).unwrap();
        (m, InventoryManager::new(), t)
    }

    #[test]
    fn demand_lowers_later_quote_and_ignores_older_sales() {
        let (mut e, _, t) = manager();
        assert_eq!(e.get_demand_multiplier("wheat", &t), 1.0);
        e.note_sale("wheat", 10.0, None, &t);
        e.note_sale("wheat", 50.0, Some(0.0), &t);
        assert_eq!(e.get_recent_sold_quantity("wheat", None, &t), 10.0);
        assert_eq!(
            e.get_demand_multiplier("wheat", &t),
            demand_multiplier_for_volume(10.0)
        );
        assert_eq!(
            e.quote_sell_price(10.0, "wheat", 1.0, None, &t),
            (10.0_f64 * 0.8 * 0.8).floor()
        );
        assert_eq!(
            e.quote_sell_price(10.0, "wheat", 2.0, None, &t),
            (10.0_f64 * 0.8 * 0.8 * 2.0).floor()
        );
        assert_eq!(
            e.quote_sell_price(10.0, "egg", 1.0, None, &t),
            (10.0_f64 * 0.8).floor()
        );
    }

    #[test]
    fn failed_sell_records_nothing() {
        let (mut e, mut inv, t) = manager();
        let mut r = || 0.5;
        assert!(!e.sell_item("general_store", "wheat", 1.0, &mut inv, &t, 0.0, &mut r));
        assert_eq!(e.get_recent_sold_quantity("wheat", None, &t), 0.0);
        assert_eq!(e.get_demand_multiplier("wheat", &t), 1.0);
        assert!(!e.transactions.last().unwrap().success);
    }

    #[test]
    fn save_load_recent_sales() {
        let (mut e, _, t) = manager();
        e.note_sale("milk", 4.0, None, &t);
        let saved = e.save();
        let (mut restored, _, t2) = manager();
        restored.load(saved.clone());
        assert_eq!(restored.get_recent_sold_quantity("milk", None, &t2), 4.0);
        let (mut fresh, _, t3) = manager();
        fresh.load(EconomySave {
            recent_sales: None,
            ..saved
        });
        assert_eq!(fresh.get_demand_multiplier("milk", &t3), 1.0);
    }

    #[test]
    fn currency_ops_and_stats_shape() {
        let (mut e, _, _) = manager();
        assert_eq!(e.get_currency_amount("coins"), 500.0);
        assert!(e.add_currency("gems", 5.0));
        assert!(!e.remove_currency("gems", 6.0));
        assert!(e.remove_currency("coins", 500.0));
        assert!(!e.add_currency("nope", 1.0));
        let s = e.get_economy_stats();
        assert_eq!(s["totalTransactions"], 0);
        assert!(s["mostSoldItem"].is_null());
    }
}
