//! Port of `src/systems/CoreSystemsManager.ts`: wires TimeSystem, ResourceManager, InventoryManager and
//! EconomyManager together and holds player progress / the daily checklist.
//! Quirks kept from the original: `mine_rock` / `excavate_fossil` always report `success: false` (the node they
//! look up was just marked unavailable) although the node stays consumed; the checklist never pays out (the reward
//! coins start at 50, so `!rewards.coins` is false).
use crate::economy_manager::{EconomyManager, EconomySave};
use crate::inventory_manager::{InventoryManager, InventorySave};
use crate::resource_manager::{ResourceManager, ResourceSystem};
use crate::time_system::{TimeSave, TimeSystem};
use crate::types::{Item, ItemType, Rarity};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type Rand<'a> = &'a mut dyn FnMut() -> f64;

const DAY_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

/// Wall-clock input for one call (see `time_system` for the meaning of each field).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clock {
    pub now_ms: f64,
    pub tz_offset_min: f64,
    pub local_midnight_ms: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerProgress {
    pub level: f64,
    pub experience: f64,
    pub experience_to_next: f64,
    pub total_coins_earned: f64,
    pub total_items_sold: f64,
    pub days_played: f64,
    pub login_streak: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistCompleted {
    pub mine_rocks: bool,
    pub dig_fossils: bool,
    pub check_shop: bool,
    pub water_crops: bool,
    pub harvest_crops: bool,
    pub talk_to_villagers: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChecklistRewards {
    pub coins: f64,
    pub experience: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyChecklist {
    pub completed: ChecklistCompleted,
    pub rewards: ChecklistRewards,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerData {
    pub progress: PlayerProgress,
    pub checklist: DailyChecklist,
    pub last_login: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreSystemsState {
    pub time_system: TimeSave,
    pub resource_manager: ResourceSystem,
    pub inventory_manager: InventorySave,
    pub economy_manager: EconomySave,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionResult {
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rewards: Option<Value>,
}

impl ActionResult {
    fn fail() -> Self {
        Self {
            success: false,
            rewards: None,
        }
    }
    fn ok(items: Vec<Item>) -> Self {
        Self {
            success: true,
            rewards: Some(json!({ "items": items })),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CoreSystemsManager {
    pub time_system: TimeSystem,
    pub resource_manager: ResourceManager,
    pub inventory_manager: InventoryManager,
    pub economy_manager: EconomyManager,
    pub player_progress: PlayerProgress,
    pub daily_checklist: DailyChecklist,
    pub last_login_date: f64,
}

fn initial_progress() -> PlayerProgress {
    PlayerProgress {
        level: 1.0,
        experience: 0.0,
        experience_to_next: 100.0,
        total_coins_earned: 0.0,
        total_items_sold: 0.0,
        days_played: 0.0,
        login_streak: 1.0,
    }
}

fn initial_checklist() -> DailyChecklist {
    DailyChecklist {
        completed: ChecklistCompleted {
            mine_rocks: false,
            dig_fossils: false,
            check_shop: false,
            water_crops: false,
            harvest_crops: false,
            talk_to_villagers: false,
        },
        rewards: ChecklistRewards {
            coins: 50.0,
            experience: 25.0,
        },
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn create_item(id: &str, name: &str, kind: ItemType, quantity: f64, sprite: &str) -> Item {
    let base = match kind {
        ItemType::Crop => 10.0,
        ItemType::Ore => 15.0,
        ItemType::Wood => 5.0,
        ItemType::Stone => 3.0,
        ItemType::Seed => 8.0,
        ItemType::Furniture => 50.0,
        ItemType::Decoration => 25.0,
        ItemType::Tool => 30.0,
        ItemType::AnimalProduct => 20.0,
    };
    Item::new(id, name, kind, quantity, base, sprite, Rarity::Common)
}

impl CoreSystemsManager {
    /// Construction order (and random-draw order): time, resources, inventory, economy.
    pub fn new(clock: Clock, rng: Rand) -> Result<Self, String> {
        let time_system = TimeSystem::new(
            clock.now_ms,
            clock.tz_offset_min,
            clock.local_midnight_ms,
            rng,
        );
        let resource_manager = ResourceManager::new(rng);
        let mut inventory_manager = InventoryManager::new();
        inventory_manager.now_ms = clock.now_ms;
        let economy_manager = EconomyManager::new(&time_system, rng)?;
        Ok(Self {
            time_system,
            resource_manager,
            inventory_manager,
            economy_manager,
            player_progress: initial_progress(),
            daily_checklist: initial_checklist(),
            last_login_date: clock.now_ms,
        })
    }

    pub fn update(&mut self, clock: Clock, rng: Rand) -> Result<(), String> {
        self.inventory_manager.now_ms = clock.now_ms;
        self.time_system.update(
            clock.now_ms,
            clock.tz_offset_min,
            clock.local_midnight_ms,
            rng,
        );
        self.resource_manager
            .update(&self.time_system, clock.now_ms);
        self.economy_manager
            .update(&self.time_system, clock.now_ms, rng)?;
        if self.time_system.current_time.is_new_day {
            self.daily_checklist = initial_checklist();
            self.player_progress.days_played += 1.0;
        }
        self.update_login_streak(clock.now_ms);
        Ok(())
    }

    fn update_login_streak(&mut self, now: f64) {
        let days = ((now - self.last_login_date) / DAY_MS).floor();
        if days == 1.0 {
            self.player_progress.login_streak += 1.0;
        } else if days > 1.0 {
            self.player_progress.login_streak = 1.0;
        }
        self.last_login_date = now;
    }

    pub fn mine_rock(&mut self, rock_id: &str, now_ms: f64) -> ActionResult {
        if self.time_system.mine_rock(rock_id, now_ms) {
            // The rock was just marked unavailable, so this lookup never finds it (original behavior).
            let rock = self
                .time_system
                .get_available_rocks()
                .into_iter()
                .find(|r| r.id == rock_id);
            let Some(rock) = rock else {
                return ActionResult::fail();
            };
            let mut items = Vec::new();
            match rock.resource_type.as_str() {
                "stone" => items.push(create_item("stone", "Stone", ItemType::Stone, 5.0, "🪨")),
                "iron" => items.push(create_item(
                    "iron_ore",
                    "Iron Ore",
                    ItemType::Ore,
                    3.0,
                    "⛏️",
                )),
                "gold" => items.push(create_item(
                    "gold_ore",
                    "Gold Ore",
                    ItemType::Ore,
                    2.0,
                    "🪙",
                )),
                "diamond" => {
                    items.push(create_item("diamond", "Diamond", ItemType::Ore, 1.0, "💎"))
                }
                _ => {}
            }
            self.inventory_manager.now_ms = now_ms;
            for it in &items {
                self.inventory_manager
                    .add_item("player_main", it, it.quantity);
            }
            self.daily_checklist.completed.mine_rocks = true;
            self.add_experience(5.0);
            return ActionResult::ok(items);
        }
        ActionResult::fail()
    }

    pub fn excavate_fossil(&mut self, fossil_id: &str, now_ms: f64) -> ActionResult {
        if self.time_system.excavate_fossil(fossil_id, now_ms) {
            let fossil = self
                .time_system
                .get_available_fossils()
                .into_iter()
                .find(|f| f.id == fossil_id);
            let Some(fossil) = fossil else {
                return ActionResult::fail();
            };
            let item = create_item(
                &format!("fossil_{}", fossil.fossil_type),
                &format!("{} Fossil", capitalize(&fossil.fossil_type)),
                ItemType::Decoration,
                1.0,
                "🦕",
            );
            self.inventory_manager.now_ms = now_ms;
            self.inventory_manager.add_item("player_main", &item, 1.0);
            self.daily_checklist.completed.dig_fossils = true;
            self.add_experience(10.0);
            return ActionResult::ok(vec![item]);
        }
        ActionResult::fail()
    }

    pub fn harvest_tree(&mut self, tree_id: &str, now_ms: f64) -> ActionResult {
        if let Some(r) = self.resource_manager.harvest_tree(tree_id, now_ms) {
            let item = create_item(
                &format!("{}_wood", r.wood_type),
                &format!("{} Wood", capitalize(&r.wood_type)),
                ItemType::Wood,
                r.quantity,
                "🪵",
            );
            self.inventory_manager.now_ms = now_ms;
            self.inventory_manager
                .add_item("player_main", &item, r.quantity);
            self.add_experience(3.0);
            return ActionResult::ok(vec![item]);
        }
        ActionResult::fail()
    }

    pub fn fish(&mut self, spot_id: &str, now_ms: f64, rng: Rand) -> ActionResult {
        if let Some(r) = self.resource_manager.fish(spot_id, rng) {
            let item = create_item(
                &r.fish_type,
                &capitalize(&r.fish_type),
                ItemType::Crop,
                r.size,
                "🐟",
            );
            self.inventory_manager.now_ms = now_ms;
            self.inventory_manager
                .add_item("player_main", &item, r.size);
            self.add_experience(7.0);
            return ActionResult::ok(vec![item]);
        }
        ActionResult::fail()
    }

    pub fn forage(&mut self, forageable_id: &str, now_ms: f64) -> ActionResult {
        if let Some(r) = self.resource_manager.forage(forageable_id, now_ms) {
            let sprite = match r.kind.as_str() {
                "berry" => "🫐",
                "mushroom" => "🍄",
                _ => "🌸",
            };
            let item = create_item(
                &format!("forageable_{}", r.kind),
                &capitalize(&r.kind),
                ItemType::Crop,
                1.0,
                sprite,
            );
            self.inventory_manager.now_ms = now_ms;
            self.inventory_manager.add_item("player_main", &item, 1.0);
            self.add_experience(2.0);
            return ActionResult::ok(vec![item]);
        }
        ActionResult::fail()
    }

    pub fn buy_item(
        &mut self,
        shop_id: &str,
        item_id: &str,
        quantity: f64,
        now_ms: f64,
        rng: Rand,
    ) -> bool {
        self.economy_manager.buy_item(
            shop_id,
            item_id,
            quantity,
            &mut self.inventory_manager,
            &self.time_system,
            now_ms,
            rng,
        )
    }

    pub fn sell_item(
        &mut self,
        shop_id: &str,
        item_id: &str,
        quantity: f64,
        now_ms: f64,
        rng: Rand,
    ) -> bool {
        let ok = self.economy_manager.sell_item(
            shop_id,
            item_id,
            quantity,
            &mut self.inventory_manager,
            &self.time_system,
            now_ms,
            rng,
        );
        if ok {
            self.player_progress.total_items_sold += quantity;
        }
        ok
    }

    fn add_experience(&mut self, amount: f64) {
        let p = &mut self.player_progress;
        p.experience += amount;
        while p.experience >= p.experience_to_next {
            p.experience -= p.experience_to_next;
            p.level += 1.0;
            p.experience_to_next = (p.experience_to_next * 1.2).floor();
        }
    }

    pub fn check_daily_checklist(&mut self) -> Value {
        let c = &self.daily_checklist.completed;
        let all = c.mine_rocks
            && c.dig_fossils
            && c.check_shop
            && c.water_crops
            && c.harvest_crops
            && c.talk_to_villagers;
        if all && self.daily_checklist.rewards.coins == 0.0 {
            let (coins, exp) = (
                self.daily_checklist.rewards.coins,
                self.daily_checklist.rewards.experience,
            );
            self.economy_manager.add_currency("coins", coins);
            self.add_experience(exp);
            self.daily_checklist.rewards = ChecklistRewards {
                coins: 0.0,
                experience: 0.0,
            };
            return json!({ "completed": true, "rewards": { "coins": 50, "experience": 25 } });
        }
        json!({ "completed": false })
    }

    pub fn get_current_time(&self) -> crate::time_system::GameTime {
        self.time_system.get_current_time()
    }

    pub fn get_formatted_time(&self) -> String {
        self.time_system.format_game_time()
    }

    pub fn get_player_currency(&self, currency_id: &str) -> f64 {
        self.economy_manager.get_currency_amount(currency_id)
    }

    pub fn get_player_progress(&self) -> PlayerProgress {
        self.player_progress.clone()
    }

    pub fn get_daily_checklist(&self) -> DailyChecklist {
        self.daily_checklist.clone()
    }

    pub fn save(&self) -> CoreSystemsState {
        CoreSystemsState {
            time_system: self.time_system.save(),
            resource_manager: self.resource_manager.save(&self.time_system),
            inventory_manager: self.inventory_manager.save(),
            economy_manager: self.economy_manager.save(),
        }
    }

    pub fn load(&mut self, data: CoreSystemsState) -> Result<(), serde_json::Error> {
        self.time_system.load(data.time_system);
        self.resource_manager.load(data.resource_manager);
        self.inventory_manager.load(data.inventory_manager)?;
        self.economy_manager.load(data.economy_manager);
        Ok(())
    }

    pub fn save_player_data(&self) -> PlayerData {
        PlayerData {
            progress: self.player_progress.clone(),
            checklist: self.daily_checklist.clone(),
            last_login: self.last_login_date,
        }
    }

    pub fn load_player_data(&mut self, data: PlayerData) {
        self.player_progress = data.progress;
        self.daily_checklist = data.checklist;
        self.last_login_date = data.last_login;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn clock(now: f64) -> Clock {
        Clock {
            now_ms: now,
            tz_offset_min: 0.0,
            local_midnight_ms: now - now.rem_euclid(DAY_MS),
        }
    }

    #[test]
    fn mining_consumes_the_rock_but_reports_failure_like_the_original() {
        let mut r = Rng::new(1);
        let mut m =
            CoreSystemsManager::new(clock(1_700_000_000_000.0), &mut || r.next_f64()).unwrap();
        let before = m.time_system.get_available_rocks().len();
        let res = m.mine_rock("rock_0", 5.0);
        assert!(!res.success);
        assert_eq!(m.time_system.get_available_rocks().len(), before - 1);
        assert!(!m.daily_checklist.completed.mine_rocks);
        assert_eq!(m.player_progress.experience, 0.0);
    }

    #[test]
    fn experience_levels_up() {
        let mut r = Rng::new(1);
        let mut m =
            CoreSystemsManager::new(clock(1_700_000_000_000.0), &mut || r.next_f64()).unwrap();
        m.add_experience(100.0);
        assert_eq!(
            (
                m.player_progress.level,
                m.player_progress.experience,
                m.player_progress.experience_to_next
            ),
            (2.0, 0.0, 120.0)
        );
        m.add_experience(250.0);
        assert_eq!(m.player_progress.level, 3.0);
        assert_eq!(m.player_progress.experience, 130.0);
    }

    #[test]
    fn harvest_fish_forage_award_items_and_xp() {
        let mut r = Rng::new(4);
        let mut m =
            CoreSystemsManager::new(clock(1_700_000_000_000.0), &mut || r.next_f64()).unwrap();
        let tree = m.resource_manager.renewable.trees[0].id.clone();
        let res = m.harvest_tree(&tree, 10.0);
        assert!(res.success);
        assert_eq!(m.player_progress.experience, 3.0);
        assert!(!m.harvest_tree(&tree, 10.0).success);
        assert!(!m.fish("nope", 0.0, &mut || 0.5).success);
        let f = m.resource_manager.renewable.forageables[0].clone();
        m.resource_manager.renewable.forageables[0].available = true;
        let g = m.forage(&f.id, 0.0);
        assert!(g.success);
        assert_eq!(m.player_progress.experience, 5.0);
    }

    #[test]
    fn checklist_never_pays_and_login_streak() {
        let mut r = Rng::new(2);
        let mut m =
            CoreSystemsManager::new(clock(1_700_000_000_000.0), &mut || r.next_f64()).unwrap();
        m.daily_checklist.completed = ChecklistCompleted {
            mine_rocks: true,
            dig_fossils: true,
            check_shop: true,
            water_crops: true,
            harvest_crops: true,
            talk_to_villagers: true,
        };
        assert_eq!(m.check_daily_checklist()["completed"], false);
        m.update_login_streak(1_700_000_000_000.0 + DAY_MS * 1.5);
        assert_eq!(m.player_progress.login_streak, 2.0);
        m.update_login_streak(1_700_000_000_000.0 + DAY_MS * 5.0);
        assert_eq!(m.player_progress.login_streak, 1.0);
    }

    #[test]
    fn save_load_roundtrip() {
        let mut r = Rng::new(9);
        let mut m =
            CoreSystemsManager::new(clock(1_700_000_000_000.0), &mut || r.next_f64()).unwrap();
        m.harvest_tree("tree_0", 10.0);
        let s = m.save();
        let json = serde_json::to_value(&s).unwrap();
        let back: CoreSystemsState = serde_json::from_value(json).unwrap();
        assert_eq!(back, s);
        let mut r2 = Rng::new(10);
        let mut m2 =
            CoreSystemsManager::new(clock(1_700_000_000_000.0), &mut || r2.next_f64()).unwrap();
        m2.load(s).unwrap();
        let wood: f64 = ["oak_wood", "pine_wood", "birch_wood", "fruit_wood"]
            .iter()
            .map(|w| m2.inventory_manager.get_item_quantity("player_main", w))
            .sum();
        assert!(wood > 0.0);
    }
}
