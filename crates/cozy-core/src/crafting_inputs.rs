//! Port of `src/store/craftingInputs.ts`.
use crate::types::Item;
use serde_json::{Map, Value};

/// Recipe keys are resource ids (`wood`, `stone`, `iron`). Stack ids are often unique instances,
/// so also accept `type` and display name.
pub fn inventory_item_matches_input(item: &Item, input_id: &str) -> bool {
    item.id == input_id
        || item.kind.as_str() == input_id
        || item.name.to_lowercase() == input_id.to_lowercase()
}

pub fn count_crafting_input(inventory: &[Item], input_id: &str) -> f64 {
    inventory.iter().fold(0.0, |total, item| {
        total
            + if inventory_item_matches_input(item, input_id) {
                item.quantity
            } else {
                0.0
            }
    })
}

/// Removes recipe inputs across every matching stack. `None` when the inventory cannot pay.
pub fn consume_crafting_inputs(
    inventory: &[Item],
    inputs: &Map<String, Value>,
) -> Option<Vec<Item>> {
    let mut quantities: Vec<f64> = inventory.iter().map(|i| i.quantity).collect();
    for (input_id, required) in inputs {
        let mut needed = required.as_f64().unwrap_or(f64::NAN);
        let mut index = 0;
        while index < inventory.len() && needed > 0.0 {
            if quantities[index] <= 0.0
                || !inventory_item_matches_input(&inventory[index], input_id)
            {
                index += 1;
                continue;
            }
            let take = quantities[index].min(needed);
            quantities[index] -= take;
            needed -= take;
            index += 1;
        }
        if needed > 0.0 {
            return None;
        }
    }
    Some(
        inventory
            .iter()
            .zip(quantities)
            .filter_map(|(item, q)| {
                let next = if q == item.quantity {
                    item.clone()
                } else {
                    Item {
                        quantity: q,
                        ..item.clone()
                    }
                };
                (next.quantity > 0.0).then_some(next)
            })
            .collect(),
    )
}

pub fn has_crafting_inputs(inventory: &[Item], inputs: &Map<String, Value>) -> bool {
    consume_crafting_inputs(inventory, inputs).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ItemType;
    use serde_json::json;

    fn stack(id: &str, name: &str, kind: ItemType, quantity: f64) -> Item {
        Item::new(
            id,
            name,
            kind,
            quantity,
            1.0,
            id,
            crate::types::Rarity::Common,
        )
    }
    fn inputs(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn matches_a_resource_key_on_type_when_id_is_unique() {
        let wood = stack("wood_1710000000000", "Timber", ItemType::Wood, 5.0);
        assert!(inventory_item_matches_input(&wood, "wood"));
        assert_eq!(
            count_crafting_input(std::slice::from_ref(&wood), "wood"),
            5.0
        );
        assert_eq!(count_crafting_input(&[wood], "stone"), 0.0);
    }

    #[test]
    fn still_matches_exact_id_or_case_insensitive_name() {
        let ore = stack("iron", "Iron Ore", ItemType::Ore, 3.0);
        let named = stack("uuid-stone", "Stone", ItemType::Decoration, 2.0);
        assert!(inventory_item_matches_input(&ore, "iron"));
        assert!(inventory_item_matches_input(&named, "stone"));
        assert!(!inventory_item_matches_input(
            &stack("x", "", ItemType::Crop, 1.0),
            "wood"
        ));
    }

    #[test]
    fn sums_every_matching_stack_and_refuses_when_short() {
        let inv = vec![
            stack("wood_1", "Timber", ItemType::Wood, 10.0),
            stack("wood_2", "Logs", ItemType::Wood, 20.0),
            stack("item_hay_starting", "Hay", ItemType::Crop, 50.0),
        ];
        assert_eq!(count_crafting_input(&inv, "wood"), 30.0);
        assert!(has_crafting_inputs(&inv, &inputs(json!({"wood": 25}))));
        assert!(!has_crafting_inputs(&inv, &inputs(json!({"wood": 31}))));
        assert!(consume_crafting_inputs(&inv, &inputs(json!({"wood": 31}))).is_none());
    }

    #[test]
    fn deducts_across_stacks_and_leaves_unrelated_items() {
        let hay = stack("item_hay_starting", "Hay", ItemType::Crop, 50.0);
        let inv = vec![
            stack("wood_1", "Timber", ItemType::Wood, 10.0),
            stack("wood_2", "Logs", ItemType::Wood, 20.0),
            stack("stone_9", "Rubble", ItemType::Stone, 15.0),
            hay.clone(),
        ];
        let next =
            consume_crafting_inputs(&inv, &inputs(json!({"wood": 25, "stone": 15}))).unwrap();
        assert_eq!(
            next,
            vec![
                Item {
                    quantity: 5.0,
                    ..inv[1].clone()
                },
                hay
            ]
        );
    }
}
