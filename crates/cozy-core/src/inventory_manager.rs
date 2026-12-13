//! Port of `src/systems/InventoryManager.ts`: slot-based inventories (player, storage, shop, ...).
//! `Date.now()` is the explicit `now_ms` field (set by the host before calls).
use crate::types::{Item, ItemType};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventorySlot {
    pub id: String,
    pub item: Option<Item>,
    pub quantity: f64,
    pub max_stack: f64,
    pub locked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InventoryType {
    Player,
    Storage,
    Shop,
    Refrigerator,
    Chest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub id: String,
    pub name: String,
    pub slots: Vec<InventorySlot>,
    pub max_slots: f64,
    #[serde(rename = "type")]
    pub kind: InventoryType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransactionType {
    Add,
    Remove,
    Move,
    Swap,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryTransaction {
    #[serde(rename = "type")]
    pub kind: TransactionType,
    pub item_id: String,
    pub quantity: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_slot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_slot: Option<String>,
    pub timestamp: f64,
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryStats {
    pub total_items: f64,
    pub unique_items: f64,
    pub used_slots: f64,
    pub free_slots: f64,
    pub total_value: f64,
    pub most_valuable_item: Option<Item>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Type,
    Value,
    Quantity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InventorySave {
    pub inventories: serde_json::Map<String, serde_json::Value>,
    pub transactions: Vec<InventoryTransaction>,
}

const DEFAULT_MAX_SLOTS: f64 = 30.0;
const DEFAULT_MAX_STACK: f64 = 99.0;

#[derive(Debug, Clone)]
pub struct InventoryManager {
    /// Insertion-ordered (Map semantics).
    inventories: Vec<Inventory>,
    transactions: Vec<InventoryTransaction>,
    /// Stand-in for `Date.now()`.
    pub now_ms: f64,
}

impl Default for InventoryManager {
    fn default() -> Self {
        Self::new()
    }
}

fn create_empty_slots(count: f64) -> Vec<InventorySlot> {
    (0..count.max(0.0) as usize)
        .map(|i| InventorySlot {
            id: format!("slot_{i}"),
            item: None,
            quantity: 0.0,
            max_stack: DEFAULT_MAX_STACK,
            locked: false,
        })
        .collect()
}

/// Approximation of `String.prototype.localeCompare` (ICU root collation) for ordinary text:
/// case-insensitive first, lowercase before uppercase on ties.
fn locale_compare(a: &str, b: &str) -> Ordering {
    let la = a.to_lowercase();
    let lb = b.to_lowercase();
    la.cmp(&lb).then_with(|| {
        for (x, y) in a.chars().zip(b.chars()) {
            if x != y {
                return if x.is_lowercase() {
                    Ordering::Less
                } else {
                    Ordering::Greater
                };
            }
        }
        Ordering::Equal
    })
}

impl InventoryManager {
    pub fn new() -> Self {
        let mut m = InventoryManager {
            inventories: Vec::new(),
            transactions: Vec::new(),
            now_ms: 0.0,
        };
        m.inventories.push(Inventory {
            id: "player_main".into(),
            name: "Player Inventory".into(),
            slots: create_empty_slots(DEFAULT_MAX_SLOTS),
            max_slots: DEFAULT_MAX_SLOTS,
            kind: InventoryType::Player,
        });
        m
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.inventories.iter().position(|i| i.id == id)
    }

    #[allow(clippy::too_many_arguments)]
    fn record(
        &mut self,
        kind: TransactionType,
        item_id: &str,
        quantity: f64,
        from: Option<&str>,
        to: Option<&str>,
        success: bool,
        reason: Option<&str>,
    ) {
        self.transactions.push(InventoryTransaction {
            kind,
            item_id: item_id.to_string(),
            quantity,
            from_slot: from.map(str::to_string),
            to_slot: to.map(str::to_string),
            timestamp: self.now_ms,
            success,
            reason: reason.map(str::to_string),
        });
        if self.transactions.len() > 1000 {
            let drop = self.transactions.len() - 1000;
            self.transactions.drain(..drop);
        }
    }

    fn stack_item(inv: &mut Inventory, item: &Item, quantity: f64) -> f64 {
        let mut remaining = quantity;
        for slot in &mut inv.slots {
            if remaining <= 0.0 {
                break;
            }
            if slot.item.as_ref().is_some_and(|i| i.id == item.id) && !slot.locked {
                let can_add = remaining.min(slot.max_stack - slot.quantity);
                slot.quantity += can_add;
                remaining -= can_add;
            }
        }
        remaining
    }

    fn add_to_empty_slot(inv: &mut Inventory, item: &Item, quantity: f64) -> bool {
        let Some(slot) = inv.slots.iter_mut().find(|s| s.item.is_none() && !s.locked) else {
            return false;
        };
        slot.item = Some(item.clone());
        slot.quantity = quantity.min(slot.max_stack);
        true
    }

    pub fn add_item(&mut self, inventory_id: &str, item: &Item, quantity: f64) -> bool {
        let Some(idx) = self.index_of(inventory_id) else {
            self.record(
                TransactionType::Add,
                &item.id,
                quantity,
                None,
                None,
                false,
                Some("Inventory not found"),
            );
            return false;
        };
        let remaining = Self::stack_item(&mut self.inventories[idx], item, quantity);
        if remaining > 0.0 && !Self::add_to_empty_slot(&mut self.inventories[idx], item, remaining)
        {
            self.record(
                TransactionType::Add,
                &item.id,
                quantity,
                None,
                None,
                false,
                Some("No available slots"),
            );
            return false;
        }
        self.record(
            TransactionType::Add,
            &item.id,
            quantity,
            None,
            None,
            true,
            None,
        );
        true
    }

    pub fn remove_item(&mut self, inventory_id: &str, item_id: &str, quantity: f64) -> bool {
        let Some(idx) = self.index_of(inventory_id) else {
            self.record(
                TransactionType::Remove,
                item_id,
                quantity,
                None,
                None,
                false,
                Some("Inventory not found"),
            );
            return false;
        };
        let mut remaining = quantity;
        let inv = &mut self.inventories[idx];
        for i in (0..inv.slots.len()).rev() {
            if remaining <= 0.0 {
                break;
            }
            let slot = &mut inv.slots[i];
            if slot.item.as_ref().is_some_and(|it| it.id == item_id) && !slot.locked {
                let can_remove = remaining.min(slot.quantity);
                slot.quantity -= can_remove;
                remaining -= can_remove;
                if slot.quantity == 0.0 {
                    slot.item = None;
                }
            }
        }
        let success = remaining == 0.0;
        self.record(
            TransactionType::Remove,
            item_id,
            quantity,
            None,
            None,
            success,
            if success {
                None
            } else {
                Some("Insufficient items")
            },
        );
        success
    }

    pub fn move_item(&mut self, inventory_id: &str, from_slot_id: &str, to_slot_id: &str) -> bool {
        let Some(idx) = self.index_of(inventory_id) else {
            return false;
        };
        let inv = &mut self.inventories[idx];
        let from_i = inv.slots.iter().position(|s| s.id == from_slot_id);
        let to_i = inv.slots.iter().position(|s| s.id == to_slot_id);
        let (Some(f), Some(t)) = (from_i, to_i) else {
            return false;
        };
        if inv.slots[f].locked || inv.slots[t].locked {
            return false;
        }
        if f == t {
            // Same slot: the TS aliasing makes the swap branch a no-op (or stack of an item onto itself).
            let slot = &mut inv.slots[f];
            if slot.item.is_some() {
                let can_stack = slot.quantity.min(slot.max_stack - slot.quantity);
                slot.quantity += can_stack;
                slot.quantity -= can_stack;
            }
        } else if inv.slots[t].item.is_none() {
            let (item, qty) = (inv.slots[f].item.take(), inv.slots[f].quantity);
            inv.slots[t].item = item;
            inv.slots[t].quantity = qty;
            inv.slots[f].quantity = 0.0;
        } else if inv.slots[f]
            .item
            .as_ref()
            .is_some_and(|fi| inv.slots[t].item.as_ref().is_some_and(|ti| ti.id == fi.id))
        {
            let can_stack = inv.slots[f]
                .quantity
                .min(inv.slots[t].max_stack - inv.slots[t].quantity);
            inv.slots[t].quantity += can_stack;
            inv.slots[f].quantity -= can_stack;
            if inv.slots[f].quantity == 0.0 {
                inv.slots[f].item = None;
            }
        } else {
            let (ti, tq) = (inv.slots[t].item.take(), inv.slots[t].quantity);
            let (fi, fq) = (inv.slots[f].item.take(), inv.slots[f].quantity);
            inv.slots[t].item = fi;
            inv.slots[t].quantity = fq;
            inv.slots[f].item = ti;
            inv.slots[f].quantity = tq;
        }
        let from_item_id = inv.slots[f]
            .item
            .as_ref()
            .map(|i| i.id.clone())
            .unwrap_or_default();
        self.record(
            TransactionType::Move,
            &from_item_id,
            0.0,
            Some(from_slot_id),
            Some(to_slot_id),
            true,
            None,
        );
        true
    }

    pub fn get_item_quantity(&self, inventory_id: &str, item_id: &str) -> f64 {
        let Some(idx) = self.index_of(inventory_id) else {
            return 0.0;
        };
        self.inventories[idx].slots.iter().fold(0.0, |t, s| {
            if s.item.as_ref().is_some_and(|i| i.id == item_id) {
                t + s.quantity
            } else {
                t
            }
        })
    }

    pub fn has_space(&self, inventory_id: &str, item_id: &str, quantity: f64) -> bool {
        let Some(idx) = self.index_of(inventory_id) else {
            return false;
        };
        let inv = &self.inventories[idx];
        let mut stackable = 0.0;
        for s in &inv.slots {
            if s.item.as_ref().is_some_and(|i| i.id == item_id) && !s.locked {
                stackable += s.max_stack - s.quantity;
            }
        }
        if stackable >= quantity {
            return true;
        }
        let empty = inv
            .slots
            .iter()
            .filter(|s| s.item.is_none() && !s.locked)
            .count() as f64;
        let remaining = (quantity - stackable).max(0.0);
        let needed = (remaining / DEFAULT_MAX_STACK).ceil();
        empty >= needed
    }

    pub fn get_inventory_stats(&self, inventory_id: &str) -> Option<InventoryStats> {
        let inv = &self.inventories[self.index_of(inventory_id)?];
        let used = inv.slots.iter().filter(|s| s.item.is_some()).count() as f64;
        let total_items = inv.slots.iter().fold(0.0, |t, s| t + s.quantity);
        let mut ids: Vec<&str> = Vec::new();
        for s in &inv.slots {
            if let Some(i) = &s.item
                && !ids.contains(&i.id.as_str())
            {
                ids.push(&i.id);
            }
        }
        let total_value = inv.slots.iter().fold(0.0, |t, s| match &s.item {
            Some(i) => t + i.sell_value * s.quantity,
            None => t,
        });
        let mut most: Option<&Item> = None;
        for s in &inv.slots {
            let Some(i) = &s.item else { continue };
            if most.is_none_or(|m| i.sell_value > m.sell_value) {
                most = Some(i);
            }
        }
        Some(InventoryStats {
            total_items,
            unique_items: ids.len() as f64,
            used_slots: used,
            free_slots: inv.max_slots - used,
            total_value,
            most_valuable_item: most.cloned(),
        })
    }

    pub fn get_items_by_type(&self, inventory_id: &str, item_type: ItemType) -> Vec<Item> {
        let Some(idx) = self.index_of(inventory_id) else {
            return vec![];
        };
        let mut items = vec![];
        for s in &self.inventories[idx].slots {
            if let Some(i) = &s.item
                && i.kind == item_type
            {
                for _ in 0..(s.quantity.max(0.0).ceil() as usize) {
                    items.push(i.clone());
                }
            }
        }
        items
    }

    pub fn sort_inventory(&mut self, inventory_id: &str, sort_by: SortBy) {
        let Some(idx) = self.index_of(inventory_id) else {
            return;
        };
        let inv = &mut self.inventories[idx];
        let mut entries: Vec<(Item, f64)> = vec![];
        for slot in &mut inv.slots {
            if let Some(item) = slot.item.take() {
                entries.push((item, slot.quantity));
                slot.quantity = 0.0;
            }
        }
        entries.sort_by(|(ai, aq), (bi, bq)| match sort_by {
            SortBy::Name => locale_compare(&ai.name, &bi.name),
            SortBy::Type => locale_compare(&ai.kind.as_str(), &bi.kind.as_str()),
            SortBy::Value => (bi.sell_value - ai.sell_value)
                .partial_cmp(&0.0)
                .unwrap_or(Ordering::Equal),
            SortBy::Quantity => (bq - aq).partial_cmp(&0.0).unwrap_or(Ordering::Equal),
        });
        for (item, q) in entries {
            Self::add_to_empty_slot(inv, &item, q);
        }
    }

    pub fn create_inventory(
        &mut self,
        id: &str,
        name: &str,
        kind: InventoryType,
        max_slots: f64,
    ) -> bool {
        if self.index_of(id).is_some() {
            return false;
        }
        self.inventories.push(Inventory {
            id: id.into(),
            name: name.into(),
            slots: create_empty_slots(max_slots),
            max_slots,
            kind,
        });
        true
    }

    pub fn get_inventory(&self, id: &str) -> Option<&Inventory> {
        self.index_of(id).map(|i| &self.inventories[i])
    }

    pub fn get_all_inventories(&self) -> &[Inventory] {
        &self.inventories
    }

    /// Most recent first, at most `limit`.
    pub fn get_transaction_history(&self, limit: usize) -> Vec<InventoryTransaction> {
        let start = self.transactions.len().saturating_sub(limit);
        let mut t: Vec<_> = self.transactions[start..].to_vec();
        t.reverse();
        t
    }

    pub fn save(&self) -> InventorySave {
        let mut inventories = serde_json::Map::new();
        for inv in &self.inventories {
            inventories.insert(
                inv.id.clone(),
                serde_json::to_value(inv).expect("inventory serializes"),
            );
        }
        InventorySave {
            inventories,
            transactions: self.transactions.clone(),
        }
    }

    pub fn load(&mut self, data: InventorySave) -> Result<(), serde_json::Error> {
        let mut inventories = vec![];
        for (_, v) in data.inventories {
            inventories.push(serde_json::from_value::<Inventory>(v)?);
        }
        self.inventories = inventories;
        self.transactions = data.transactions;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Rarity;

    fn item(id: &str, name: &str, kind: ItemType, value: f64) -> Item {
        Item::new(id, name, kind, 1.0, value, id, Rarity::Common)
    }

    #[test]
    fn stacks_to_max_and_overflow_into_an_empty_slot_is_truncated_like_the_ts() {
        let mut m = InventoryManager::new();
        let wheat = item("wheat", "Wheat", ItemType::Crop, 10.0);
        // First add: no existing stack, so the empty-slot path caps at maxStack (the remainder is dropped).
        assert!(m.add_item("player_main", &wheat, 150.0));
        assert_eq!(
            m.get_inventory("player_main").unwrap().slots[0].quantity,
            99.0
        );
        assert!(
            m.get_inventory("player_main").unwrap().slots[1]
                .item
                .is_none()
        );
        // Stacking onto an existing full stack spills the remainder into the next empty slot.
        assert!(m.add_item("player_main", &wheat, 10.0));
        let inv = m.get_inventory("player_main").unwrap();
        assert_eq!(inv.slots[1].quantity, 10.0);
        assert_eq!(m.get_item_quantity("player_main", "wheat"), 109.0);
    }

    #[test]
    fn remove_goes_from_the_end_and_fails_without_enough() {
        let mut m = InventoryManager::new();
        let wheat = item("wheat", "Wheat", ItemType::Crop, 10.0);
        m.add_item("player_main", &wheat, 99.0);
        m.add_item("player_main", &wheat, 11.0);
        assert!(m.remove_item("player_main", "wheat", 60.0));
        let inv = m.get_inventory("player_main").unwrap();
        // 11 removed from the last slot (cleared), then 49 from slot 0
        assert!(inv.slots[1].item.is_none());
        assert_eq!(inv.slots[1].quantity, 0.0);
        assert_eq!(inv.slots[0].quantity, 50.0);
        assert!(!m.remove_item("player_main", "wheat", 1000.0));
        assert!(!m.remove_item("nope", "wheat", 1.0));
        assert!(!m.add_item("nope", &wheat, 1.0));
    }

    #[test]
    fn full_inventory_refuses_and_records_reason() {
        let mut m = InventoryManager::new();
        m.create_inventory("tiny", "Tiny", InventoryType::Chest, 1.0);
        assert!(m.add_item("tiny", &item("a", "A", ItemType::Ore, 1.0), 1.0));
        assert!(!m.add_item("tiny", &item("b", "B", ItemType::Ore, 1.0), 1.0));
        let last = &m.get_transaction_history(1)[0];
        assert!(!last.success);
        assert_eq!(last.reason.as_deref(), Some("No available slots"));
        assert!(!m.create_inventory("tiny", "Again", InventoryType::Chest, 1.0));
    }

    #[test]
    fn move_empty_stack_and_swap() {
        let mut m = InventoryManager::new();
        m.add_item("player_main", &item("a", "A", ItemType::Ore, 1.0), 5.0);
        m.add_item("player_main", &item("b", "B", ItemType::Ore, 1.0), 3.0);
        assert!(m.move_item("player_main", "slot_0", "slot_5"));
        let inv = m.get_inventory("player_main").unwrap();
        assert!(inv.slots[0].item.is_none());
        assert_eq!(inv.slots[5].quantity, 5.0);
        // swap slot_5 (a) with slot_1 (b)
        assert!(m.move_item("player_main", "slot_5", "slot_1"));
        let inv = m.get_inventory("player_main").unwrap();
        assert_eq!(inv.slots[1].item.as_ref().unwrap().id, "a");
        assert_eq!(inv.slots[5].item.as_ref().unwrap().id, "b");
        assert!(!m.move_item("player_main", "slot_5", "missing"));
    }

    #[test]
    fn has_space_stats_and_sort() {
        let mut m = InventoryManager::new();
        m.add_item("player_main", &item("z", "zeta", ItemType::Wood, 5.0), 2.0);
        m.add_item("player_main", &item("a", "Alpha", ItemType::Ore, 50.0), 9.0);
        assert!(m.has_space("player_main", "z", 10.0));
        assert!(!m.has_space("missing", "z", 1.0));
        let stats = m.get_inventory_stats("player_main").unwrap();
        assert_eq!(stats.total_items, 11.0);
        assert_eq!(stats.unique_items, 2.0);
        assert_eq!(stats.used_slots, 2.0);
        assert_eq!(stats.free_slots, 28.0);
        assert_eq!(stats.total_value, 5.0 * 2.0 + 50.0 * 9.0);
        assert_eq!(stats.most_valuable_item.unwrap().id, "a");
        m.sort_inventory("player_main", SortBy::Name);
        assert_eq!(
            m.get_inventory("player_main").unwrap().slots[0]
                .item
                .as_ref()
                .unwrap()
                .id,
            "a"
        );
        m.sort_inventory("player_main", SortBy::Value);
        assert_eq!(
            m.get_inventory("player_main").unwrap().slots[0]
                .item
                .as_ref()
                .unwrap()
                .id,
            "a"
        );
        m.sort_inventory("player_main", SortBy::Quantity);
        assert_eq!(
            m.get_inventory("player_main").unwrap().slots[0].quantity,
            9.0
        );
        assert_eq!(m.get_items_by_type("player_main", ItemType::Wood).len(), 2);
    }

    #[test]
    fn save_and_load_round_trip() {
        let mut m = InventoryManager::new();
        m.add_item("player_main", &item("a", "A", ItemType::Ore, 1.0), 4.0);
        let saved = m.save();
        let mut other = InventoryManager::new();
        other.load(saved.clone()).unwrap();
        assert_eq!(other.save(), saved);
        assert_eq!(other.get_item_quantity("player_main", "a"), 4.0);
    }
}
