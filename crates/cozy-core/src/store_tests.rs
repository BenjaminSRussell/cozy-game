//! Rust ports of `src/store/*.test.ts` (the zustand store tests) against `GameState`.
use super::*;

const NOW: f64 = 1_700_000_000_000.0;

fn game() -> GameState {
    let mut s = GameState {
        now_ms: NOW,
        ..GameState::default()
    };
    s.create_new_game("Farmer");
    s
}

fn w(s: &mut GameState) -> &mut GameWorld {
    s.world.as_mut().expect("world")
}

fn stack(id: &str, name: &str, kind: ItemType, quantity: f64) -> Item {
    Item::new(id, name, kind, quantity, 1.0, id, Rarity::Common)
}

fn set_inventory(s: &mut GameState, inventory: Vec<Item>) {
    w(s).player.inventory = inventory;
}

fn crop_at(kind: &str, stage: f64, x: f64, y: f64, water: f64, health: f64) -> Crop {
    Crop {
        id: format!("crop_{x}_{y}"),
        kind: kind.into(),
        stage,
        position: Vector2D { x, y },
        planted_time: 1.0,
        harvested_quantity: None,
        water_level: water,
        health,
        quality_preference: None,
        fertilizer_type: None,
        current_days_grown: None,
        fertilizer: None,
    }
}

fn plot_at(id: &str, x: f64, y: f64, crop: Option<Crop>) -> FarmPlot {
    FarmPlot {
        id: id.into(),
        position: Vector2D { x, y },
        size: Vector2D { x: 1.0, y: 1.0 },
        tilled: true,
        tilled_at: Some(1.0),
        fertilizer_type: None,
        crop: Some(crop),
        extra: Map::new(),
    }
}

fn plot_crop<'a>(s: &'a GameState, id: &str) -> Option<&'a Crop> {
    s.world
        .as_ref()?
        .farm_plots
        .iter()
        .find(|p| p.id == id)?
        .crop_ref()
}

fn inv_item<'a>(s: &'a GameState, id: &str) -> Option<&'a Item> {
    s.world
        .as_ref()?
        .player
        .inventory
        .iter()
        .find(|i| i.id == id)
}

fn tool_with(t: ToolType, durability: f64) -> Tool {
    Tool {
        durability,
        ..create_tool(t, ToolTier::Wood)
    }
}

fn equip(s: &mut GameState, tool: Tool) {
    let player = &mut w(s).player;
    player.inventory.retain(|i| i.id != tool.id);
    player.inventory.insert(0, tool.to_item());
    player.tools.insert(tool.tool_type, tool);
}

fn add_tree(s: &mut GameState, id: &str) {
    w(s).wood_sources.push(WoodSource {
        id: id.into(),
        position: Vector2D { x: 1.0, y: 1.0 },
        tree_type: "oak".into(),
        health: 100.0,
        last_harvested_at: None,
        regrowth_time: 1.0,
        fruit_stage: None,
        fruit_count: None,
        fruit_type: None,
    });
}

fn add_deposit(s: &mut GameState, id: &str) {
    w(s).ore_deposits.push(OreDeposit {
        id: id.into(),
        position: Vector2D { x: 2.0, y: 2.0 },
        depth: 1.0,
        ore_type: "copper".into(),
        quantity: 20.0,
        durability: 100.0,
        last_mined_at: None,
    });
}

fn count(s: &GameState, msg: &str) -> usize {
    s.log.iter().filter(|m| m.as_str() == msg).count()
}

// ------------------------------------------------------------------ addItem

#[test]
fn add_item_stacks_wheat_into_one_entry() {
    let mut s = game();
    set_inventory(&mut s, vec![]);
    s.add_item(stack("wheat", "Wheat", ItemType::Crop, 3.0));
    assert_eq!(w(&mut s).player.inventory[0].quantity, 3.0);
    s.add_item(stack("wheat", "Wheat", ItemType::Crop, 2.0));
    let inv = &w(&mut s).player.inventory;
    assert_eq!(inv.len(), 1);
    assert_eq!((inv[0].id.as_str(), inv[0].quantity), ("wheat", 5.0));
}

#[test]
fn add_item_keeps_copper_and_iron_separate() {
    let mut s = game();
    set_inventory(&mut s, vec![]);
    s.add_item(stack("copper", "Copper", ItemType::Ore, 1.0));
    s.add_item(stack("iron", "Iron", ItemType::Ore, 1.0));
    let ids: Vec<_> = w(&mut s)
        .player
        .inventory
        .iter()
        .map(|i| (i.id.clone(), i.quantity))
        .collect();
    assert_eq!(
        ids,
        vec![("copper".to_string(), 1.0), ("iron".to_string(), 1.0)]
    );
}

#[test]
fn add_item_new_id_gets_a_new_entry() {
    let mut s = game();
    set_inventory(&mut s, vec![stack("wheat", "Wheat", ItemType::Crop, 1.0)]);
    s.add_item(stack("stone", "Stone", ItemType::Stone, 4.0));
    let inv = &w(&mut s).player.inventory;
    assert_eq!(inv.len(), 2);
    assert_eq!((inv[0].id.as_str(), inv[0].quantity), ("wheat", 1.0));
    assert_eq!((inv[1].id.as_str(), inv[1].quantity), ("stone", 4.0));
}

// ------------------------------------------------------------------ removeItem

#[test]
fn remove_item_false_when_stack_too_small() {
    let mut s = game();
    set_inventory(&mut s, vec![stack("wheat", "Wheat", ItemType::Crop, 3.0)]);
    let coins = w(&mut s).player.coins;
    assert!(!s.remove_item("wheat", 10.0));
    assert_eq!(w(&mut s).player.inventory[0].quantity, 3.0);
    assert_eq!(w(&mut s).player.coins, coins);
}

#[test]
fn remove_item_exact_stack_removes_it() {
    let mut s = game();
    set_inventory(&mut s, vec![stack("wheat", "Wheat", ItemType::Crop, 3.0)]);
    assert!(s.remove_item("wheat", 3.0));
    assert!(inv_item(&s, "wheat").is_none());
}

#[test]
fn remove_item_lowers_quantity() {
    let mut s = game();
    set_inventory(&mut s, vec![stack("wheat", "Wheat", ItemType::Crop, 5.0)]);
    assert!(s.remove_item("wheat", 2.0));
    assert_eq!(inv_item(&s, "wheat").unwrap().quantity, 3.0);
}

#[test]
fn remove_item_missing_is_false() {
    let mut s = game();
    set_inventory(&mut s, vec![stack("wheat", "Wheat", ItemType::Crop, 3.0)]);
    assert!(!s.remove_item("stone", 1.0));
    assert_eq!(w(&mut s).player.inventory.len(), 1);
}

// ------------------------------------------------------------------ applyFertilizer

fn speed_fertilizer() -> Item {
    Item::new(
        "fertilizer_speed",
        "Speed-Grow",
        ItemType::Decoration,
        5.0,
        10.0,
        "fertilizer_speed",
        Rarity::Common,
    )
}

#[test]
fn apply_fertilizer_finds_plot_by_floored_cell() {
    let mut s = game();
    let target = plot_at(
        "plot_1700000000000",
        3.4,
        5.2,
        Some(crop_at("wheat", 2.0, 3.4, 5.2, 80.0, 90.0)),
    );
    let derived = plot_at(
        "plot_3_5",
        0.0,
        0.0,
        Some(crop_at("wheat", 2.0, 0.0, 0.0, 80.0, 90.0)),
    );
    let before_crop = target.crop.clone();
    w(&mut s).farm_plots = vec![derived, target];
    set_inventory(&mut s, vec![speed_fertilizer()]);
    s.apply_fertilizer(Vector2D { x: 3.0, y: 5.0 }, FertilizerType::Speed);
    let plots = &w(&mut s).farm_plots;
    let fertilized = plots.iter().find(|p| p.id == "plot_1700000000000").unwrap();
    let untouched = plots.iter().find(|p| p.id == "plot_3_5").unwrap();
    assert_eq!(fertilized.fertilizer_type, Some(FertilizerType::Speed));
    assert_eq!(fertilized.crop, before_crop);
    assert_eq!(untouched.fertilizer_type, None);
    assert_eq!(inv_item(&s, "fertilizer_speed").unwrap().quantity, 4.0);
}

#[test]
fn apply_fertilizer_is_a_no_op_without_a_matching_plot() {
    let mut s = game();
    w(&mut s).farm_plots = vec![
        plot_at("plot_empty", 8.0, 8.0, None),
        plot_at(
            "plot_other",
            1.0,
            2.0,
            Some(crop_at("wheat", 2.0, 1.0, 2.0, 80.0, 90.0)),
        ),
    ];
    set_inventory(&mut s, vec![speed_fertilizer()]);
    let plots_before = w(&mut s).farm_plots.clone();
    let inv_before = w(&mut s).player.inventory.clone();
    s.apply_fertilizer(Vector2D { x: 3.0, y: 5.0 }, FertilizerType::Speed);
    s.apply_fertilizer(Vector2D { x: 8.0, y: 8.0 }, FertilizerType::Quality);
    assert_eq!(w(&mut s).farm_plots, plots_before);
    assert_eq!(w(&mut s).player.inventory, inv_before);
}

// ------------------------------------------------------------------ createTool

#[test]
fn create_tool_ids_and_names() {
    assert_eq!(
        create_tool(ToolType::Hoe, ToolTier::Wood).id,
        "tool_hoe_wood"
    );
    let a = create_tool(ToolType::Axe, ToolTier::Iron);
    assert_eq!(a.id, "tool_axe_iron");
    assert_eq!(a, create_tool(ToolType::Axe, ToolTier::Iron));
    let can = create_tool(ToolType::WateringCan, ToolTier::Wood);
    assert_eq!(can.name, "Wood Watering can");
    assert_eq!(
        (can.durability, can.max_durability, can.efficiency),
        (50.0, 50.0, 1.0)
    );
    assert_eq!(
        create_tool(ToolType::Pickaxe, ToolTier::Diamond).max_durability,
        1000.0
    );
    assert_eq!(create_tool(ToolType::Hoe, ToolTier::Gold).efficiency, 2.0);
}

#[test]
fn equipped_tool_id_equals_inventory_tool_id_after_a_json_round_trip() {
    let mut s = game();
    let equipped = create_tool(ToolType::Hoe, ToolTier::Wood);
    let stored = create_tool(ToolType::Hoe, ToolTier::Wood);
    w(&mut s).player.inventory = vec![stored.to_item()];
    w(&mut s)
        .player
        .tools
        .insert(ToolType::Hoe, equipped.clone());
    let json = serde_json::to_string(s.world.as_ref().unwrap()).unwrap();
    let loaded: GameWorld = serde_json::from_str(&json).unwrap();
    let equipped_id = loaded.player.tools[&ToolType::Hoe].id.clone();
    assert_eq!(equipped_id, "tool_hoe_wood");
    assert_eq!(
        loaded
            .player
            .inventory
            .iter()
            .find(|i| i.id == equipped.id)
            .unwrap()
            .id,
        equipped_id
    );
}

// ------------------------------------------------------------------ exhaustion

#[test]
fn exhaustion_refuses_heavy_swings() {
    let mut s = game();
    assert_eq!(w(&mut s).player.is_exhausted, Some(false));
    w(&mut s).player.stamina = 0.0;
    w(&mut s).player.is_exhausted = Some(false);
    add_tree(&mut s, "tree_tired");
    add_deposit(&mut s, "ore_tired");
    w(&mut s).farm_plots = vec![plot_at(
        "plot_exhausted",
        4.0,
        4.0,
        Some(crop_at("carrot", 2.0, 4.0, 4.0, 10.0, 80.0)),
    )];
    let inv_before = w(&mut s).player.inventory.clone();

    s.mine_ore("ore_tired");
    s.harvest_wood("tree_tired");
    s.create_farm_plot(Vector2D { x: 8.0, y: 8.0 });
    s.water_crop("plot_exhausted");

    let world = w(&mut s);
    assert_eq!(world.player.is_exhausted, Some(true));
    assert_eq!(world.player.stamina, 0.0);
    assert_eq!(world.ore_deposits[0].durability, 100.0);
    assert_eq!(world.wood_sources[0].health, 100.0);
    assert!(!world.farm_plots.iter().any(|p| p.position.x == 8.0));
    assert_eq!(world.player.inventory, inv_before);
    assert!(count(&s, EXHAUSTED_MESSAGE) >= 4);
    assert_eq!(plot_crop(&s, "plot_exhausted").unwrap().water_level, 10.0);
}

#[test]
fn sleep_lets_swings_through_again() {
    let mut s = game();
    w(&mut s).player.stamina = 0.0;
    w(&mut s).player.is_exhausted = Some(true);
    add_deposit(&mut s, "ore_rest");
    s.sleep(false);
    assert_eq!(
        (w(&mut s).player.stamina, w(&mut s).player.is_exhausted),
        (100.0, Some(false))
    );
    s.mine_ore("ore_rest");
    assert_eq!(w(&mut s).ore_deposits[0].durability, 90.0);
    assert!(
        w(&mut s)
            .player
            .inventory
            .iter()
            .any(|i| i.kind == ItemType::Ore)
    );

    w(&mut s).player.stamina = 0.0;
    w(&mut s).player.is_exhausted = Some(true);
    s.sleep(true);
    assert_eq!(
        (w(&mut s).player.stamina, w(&mut s).player.is_exhausted),
        (50.0, Some(false))
    );

    w(&mut s).player.stamina = 0.0;
    w(&mut s).player.is_exhausted = None;
    s.sync_exhaustion();
    assert_eq!(w(&mut s).player.is_exhausted, Some(true));
    s.sleep(false);
    s.sync_exhaustion();
    assert_eq!(w(&mut s).player.is_exhausted, Some(false));
}

// ------------------------------------------------------------------ harvestCrop

#[test]
fn harvest_sets_crop_null_and_allows_replanting() {
    let mut s = game();
    w(&mut s).farm_plots = vec![plot_at(
        "plot_harvest_test",
        1.0,
        2.0,
        Some(crop_at("carrot", 4.0, 1.0, 2.0, 100.0, 100.0)),
    )];
    let exp = w(&mut s).player.experience;
    let inv_len = w(&mut s).player.inventory.len();
    s.harvest_crop("plot_harvest_test");
    assert_eq!(w(&mut s).farm_plots[0].crop, Some(None));
    assert_eq!(w(&mut s).player.inventory.len(), inv_len + 1);
    assert_eq!(w(&mut s).player.experience, exp);
    s.plant_crop("plot_harvest_test", "wheat");
    let c = plot_crop(&s, "plot_harvest_test").unwrap();
    assert_eq!(
        (c.kind.as_str(), c.stage),
        ("wheat", CropStage::Seed.value())
    );
}

#[test]
fn harvest_returns_early_when_crop_is_null() {
    let mut s = game();
    w(&mut s).farm_plots = vec![plot_at("plot_harvest_test", 1.0, 2.0, None)];
    let before = w(&mut s).player.inventory.clone();
    s.harvest_crop("plot_harvest_test");
    assert_eq!(w(&mut s).farm_plots[0].crop, Some(None));
    assert_eq!(w(&mut s).player.inventory, before);
}

// ------------------------------------------------------------------ craft recipes / checkCanCraft

#[test]
fn iron_hoe_recipe_fields() {
    let recipe = crafting_recipes()
        .into_iter()
        .find(|r| r.id == "upgrade_hoe_iron")
        .unwrap();
    let json = serde_json::to_value(&recipe).unwrap();
    assert_eq!(
        json,
        json!({
            "id": "upgrade_hoe_iron", "name": "Iron Hoe", "description": "Professional farming tool.",
            "inputs": { "wood": 50, "iron": 10 },
            "output": { "type": "tool", "id": "hoe", "toolTier": "iron" },
            "type": "upgrade", "cost": 1000.0, "requiredLevel": 5.0
        })
    );
}

#[test]
fn check_can_craft_iron_hoe() {
    let mut s = game();
    set_inventory(&mut s, vec![]);
    assert!(!s.check_can_craft("upgrade_hoe_iron"));
    set_inventory(
        &mut s,
        vec![
            stack("wood_1", "Wood", ItemType::Wood, 50.0),
            stack("iron", "iron", ItemType::Ore, 10.0),
        ],
    );
    assert!(s.check_can_craft("upgrade_hoe_iron"));
    set_inventory(
        &mut s,
        vec![
            stack("wood_1", "Wood", ItemType::Wood, 50.0),
            stack("ore_iron", "ore_iron", ItemType::Ore, 10.0),
        ],
    );
    assert!(!s.check_can_craft("upgrade_hoe_iron"));
    assert!(!s.check_can_craft("no_such_recipe"));
}

#[test]
fn craft_item_pays_across_type_keyed_stacks() {
    let mut s = game();
    {
        let p = &mut w(&mut s).player;
        p.level = 2.0;
        p.coins = 500.0;
        p.inventory = vec![
            stack("wood_1", "Timber", ItemType::Wood, 10.0),
            stack("wood_2", "Logs", ItemType::Wood, 20.0),
            stack("stone_9", "Rubble", ItemType::Stone, 15.0),
            stack("item_hay_starting", "Hay", ItemType::Crop, 50.0),
        ];
    }
    s.craft_item("upgrade_hoe_stone");
    let p = &w(&mut s).player;
    assert_eq!(p.coins, 300.0);
    assert_eq!(p.tools[&ToolType::Hoe].tier, ToolTier::Stone);
    assert_eq!(
        crate::crafting_inputs::count_crafting_input(&p.inventory, "wood"),
        5.0
    );
    assert_eq!(
        crate::crafting_inputs::count_crafting_input(&p.inventory, "stone"),
        0.0
    );
    assert_eq!(
        p.inventory
            .iter()
            .find(|i| i.id == "item_hay_starting")
            .unwrap()
            .quantity,
        50.0
    );
}

#[test]
fn craft_item_does_nothing_when_short() {
    let mut s = game();
    {
        let p = &mut w(&mut s).player;
        p.level = 2.0;
        p.coins = 500.0;
        p.inventory = vec![stack("wood_1", "Timber", ItemType::Wood, 4.0)];
    }
    s.craft_item("upgrade_hoe_stone");
    let p = &w(&mut s).player;
    assert_eq!(p.coins, 500.0);
    assert_eq!(p.tools[&ToolType::Hoe].tier, ToolTier::Wood);
    assert_eq!((p.inventory.len(), p.inventory[0].quantity), (1, 4.0));
}

#[test]
fn craft_item_building_and_item_outputs_stack() {
    let mut s = game();
    {
        let p = &mut w(&mut s).player;
        p.level = 9.0;
        p.coins = 9999.0;
        p.inventory = vec![
            stack("wood", "Wood", ItemType::Wood, 100.0),
            stack("stone", "Stone", ItemType::Stone, 100.0),
        ];
    }
    s.craft_item("craft_fertilizer_speed");
    s.craft_item("craft_fertilizer_speed");
    let f = inv_item(&s, "fertilizer_speed").unwrap();
    assert_eq!(
        (f.quantity, f.sell_value, f.kind),
        (10.0, 10.0, ItemType::Decoration)
    );
    {
        let p = &mut w(&mut s).player;
        p.inventory.push(stack("iron", "Iron", ItemType::Ore, 10.0));
        p.inventory
            .push(stack("copper", "Copper", ItemType::Ore, 10.0));
    }
    s.craft_item("craft_sprinkler_basic");
    let sp = inv_item(&s, "sprinkler_basic").unwrap();
    assert_eq!((sp.sell_value, sp.rarity), (250.0, Rarity::Rare));
}

// ------------------------------------------------------------------ vehicles

#[test]
fn spawn_vehicle_assigns_sequential_ids() {
    let mut s = game();
    s.spawn_vehicle(
        VehicleType::Tractor,
        Vector3D {
            x: 1.0,
            y: 2.0,
            z: 0.0,
        },
    );
    s.spawn_vehicle(
        VehicleType::Truck,
        Vector3D {
            x: 3.0,
            y: 4.0,
            z: 0.0,
        },
    );
    let ids: Vec<_> = w(&mut s)
        .vehicles
        .iter()
        .filter(|v| v.id.starts_with("vehicle_"))
        .map(|v| v.id.clone())
        .collect();
    assert_eq!(ids, vec!["vehicle_tractor_0", "vehicle_truck_1"]);
    assert_eq!(s.next_vehicle_id, 2.0);
}

#[test]
fn spawn_vehicle_without_world_keeps_counter() {
    let mut s = GameState {
        next_vehicle_id: 4.0,
        ..GameState::default()
    };
    s.spawn_vehicle(
        VehicleType::Tractor,
        Vector3D {
            x: 1.0,
            y: 2.0,
            z: 0.0,
        },
    );
    assert!(s.world.is_none());
    assert_eq!(s.next_vehicle_id, 4.0);
}

#[test]
fn new_game_restarts_the_vehicle_sequence() {
    let mut s = game();
    s.spawn_vehicle(
        VehicleType::Truck,
        Vector3D {
            x: 3.0,
            y: 4.0,
            z: 0.0,
        },
    );
    assert_eq!(s.next_vehicle_id, 1.0);
    s.create_new_game("Farmer");
    s.spawn_vehicle(
        VehicleType::Tractor,
        Vector3D {
            x: 1.0,
            y: 2.0,
            z: 0.0,
        },
    );
    let ids: Vec<_> = w(&mut s).vehicles.iter().map(|v| v.id.clone()).collect();
    assert!(ids.contains(&"vehicle_tractor_0".to_string()));
    assert!(!ids.contains(&"vehicle_truck_1".to_string()));
    assert_eq!(s.next_vehicle_id, 1.0);
}

#[test]
fn counter_survives_save_and_load_without_reusing_ids() {
    let mut s = game();
    s.spawn_vehicle(
        VehicleType::Tractor,
        Vector3D {
            x: 1.0,
            y: 2.0,
            z: 0.0,
        },
    );
    s.spawn_vehicle(
        VehicleType::Truck,
        Vector3D {
            x: 3.0,
            y: 4.0,
            z: 0.0,
        },
    );
    s.mount_vehicle("vehicle_tractor_0");
    s.save_game();
    let world = s.world.clone().unwrap();
    assert_eq!(
        world.player.mounted_vehicle_id.as_deref(),
        Some("vehicle_tractor_0")
    );
    assert_eq!(world.next_vehicle_id, Some(2.0));
    let saved = serde_json::to_string(&world).unwrap();
    assert!(saved.contains("\"nextVehicleId\":2"));
    let loaded: GameWorld = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        loaded.player.mounted_vehicle_id.as_deref(),
        Some("vehicle_tractor_0")
    );
    s.world = Some(loaded);
    s.next_vehicle_id = 0.0;
    s.spawn_vehicle(
        VehicleType::Tractor,
        Vector3D {
            x: 8.0,
            y: 8.0,
            z: 0.0,
        },
    );
    let ids: Vec<_> = w(&mut s).vehicles.iter().map(|v| v.id.clone()).collect();
    assert_eq!(ids.iter().filter(|i| *i == "vehicle_tractor_0").count(), 1);
    assert_eq!(ids.last().unwrap(), "vehicle_tractor_2");
    assert_eq!(s.next_vehicle_id, 3.0);
}

#[test]
fn mounting_a_second_vehicle_releases_the_first() {
    let mut s = game();
    s.spawn_vehicle(
        VehicleType::Tractor,
        Vector3D {
            x: 1.0,
            y: 2.0,
            z: 0.0,
        },
    );
    s.spawn_vehicle(
        VehicleType::Truck,
        Vector3D {
            x: 3.0,
            y: 4.0,
            z: 0.0,
        },
    );
    let mounted = |s: &mut GameState, id: &str| -> Option<bool> {
        w(s).vehicles
            .iter()
            .find(|v| v.id == id)
            .and_then(|v| v.extra.get("isMounted"))
            .and_then(Value::as_bool)
    };
    s.mount_vehicle("vehicle_truck_1");
    assert_eq!(
        w(&mut s).player.mounted_vehicle_id.as_deref(),
        Some("vehicle_truck_1")
    );
    assert_eq!(mounted(&mut s, "vehicle_truck_1"), Some(true));
    s.mount_vehicle("vehicle_tractor_0");
    assert_eq!(mounted(&mut s, "vehicle_truck_1"), Some(false));
    assert_eq!(mounted(&mut s, "vehicle_tractor_0"), Some(true));
    assert_eq!(
        w(&mut s).player.mounted_vehicle_id.as_deref(),
        Some("vehicle_tractor_0")
    );
    let player_id = w(&mut s).player.id.clone();
    let world = w(&mut s);
    assert_eq!(
        world
            .vehicles
            .iter()
            .find(|v| v.id == "vehicle_truck_1")
            .unwrap()
            .mounted_by,
        None
    );
    assert_eq!(
        world
            .vehicles
            .iter()
            .find(|v| v.id == "vehicle_tractor_0")
            .unwrap()
            .mounted_by,
        Some(player_id)
    );
    s.dismount_vehicle();
    assert_eq!(w(&mut s).player.mounted_vehicle_id, None);
    assert_eq!(mounted(&mut s, "vehicle_tractor_0"), Some(false));
}

// ------------------------------------------------------------------ movePlayer

fn tile(x: f64, y: f64, kind: &str, walkable: bool) -> SoilTile {
    SoilTile {
        position: Vector2D { x, y },
        state: None,
        kind: Some(kind.into()),
        walkable: Some(walkable),
        fertilizer: None,
        crop: None,
        extra: Map::new(),
    }
}

fn building_at(id: &str, x: f64, y: f64) -> Building {
    Building {
        id: id.into(),
        kind: "barn".into(),
        position: Vector3D { x, y, z: 0.0 },
        rotation: 0.0,
        unlocked: true,
        level: 1.0,
        sprite_id: "building_barn".into(),
        customization: None,
        automation_type: None,
        range: None,
        dimensions: None,
        machine_state: None,
        extra: Map::new(),
    }
}

#[test]
fn move_blocked_by_unwalkable_tile() {
    let mut s = game();
    let start = w(&mut s).player.position;
    w(&mut s).tiles = Some(vec![
        tile(3.0, 4.0, "water", false),
        tile(6.0, 7.0, "grass", true),
    ]);
    s.move_player(Vector3D {
        x: 3.0,
        y: 4.0,
        z: 9.0,
    });
    assert_eq!(w(&mut s).player.position, start);
}

#[test]
fn move_blocked_by_building_footprint() {
    let mut s = game();
    let start = w(&mut s).player.position;
    w(&mut s).buildings = vec![building_at("barn_block", 12.8, 4.1)];
    w(&mut s).tiles = Some(vec![tile(12.0, 4.0, "grass", true)]);
    s.move_player(Vector3D {
        x: 12.0,
        y: 4.0,
        z: 3.0,
    });
    assert_eq!(w(&mut s).player.position, start);
    s.move_player(Vector3D {
        x: 12.8,
        y: 4.1,
        z: 3.0,
    });
    assert_eq!(
        w(&mut s).player.position,
        Vector3D {
            x: 12.8,
            y: 4.1,
            z: 3.0
        }
    );
}

#[test]
fn move_onto_walkable_grass() {
    let mut s = game();
    w(&mut s).tiles = Some(vec![
        tile(3.0, 4.0, "water", false),
        tile(6.0, 7.0, "grass", true),
    ]);
    s.move_player(Vector3D {
        x: 6.0,
        y: 7.0,
        z: 1.0,
    });
    assert_eq!(
        w(&mut s).player.position,
        Vector3D {
            x: 6.0,
            y: 7.0,
            z: 1.0
        }
    );
}

#[test]
fn move_without_tiles_still_blocks_buildings() {
    let mut s = game();
    let start = w(&mut s).player.position;
    assert!(w(&mut s).tiles.is_none());
    s.move_player(Vector3D {
        x: 55.0,
        y: 45.0,
        z: 2.0,
    });
    assert_eq!(w(&mut s).player.position, start);
    s.move_player(Vector3D {
        x: 8.0,
        y: 9.0,
        z: 2.0,
    });
    assert_eq!(
        w(&mut s).player.position,
        Vector3D {
            x: 8.0,
            y: 9.0,
            z: 2.0
        }
    );
}

#[test]
fn move_while_mounted_moves_the_vehicle() {
    let mut s = game();
    s.mount_vehicle("starting_tractor");
    s.move_player(Vector3D {
        x: 20.0,
        y: 21.0,
        z: 1.0,
    });
    let world = w(&mut s);
    assert_eq!(
        world.vehicles[0].position,
        Vector3D {
            x: 20.0,
            y: 21.0,
            z: 1.0
        }
    );
    assert_eq!(world.player.position, world.vehicles[0].position);
}

// ------------------------------------------------------------------ plantCrop

#[test]
fn plant_crop_leaves_a_living_crop_alone() {
    let mut s = game();
    let crop = crop_at("carrot", 2.0, 3.0, 4.0, 80.0, 90.0);
    w(&mut s).farm_plots = vec![plot_at("plot_plant_test", 3.0, 4.0, Some(crop.clone()))];
    s.plant_crop("plot_plant_test", "wheat");
    assert_eq!(plot_crop(&s, "plot_plant_test"), Some(&crop));
    assert!(s.log.contains(&"This plot already has a crop!".to_string()));
}

#[test]
fn plant_crop_replaces_a_dead_crop() {
    let mut s = game();
    w(&mut s).farm_plots = vec![plot_at(
        "plot_plant_test",
        3.0,
        4.0,
        Some(crop_at("carrot", 5.0, 3.0, 4.0, 0.0, 0.0)),
    )];
    s.plant_crop("plot_plant_test", "wheat");
    let c = plot_crop(&s, "plot_plant_test").unwrap();
    assert_ne!(c.id, "crop_3_4");
    assert_eq!(
        (c.kind.as_str(), c.stage, c.water_level, c.health),
        ("wheat", 0.0, 100.0, 100.0)
    );
    assert!(s.log.is_empty());
}

#[test]
fn plant_crop_on_empty_plot() {
    let mut s = game();
    w(&mut s).farm_plots = vec![plot_at("plot_plant_test", 3.0, 4.0, None)];
    s.plant_crop("plot_plant_test", "wheat");
    let c = plot_crop(&s, "plot_plant_test").unwrap();
    assert_eq!(
        (c.kind.as_str(), c.stage, c.water_level, c.health),
        ("wheat", 0.0, 100.0, 100.0)
    );
    assert_eq!(c.id, format!("crop_{}", NOW as i64));
}

// ------------------------------------------------------------------ plantSeed

fn corn_seeds(q: f64) -> Item {
    Item::new(
        "corn_seeds",
        "Corn Seeds",
        ItemType::Seed,
        q,
        20.0,
        "corn",
        Rarity::Common,
    )
}

fn soil(
    x: f64,
    y: f64,
    state: &str,
    fertilizer: Option<FertilizerType>,
    crop: Option<Crop>,
) -> SoilTile {
    SoilTile {
        position: Vector2D { x, y },
        state: Some(state.into()),
        kind: None,
        walkable: Some(true),
        fertilizer,
        crop: crop.map(Some),
        extra: Map::new(),
    }
}

fn set_farm(s: &mut GameState, tiles: Vec<SoilTile>, inventory: Vec<Item>, season: Season) {
    let world = w(s);
    world.season = season;
    world.player.inventory = inventory;
    world.tiles = Some(tiles);
}

fn tiles_of(s: &mut GameState) -> Vec<SoilTile> {
    w(s).tiles.clone().unwrap_or_default()
}

#[test]
fn plant_seed_untilled_soil_keeps_the_seed() {
    let mut s = game();
    set_farm(
        &mut s,
        vec![soil(4.0, 5.0, "grass", None, None)],
        vec![
            corn_seeds(3.0),
            stack("wheat", "Wheat", ItemType::Crop, 5.0),
        ],
        Season::Spring,
    );
    let before = s.world.clone();
    s.plant_seed(4.0, 5.0, "corn_seeds");
    assert_eq!(s.world, before);
    assert!(!s.log.contains(&"Cannot plant in this season!".to_string()));
}

#[test]
fn plant_seed_occupied_tile_keeps_the_seed() {
    let mut s = game();
    let mut c = crop_at("wheat", 2.0, 4.0, 5.0, 80.0, 90.0);
    c.current_days_grown = Some(2.0);
    set_farm(
        &mut s,
        vec![soil(
            4.0,
            5.0,
            "tilled_dry",
            Some(FertilizerType::Quality),
            Some(c.clone()),
        )],
        vec![corn_seeds(3.0)],
        Season::Spring,
    );
    let before = s.world.clone();
    s.plant_seed(4.0, 5.0, "corn_seeds");
    assert_eq!(s.world, before);
    assert_eq!(tiles_of(&mut s)[0].crop, Some(Some(c)));
}

#[test]
fn plant_seed_wrong_season_toasts_and_keeps_the_seed() {
    let mut s = game();
    set_farm(
        &mut s,
        vec![soil(
            4.0,
            5.0,
            "tilled_dry",
            Some(FertilizerType::Speed),
            None,
        )],
        vec![
            corn_seeds(3.0),
            stack("wheat", "Wheat", ItemType::Crop, 5.0),
        ],
        Season::Autumn,
    );
    let before = s.world.clone();
    s.plant_seed(4.0, 5.0, "corn_seeds");
    assert_eq!(count(&s, "Cannot plant in this season!"), 1);
    assert_eq!(s.world, before);
}

#[test]
fn plant_seed_spends_one_seed_and_plants_stage_zero() {
    for state in ["tilled_dry", "tilled_wet"] {
        let mut s = game();
        let neighbor = soil(1.0, 1.0, "grass", None, None);
        set_farm(
            &mut s,
            vec![
                neighbor.clone(),
                soil(4.0, 5.0, state, Some(FertilizerType::Quality), None),
            ],
            vec![
                corn_seeds(3.0),
                stack("wheat", "Wheat", ItemType::Crop, 5.0),
            ],
            Season::Spring,
        );
        s.plant_seed(4.0, 5.0, "corn_seeds");
        assert_eq!(inv_item(&s, "corn_seeds").unwrap().quantity, 2.0);
        assert_eq!(inv_item(&s, "wheat").unwrap().quantity, 5.0);
        let tiles = tiles_of(&mut s);
        let planted = tiles
            .iter()
            .find(|t| t.position.x == 4.0 && t.position.y == 5.0)
            .unwrap()
            .crop
            .clone()
            .unwrap()
            .unwrap();
        assert_eq!(planted.kind, "corn");
        assert_eq!(planted.stage, CropStage::Seed.value());
        assert_eq!(planted.current_days_grown, Some(0.0));
        assert_eq!(planted.fertilizer, Some(FertilizerType::Quality));
        assert_eq!(tiles[0], neighbor);
        assert_eq!(planted.id, format!("crop_4_5_{}", NOW as i64));
        assert!(s.log.is_empty());
    }
}

#[test]
fn plant_seed_without_the_seed_does_not_plant() {
    let mut s = game();
    set_farm(
        &mut s,
        vec![soil(
            4.0,
            5.0,
            "tilled_wet",
            Some(FertilizerType::Water),
            None,
        )],
        vec![stack("wheat", "Wheat", ItemType::Crop, 5.0)],
        Season::Spring,
    );
    let before = s.world.clone();
    s.plant_seed(4.0, 5.0, "corn_seeds");
    assert_eq!(s.world, before);
}

// ------------------------------------------------------------------ sellInventoryItem & ledger

fn wheat(quantity: f64, quality: Option<Quality>, sell_value: f64) -> Item {
    let mut i = Item::new(
        "wheat",
        "Wheat",
        ItemType::Crop,
        quantity,
        sell_value,
        "wheat",
        Rarity::Common,
    );
    i.quality = quality;
    i
}

fn shipped(s: &mut GameState) -> Vec<ShippedTodayEntry> {
    w(s).shipped_today.clone()
}

#[test]
fn sell_pays_sell_value_times_quality() {
    let mut s = game();
    set_inventory(&mut s, vec![wheat(2.0, Some(Quality::Gold), 10.0)]);
    let coins = w(&mut s).player.coins;
    let earned = s.sell_inventory_item("wheat", 2.0);
    assert_eq!(earned, 10.0 * 1.5 * 2.0);
    assert_eq!(w(&mut s).player.coins, coins + earned);
    assert!(inv_item(&s, "wheat").is_none());
}

#[test]
fn sell_pays_base_rate_without_quality() {
    let mut s = game();
    set_inventory(&mut s, vec![wheat(3.0, None, 8.0)]);
    let coins = w(&mut s).player.coins;
    assert_eq!(s.sell_inventory_item("wheat", 1.0), 8.0);
    assert_eq!(w(&mut s).player.coins, coins + 8.0);
    assert_eq!(inv_item(&s, "wheat").unwrap().quantity, 2.0);
    assert_eq!(inv_item(&s, "wheat").unwrap().quality, None);
}

#[test]
fn sell_failure_grants_nothing() {
    let mut s = game();
    set_inventory(&mut s, vec![wheat(3.0, Some(Quality::Iridium), 10.0)]);
    let coins = w(&mut s).player.coins;
    assert_eq!(s.sell_inventory_item("wheat", 10.0), 0.0);
    assert_eq!(w(&mut s).player.coins, coins);
    assert_eq!(inv_item(&s, "wheat").unwrap().quantity, 3.0);
}

#[test]
fn quality_is_applied_once_from_harvest() {
    let mut s = game();
    w(&mut s).player.level = 1.0;
    w(&mut s).farm_plots = vec![plot_at(
        "plot_quality_sale",
        2.0,
        3.0,
        Some(crop_at("wheat", 4.0, 2.0, 3.0, 100.0, 100.0)),
    )];
    // Find a seed whose first roll is below 0.17 (gold at level 1) so the outcome is deterministic.
    s.rng = (0..10_000u32)
        .map(Rng::new)
        .find(|r| r.clone().next_f64() < 0.1)
        .unwrap();
    s.harvest_crop("plot_quality_sale");
    let harvested = w(&mut s)
        .player
        .inventory
        .iter()
        .find(|i| i.sprite_id == "wheat")
        .cloned()
        .unwrap();
    assert_eq!(harvested.quality, Some(Quality::Gold));
    assert_eq!(harvested.sell_value, 10.0);
    let coins = w(&mut s).player.coins;
    let earned = s.sell_inventory_item(&harvested.id, harvested.quantity);
    let once = 10.0 * 1.5 * harvested.quantity;
    assert_eq!(earned, once);
    assert_eq!(w(&mut s).player.coins, coins + once);
}

#[test]
fn silver_milk_pays_125_once() {
    let mut s = game();
    w(&mut s).animals = vec![Animal {
        id: "cow_silver".into(),
        kind: AnimalKind::Cow,
        name: "Bessie".into(),
        building_id: "barn".into(),
        hunger: 100.0,
        affection: 500.0,
        last_fed_day: 0.0,
        has_product: true,
        position: Vector2D { x: 1.0, y: 1.0 },
        rotation: 0.0,
    }];
    s.collect_animal_product("cow_silver");
    let milk = w(&mut s)
        .player
        .inventory
        .iter()
        .find(|i| i.sprite_id == "milk")
        .cloned()
        .unwrap();
    assert_eq!(
        (milk.quality, milk.sell_value),
        (Some(Quality::Silver), 100.0)
    );
    let coins = w(&mut s).player.coins;
    assert_eq!(s.sell_inventory_item(&milk.id, 1.0), 125.0);
    assert_eq!(w(&mut s).player.coins, coins + 125.0);
    assert!(!w(&mut s).animals[0].has_product);
}

#[test]
fn ledger_records_one_row_per_sale() {
    let mut s = game();
    set_inventory(&mut s, vec![wheat(4.0, Some(Quality::Gold), 10.0)]);
    let coins = w(&mut s).player.coins;
    let earned = s.sell_inventory_item("wheat", 4.0);
    assert_eq!(
        shipped(&mut s),
        vec![ShippedTodayEntry {
            name: "Wheat".into(),
            quantity: 4.0,
            gold: 60.0
        }]
    );
    assert_eq!(earned, 60.0);
    assert_eq!(w(&mut s).player.coins, coins + earned);
}

#[test]
fn ledger_ignores_failed_sales() {
    let mut s = game();
    let existing = ShippedTodayEntry {
        name: "Hay".into(),
        quantity: 1.0,
        gold: 5.0,
    };
    w(&mut s).shipped_today = vec![existing.clone()];
    set_inventory(&mut s, vec![wheat(1.0, Some(Quality::Gold), 10.0)]);
    let coins = w(&mut s).player.coins;
    assert_eq!(s.sell_inventory_item("wheat", 5.0), 0.0);
    assert_eq!(w(&mut s).player.coins, coins);
    assert_eq!(shipped(&mut s), vec![existing]);
}

#[test]
fn ledger_records_harvest_sales_once() {
    let mut s = game();
    let coins = w(&mut s).player.coins;
    w(&mut s).farm_plots = vec![
        plot_at(
            "plot_wheat",
            1.0,
            1.0,
            Some(crop_at("wheat", 4.0, 1.0, 1.0, 100.0, 100.0)),
        ),
        plot_at(
            "plot_tomato",
            2.0,
            1.0,
            Some(crop_at("tomato", 4.0, 2.0, 1.0, 100.0, 100.0)),
        ),
        plot_at(
            "plot_growing",
            3.0,
            1.0,
            Some(crop_at("corn", 2.0, 3.0, 1.0, 100.0, 100.0)),
        ),
    ];
    let ids: Vec<String> = ["plot_wheat", "plot_tomato", "plot_growing"]
        .map(String::from)
        .to_vec();
    let earned = s.sell_harvestable_crops(&ids);
    let again = s.sell_harvestable_crops(&ids[..2]);
    let rows = shipped(&mut s);
    assert_eq!((earned, again), (2.0, 0.0));
    assert_eq!(
        rows,
        vec![
            ShippedTodayEntry {
                name: "wheat".into(),
                quantity: 1.0,
                gold: 1.0
            },
            ShippedTodayEntry {
                name: "tomato".into(),
                quantity: 1.0,
                gold: 1.0
            },
        ]
    );
    assert_eq!(w(&mut s).player.coins, coins + 2.0);
    // sold plots lose the crop key and gain wateredAt
    assert_eq!(w(&mut s).farm_plots[0].crop, None);
    assert!(w(&mut s).farm_plots[0].extra.contains_key("wateredAt"));
}

#[test]
fn ledger_clears_when_the_day_rolls() {
    let mut s = game();
    set_inventory(&mut s, vec![wheat(1.0, Some(Quality::Normal), 10.0)]);
    s.sell_inventory_item("wheat", 1.0);
    let season = w(&mut s).season;
    let start_day = w(&mut s).total_days_played;
    let coins = w(&mut s).player.coins;
    s.advance_time(1079.0);
    assert_eq!(w(&mut s).day_time, 1439.0);
    assert_eq!(w(&mut s).total_days_played, start_day);
    assert_eq!(shipped(&mut s).len(), 1);
    s.advance_time(1.0);
    assert_eq!(w(&mut s).total_days_played, start_day + 1.0);
    assert!(shipped(&mut s).is_empty());
    assert_eq!(w(&mut s).season, season);
    assert_eq!(w(&mut s).player.coins, coins);
}

#[test]
fn continue_from_evening_clears_the_ledger_at_sunrise() {
    let mut s = game();
    set_inventory(&mut s, vec![wheat(2.0, Some(Quality::Gold), 10.0)]);
    s.sell_inventory_item("wheat", 2.0);
    assert_eq!(shipped(&mut s).len(), 1);
    w(&mut s).day_time = 23.0 * 60.0;
    let start_day = w(&mut s).total_days_played;
    let minutes = crate::shipping_summary::minutes_until_next_sunrise(23.0 * 60.0);
    s.advance_time(minutes);
    assert_eq!(minutes, 420.0);
    assert_eq!(w(&mut s).day_time, 360.0);
    assert_eq!(w(&mut s).total_days_played, start_day + 1.0);
    assert!(shipped(&mut s).is_empty());
}

// ------------------------------------------------------------------ tool durability

#[test]
fn durability_one_tools_break_after_one_use() {
    let mut s = game();
    let hoe = tool_with(ToolType::Hoe, 1.0);
    equip(&mut s, hoe.clone());
    s.create_farm_plot(Vector2D { x: 4.0, y: 5.0 });
    assert!(inv_item(&s, &hoe.id).is_none());
    assert_eq!(w(&mut s).farm_plots.len(), 1);
    let axe = tool_with(ToolType::Axe, 1.0);
    equip(&mut s, axe.clone());
    add_tree(&mut s, "tree_break");
    s.harvest_wood("tree_break");
    assert!(inv_item(&s, &axe.id).is_none());
    let pick = tool_with(ToolType::Pickaxe, 1.0);
    equip(&mut s, pick.clone());
    add_deposit(&mut s, "ore_break");
    s.mine_ore("ore_break");
    assert!(inv_item(&s, &pick.id).is_none());
    assert_eq!(inv_item(&s, "item_hay_starting").unwrap().quantity, 50.0);
}

#[test]
fn durability_five_tools_survive_four_uses() {
    let mut s = game();
    let hoe = tool_with(ToolType::Hoe, 5.0);
    equip(&mut s, hoe.clone());
    for plot in 0..4 {
        s.create_farm_plot(Vector2D {
            x: f64::from(plot),
            y: 0.0,
        });
    }
    let kept = inv_item(&s, &hoe.id).unwrap();
    assert_eq!(kept.id, "tool_hoe_wood");
    assert_eq!(kept.extra["durability"], json!(1.0));
    assert_eq!(w(&mut s).player.tools[&ToolType::Hoe].durability, 1.0);
    assert_eq!(hoe.durability, 5.0);

    let axe = tool_with(ToolType::Axe, 5.0);
    equip(&mut s, axe.clone());
    for swing in 0..4 {
        add_tree(&mut s, &format!("tree_wear_{swing}"));
        s.harvest_wood(&format!("tree_wear_{swing}"));
    }
    assert_eq!(
        inv_item(&s, &axe.id).unwrap().extra["durability"],
        json!(1.0)
    );

    let pick = tool_with(ToolType::Pickaxe, 5.0);
    equip(&mut s, pick.clone());
    add_deposit(&mut s, "ore_wear");
    for _ in 0..4 {
        s.mine_ore("ore_wear");
    }
    assert_eq!(
        inv_item(&s, &pick.id).unwrap().extra["durability"],
        json!(1.0)
    );
}

#[test]
fn breaking_notification_shows_exactly_once() {
    let mut s = game();
    let hoe = tool_with(ToolType::Hoe, 1.0);
    equip(&mut s, hoe.clone());
    s.create_farm_plot(Vector2D { x: 1.0, y: 1.0 });
    s.create_farm_plot(Vector2D { x: 2.0, y: 2.0 });
    assert_eq!(count(&s, &format!("Your {} broke!", hoe.name)), 1);

    s.take_log();
    let axe = tool_with(ToolType::Axe, 1.0);
    equip(&mut s, axe.clone());
    add_tree(&mut s, "tree_notice");
    s.harvest_wood("tree_notice");
    add_tree(&mut s, "tree_notice_again");
    s.harvest_wood("tree_notice_again");
    assert_eq!(count(&s, &format!("Your {} broke!", axe.name)), 1);

    s.take_log();
    let pick = tool_with(ToolType::Pickaxe, 1.0);
    equip(&mut s, pick.clone());
    add_deposit(&mut s, "ore_notice");
    s.mine_ore("ore_notice");
    s.mine_ore("ore_notice");
    assert_eq!(count(&s, &format!("Your {} broke!", pick.name)), 1);
}

#[test]
fn watering_can_breaks_at_zero_and_wears_otherwise() {
    let mut s = game();
    let broken = tool_with(ToolType::WateringCan, 1.0);
    equip(&mut s, broken.clone());
    w(&mut s).farm_plots.push(plot_at(
        "plot_can_break",
        3.0,
        3.0,
        Some(crop_at("carrot", 2.0, 3.0, 3.0, 40.0, 80.0)),
    ));
    s.water_crop("plot_can_break");
    s.water_crop("plot_can_break");
    assert!(inv_item(&s, &broken.id).is_none());
    assert_eq!(
        w(&mut s).player.tools[&ToolType::WateringCan].durability,
        0.0
    );
    assert_eq!(plot_crop(&s, "plot_can_break").unwrap().water_level, 70.0);
    assert_eq!(count(&s, &format!("Your {} broke!", broken.name)), 1);

    s.take_log();
    let can = tool_with(ToolType::WateringCan, 5.0);
    equip(&mut s, can.clone());
    w(&mut s).farm_plots.push(plot_at(
        "plot_can_wear",
        3.0,
        3.0,
        Some(crop_at("carrot", 2.0, 3.0, 3.0, 0.0, 80.0)),
    ));
    for _ in 0..4 {
        s.water_crop("plot_can_wear");
    }
    assert_eq!(
        inv_item(&s, &can.id).unwrap().extra["durability"],
        json!(1.0)
    );
    assert_eq!(
        w(&mut s).player.tools[&ToolType::WateringCan].durability,
        1.0
    );
    assert_eq!(plot_crop(&s, "plot_can_wear").unwrap().water_level, 100.0);
    assert_eq!(count(&s, &format!("Your {} broke!", can.name)), 0);
    assert_eq!(inv_item(&s, "item_hay_starting").unwrap().quantity, 50.0);
}

// ------------------------------------------------------------------ waterCrop

#[test]
fn water_level_steps() {
    for (start, expected) in [(80.0, 100.0), (0.0, 30.0), (100.0, 100.0)] {
        let mut s = game();
        w(&mut s).farm_plots = vec![plot_at(
            "plot_water_test",
            5.0,
            6.0,
            Some(crop_at("carrot", 2.0, 5.0, 6.0, start, 77.0)),
        )];
        let before = plot_crop(&s, "plot_water_test").unwrap().clone();
        s.water_crop("plot_water_test");
        let after = plot_crop(&s, "plot_water_test").unwrap();
        assert_eq!(after.water_level, expected);
        assert_eq!(
            after,
            &Crop {
                water_level: expected,
                ..before
            }
        );
    }
}

#[test]
fn water_leaves_stamina_and_skips_dead_crops() {
    let mut s = game();
    w(&mut s).player.stamina = 64.0;
    w(&mut s).farm_plots = vec![plot_at(
        "plot_water_test",
        5.0,
        6.0,
        Some(crop_at("carrot", 2.0, 5.0, 6.0, 50.0, 77.0)),
    )];
    s.water_crop("plot_water_test");
    assert_eq!(plot_crop(&s, "plot_water_test").unwrap().water_level, 80.0);
    assert_eq!(w(&mut s).player.stamina, 64.0);

    w(&mut s).farm_plots = vec![plot_at(
        "plot_water_test",
        5.0,
        6.0,
        Some(crop_at("carrot", 5.0, 5.0, 6.0, 40.0, 77.0)),
    )];
    let can_before = w(&mut s).player.tools[&ToolType::WateringCan].durability;
    s.take_log();
    s.water_crop("plot_water_test");
    assert_eq!(plot_crop(&s, "plot_water_test").unwrap().water_level, 40.0);
    assert_eq!(
        w(&mut s).player.tools[&ToolType::WateringCan].durability,
        can_before
    );
    assert!(s.log.is_empty());
}

// ------------------------------------------------------------------ misc store behavior

#[test]
fn new_game_has_the_documented_initial_state() {
    let mut s = game();
    let world = w(&mut s);
    assert_eq!(world.player.coins, 3000.0);
    assert_eq!((world.day_time, world.season), (360.0, Season::Spring));
    assert_eq!(world.id, format!("world_{}", NOW as i64));
    assert_eq!(world.player.tools.len(), 5);
    assert_eq!(world.land_expansions.len(), 4);
    assert_eq!(world.next_vehicle_id, Some(0.0));
    assert_eq!(world.vehicles[0].id, "starting_tractor");
}

#[test]
fn experience_levels_every_thousand() {
    let mut s = game();
    s.add_experience(2500.0);
    assert_eq!(
        (w(&mut s).player.experience, w(&mut s).player.level),
        (2500.0, 3.0)
    );
}

#[test]
fn unlock_feature_is_a_set() {
    let mut s = game();
    s.unlock_feature("a");
    s.unlock_feature("a");
    s.unlock_feature("b");
    assert_eq!(
        w(&mut s).player.unlocks,
        vec!["a".to_string(), "b".to_string()]
    );
}

#[test]
fn purchase_land_expansion_checks_coins_and_level() {
    let mut s = game();
    s.purchase_land_expansion("expansion_1");
    assert_eq!(s.get_available_land_expansions().len(), 4);
    w(&mut s).player.level = 2.0;
    s.purchase_land_expansion("expansion_1");
    assert_eq!(s.get_purchased_land_expansions().len(), 1);
    assert_eq!(w(&mut s).player.coins, 2500.0);
    assert_eq!(w(&mut s).land_expansions[0].purchased_at, Some(NOW));
}

#[test]
fn homes_purchase_upgrade_and_claim() {
    let mut s = game();
    s.purchase_home(
        HomeType::Cottage,
        Vector3D {
            x: 1.0,
            y: 1.0,
            z: 0.0,
        },
    );
    assert_eq!(w(&mut s).player.coins, 2800.0);
    s.purchase_home(
        HomeType::Mansion,
        Vector3D {
            x: 2.0,
            y: 2.0,
            z: 0.0,
        },
    );
    assert_eq!(w(&mut s).home_buildings.len(), 1);
    assert!(
        s.log
            .iter()
            .any(|m| m == "Level 16 required to purchase mansion")
    );
    w(&mut s).player.level = 20.0;
    s.now_ms += 1.0; // ids are `home_<Date.now()>`: same-millisecond purchases would collide
    s.purchase_home(
        HomeType::VictorianHouse,
        Vector3D {
            x: 3.0,
            y: 3.0,
            z: 0.0,
        },
    );
    let id = w(&mut s).home_buildings[1].base.id.clone();
    s.upgrade_home(&id);
    let h = &w(&mut s).home_buildings[1];
    assert_eq!(
        (h.upgrade_level, h.benefit_value, h.daily_coins_generated),
        (2.0, 75.0, Some(75.0))
    );
    s.claim_home_benefits(&id);
    assert!(s.log.iter().any(|m| m.contains("once every 24 hours")));
    s.now_ms += 25.0 * 3600.0 * 1000.0;
    let coins = w(&mut s).player.coins;
    s.claim_home_benefits(&id);
    assert_eq!(w(&mut s).player.coins, coins + 150.0);
    let benefits = s.get_total_home_benefits();
    assert_eq!(
        (benefits.crop_growth_bonus, benefits.daily_coin_generation),
        (10.0, 75.0)
    );
    assert_eq!(s.get_available_homes().len(), 8);
    s.remove_home(&id);
    assert_eq!(s.get_owned_homes().len(), 1);
}

#[test]
fn roads_build_upgrade_and_connect() {
    let mut s = game();
    s.build_road(Vector2D { x: 1.0, y: 1.0 }, RoadGrade::Gravel, 1);
    s.now_ms += 1.0;
    s.build_road(Vector2D { x: 2.0, y: 1.0 }, RoadGrade::Gravel, 1);
    s.build_road(Vector2D { x: 2.0, y: 1.0 }, RoadGrade::Gravel, 1); // duplicate cell is refused
    assert_eq!(w(&mut s).roads.len(), 2);
    assert_eq!(w(&mut s).roads[0].connections, 2);
    assert_eq!(w(&mut s).roads[1].connections, 8);
    assert_eq!(w(&mut s).player.coins, 3000.0 - 10.0);
    s.upgrade_road(Vector2D { x: 1.0, y: 1.0 });
    s.upgrade_road(Vector2D { x: 1.0, y: 1.0 });
    let r = &w(&mut s).roads[0];
    assert_eq!(
        (r.grade, r.lanes, r.kind),
        (RoadGrade::Paved, 1, RoadType::Paved)
    );
    assert_eq!(w(&mut s).player.coins, 3000.0 - 10.0 - 20.0 - 100.0);
}

#[test]
fn animals_buy_care_and_collect() {
    let mut s = game();
    s.place_building(building_at("coop_1", 10.0, 10.0));
    s.buy_animal(AnimalKind::Chicken, "coop_1");
    assert_eq!(w(&mut s).player.coins, 2200.0);
    let id = w(&mut s).animals[0].id.clone();
    assert_eq!(w(&mut s).animals[0].name, "Chicken 1");
    w(&mut s).animals[0].hunger = 10.0;
    s.care_for_animal(&id, CareAction::Feed);
    assert_eq!(w(&mut s).animals[0].hunger, 100.0);
    assert_eq!(inv_item(&s, "item_hay_starting").unwrap().quantity, 49.0);
    s.care_for_animal(&id, CareAction::Pet);
    assert_eq!(w(&mut s).animals[0].affection, 10.0);
}

#[test]
fn machines_process_and_collect() {
    let mut s = game();
    let mut jar = building_at("jar", 5.0, 5.0);
    jar.kind = "preserves_jar".into();
    s.place_building(jar);
    set_inventory(
        &mut s,
        vec![Item::new(
            "tomato_1",
            "Tomato",
            ItemType::Crop,
            2.0,
            10.0,
            "tomato",
            Rarity::Common,
        )],
    );
    s.process_item("jar", "tomato_1");
    assert_eq!(inv_item(&s, "tomato_1").unwrap().quantity, 1.0);
    s.advance_time(299.0);
    assert_eq!(
        w(&mut s)
            .buildings
            .last()
            .unwrap()
            .machine_state
            .as_ref()
            .unwrap()
            .is_finished,
        Some(false)
    );
    s.advance_time(1.0);
    assert_eq!(
        w(&mut s)
            .buildings
            .last()
            .unwrap()
            .machine_state
            .as_ref()
            .unwrap()
            .is_finished,
        Some(true)
    );
    s.collect_machine_output("jar");
    let item = w(&mut s).player.inventory.last().unwrap().clone();
    assert_eq!(
        (item.name.as_str(), item.sell_value, item.rarity),
        ("Pickled Tomato", 80.0, Rarity::Uncommon)
    );
    assert_eq!(w(&mut s).buildings.last().unwrap().machine_state, None);
}

#[test]
fn dispatch_round_trips_json_actions() {
    let mut s = GameState {
        now_ms: NOW,
        ..GameState::default()
    };
    let run = |s: &mut GameState, v: Value| s.dispatch(serde_json::from_value(v).unwrap());
    run(&mut s, json!({"type": "createNewGame", "playerName": "J"}));
    assert_eq!(
        run(
            &mut s,
            json!({"type": "removeItem", "itemId": "item_hay_starting", "quantity": 5})
        ),
        json!(true)
    );
    assert_eq!(
        run(&mut s, json!({"type": "removeItem", "itemId": "nope"})),
        json!(false)
    );
    run(&mut s, json!({"type": "sleep", "passedOut": true}));
    assert_eq!(s.world.as_ref().unwrap().player.stamina, 50.0);
    run(
        &mut s,
        json!({"type": "updateSettings", "newSettings": {"musicVolume": 0.1}}),
    );
    assert_eq!(s.settings.music_volume, 0.1);
    assert_eq!(
        s.query(serde_json::from_value(json!({"type": "getCurrentHour"})).unwrap()),
        json!(6.0)
    );
}

#[test]
fn weather_events_trigger_expire_and_damage() {
    let mut s = game();
    s.trigger_weather_event(WeatherType::Drought, 2.0, Vector2D { x: 3.0, y: 3.0 }, 5.0);
    assert_eq!(w(&mut s).current_weather, WeatherType::Drought);
    w(&mut s).farm_plots = vec![plot_at(
        "p",
        3.0,
        3.0,
        Some(crop_at("wheat", 2.0, 3.0, 3.0, 80.0, 90.0)),
    )];
    let ev = w(&mut s).active_weather_events[0].clone();
    s.apply_weather_damage(&ev);
    let c = plot_crop(&s, "p").unwrap();
    assert_eq!((c.water_level, c.health), (50.0, 80.0));
    s.now_ms += 200_000.0;
    s.update_weather_events(0.0);
    assert!(w(&mut s).active_weather_events.is_empty());
    assert_eq!(w(&mut s).current_weather, WeatherType::Normal);
}

#[test]
fn advance_time_grows_crops_waters_with_sprinklers_and_ages_animals() {
    let mut s = game();
    w(&mut s).farm_plots = vec![
        plot_at(
            "near",
            5.0,
            5.0,
            Some(crop_at("wheat", 1.0, 5.0, 5.0, 50.0, 100.0)),
        ),
        plot_at(
            "far",
            9.0,
            9.0,
            Some(crop_at("wheat", 1.0, 9.0, 9.0, 50.0, 100.0)),
        ),
    ];
    let mut sprinkler = building_at("sp", 5.0, 6.0);
    sprinkler.automation_type = Some(AutomationType::SprinklerBasic);
    s.place_building(sprinkler);
    s.advance_time(1440.0);
    let near = plot_crop(&s, "near").unwrap().clone();
    let far = plot_crop(&s, "far").unwrap().clone();
    assert_eq!(near.water_level, 100.0);
    assert_eq!(far.water_level, 40.0);
    assert!((near.stage - 1.1).abs() < 1e-12);
    assert!((near.health - 99.95).abs() < 1e-12);
    assert_eq!(w(&mut s).total_days_played, 1.0);
    assert_eq!(
        w(&mut s).farm_plots[0].extra.get("watered"),
        Some(&json!(true))
    );
}

#[test]
fn nature_step_is_deterministic_for_a_seed() {
    let mut a = game();
    let mut b = game();
    a.rng = Rng::new(7);
    b.rng = Rng::new(7);
    for s in [&mut a, &mut b] {
        w(s).grass_growth.insert("5,5".into(), json!(0.9));
        add_tree(s, "t1");
        s.advance_nature();
    }
    assert_eq!(a.world, b.world);
    assert!(a.world.as_ref().unwrap().grass_growth.len() > 1);
}
