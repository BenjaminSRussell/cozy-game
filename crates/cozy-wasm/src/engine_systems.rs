//! Dispatcher arms for the engine-level logic that the TypeScript shell used to run itself:
//! `engine` (GameEngine frame loop / terrain / sprite tables), `wind` (WindSystem), `ui`
//! (shipping summary, recipe filter, lighting tint, indoor test, season helpers).
//! Hot paths (math, iso projection, wind sampling, audio synthesis) are direct wasm-bindgen
//! functions in `lib.rs` so no JSON is marshalled per call.
use cozy_core::game_engine::{
    self, GameEngineConfig, GameEngineCore, distance_sq, get_crop_sprite_for_stage,
};
use cozy_core::lighting_system::{self, LightPlacementWorld, PlacedLightKind};
use cozy_core::rng::Rng;
use cozy_core::seasonal_audio_system::{self as sa, StructureFootprint};
use cozy_core::shipping_summary as ship;
use cozy_core::types::{CraftingRecipe, ShippedTodayEntry, Vector2D, Vector3D};
use cozy_core::wind_system::{NewWindParticle, WindSystem};
use serde_json::{Value, json};

#[derive(Debug)]
pub struct EngineSystems {
    pub rng: Rng,
    pub engine: Option<GameEngineCore>,
    pub wind: WindSystem,
}

impl EngineSystems {
    pub fn new(seed: u32) -> Self {
        EngineSystems {
            // Offset so the engine/wind stream differs from the store stream seeded with the same value.
            rng: Rng::new(seed ^ 0x9e37_79b9),
            engine: None,
            wind: WindSystem::new(),
        }
    }
}

/// A number argument. JSON has no NaN/Infinity, so the shell sends non-finite values as `null`: read back as NaN.
fn num(args: &Value, key: &str) -> Result<f64, String> {
    match args.get(key) {
        Some(Value::Null) => Ok(f64::NAN),
        Some(v) => v
            .as_f64()
            .ok_or_else(|| format!("argument {key} is not a number")),
        None => Err(format!("missing number argument {key}")),
    }
}

fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing string argument {key}"))
}

fn de<T: serde::de::DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(Value::Null))
        .map_err(|e| format!("bad {key}: {e}"))
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

fn pair(v: Option<(f64, f64)>) -> Value {
    match v {
        Some((a, b)) => json!([a, b]),
        None => Value::Null,
    }
}

/// `None` when `module` is not one of the engine-level modules.
pub fn dispatch_engine(
    sys: &mut EngineSystems,
    module: &str,
    func: &str,
    args: &Value,
) -> Option<Result<Value, String>> {
    Some(match module {
        "engine" => engine_call(sys, func, args),
        "wind" => wind_call(sys, func, args),
        "ui" => ui_call(func, args),
        _ => return None,
    })
}

fn engine_call(sys: &mut EngineSystems, func: &str, args: &Value) -> Result<Value, String> {
    if func == "init" {
        let config: Option<GameEngineConfig> = match args.get("config") {
            None | Some(Value::Null) => None,
            Some(c) => {
                // Partial config: missing fields keep their defaults.
                let mut cfg = GameEngineConfig::default();
                if let Some(v) = c.get("targetFPS").and_then(Value::as_f64) {
                    cfg.target_fps = v;
                }
                if let Some(v) = c.get("timeScale").and_then(Value::as_f64) {
                    cfg.time_scale = v;
                }
                if let Some(v) = c.get("enableDebug").and_then(Value::as_bool) {
                    cfg.enable_debug = v;
                }
                if let Some(v) = c.get("enablePhysics").and_then(Value::as_bool) {
                    cfg.enable_physics = v;
                }
                Some(cfg)
            }
        };
        sys.engine = Some(GameEngineCore::new(config, sys.rng.next_f64()));
        return Ok(Value::Null);
    }
    // Stateless tables.
    match func {
        "cropSprite" => {
            return Ok(json!(get_crop_sprite_for_stage(
                text(args, "cropType")?,
                num(args, "stage").unwrap_or(f64::NAN)
            )));
        }
        // Batched lookup for the per-frame crop queue: `items: [{cropType, stage}]` -> sprite ids.
        "cropSprites" => {
            let items = args
                .get("items")
                .and_then(Value::as_array)
                .ok_or("missing array argument items")?;
            let out: Vec<String> = items
                .iter()
                .map(|it| {
                    get_crop_sprite_for_stage(
                        it.get("cropType").and_then(Value::as_str).unwrap_or(""),
                        it.get("stage").and_then(Value::as_f64).unwrap_or(f64::NAN),
                    )
                })
                .collect();
            return to_json(&out);
        }
        "weatherOverlay" => {
            return Ok(match game_engine::weather_overlay(text(args, "kind")?) {
                Some((sprite, opacity, tint)) => {
                    json!({ "spriteId": sprite, "opacity": opacity, "tint": tint })
                }
                None => Value::Null,
            });
        }
        "damSprite" => return Ok(json!(game_engine::dam_sprite(text(args, "type")?))),
        "distanceSq" => {
            let a: Vector2D = de(args, "a")?;
            let b: Vector2D = de(args, "b")?;
            return Ok(json!(distance_sq(a, b)));
        }
        _ => {}
    }
    let e = sys
        .engine
        .as_mut()
        .ok_or("engine not initialised: call engine.init first")?;
    match func {
        "start" => Ok(json!(e.start(num(args, "perfNow")?, num(args, "dateNow")?))),
        "stop" => {
            e.stop();
            Ok(Value::Null)
        }
        "pause" => {
            e.pause(num(args, "dateNow")?);
            Ok(Value::Null)
        }
        "resume" => {
            e.resume(num(args, "dateNow")?);
            Ok(Value::Null)
        }
        "beginFrame" => match e.begin_frame(num(args, "timestamp")?) {
            Some(f) => to_json(&f),
            None => Ok(Value::Null),
        },
        // Run `count` fixed steps; one StepOutput (or null when there is no world) per step.
        "fixedUpdates" => {
            let count = num(args, "count")? as usize;
            let step = num(args, "step")?;
            let has_world = args
                .get("hasWorld")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let outs: Vec<Option<_>> = (0..count)
                .map(|_| e.fixed_update(step, has_world))
                .collect();
            to_json(&outs)
        }
        "endFrame" => to_json(&e.end_frame(num(args, "timestamp")?)),
        "setCameraTarget" => {
            let target: Vector3D = de(args, "target")?;
            e.set_camera_target(target, num(args, "lerpSpeed").unwrap_or(0.1));
            Ok(Value::Null)
        }
        "updateCamera" => Ok(pair(e.update_camera(num(args, "x")?, num(args, "y")?))),
        "getGameTime" => Ok(json!(e.get_game_time())),
        "getStats" => to_json(&e.get_stats()),
        "setRenderedObjects" => {
            e.stats.rendered_objects = num(args, "count")?;
            Ok(Value::Null)
        }
        "regenerateTerrain" => {
            let seed = sys.rng.next_f64();
            e.regenerate_terrain(seed);
            Ok(Value::Null)
        }
        "terrainTiles" => to_json(&game_engine::terrain_tiles(
            e.terrain_seed,
            num(args, "mapW")?,
            num(args, "mapH")?,
        )),
        _ => Err(format!("unknown function engine.{func}")),
    }
}

fn wind_call(sys: &mut EngineSystems, func: &str, args: &Value) -> Result<Value, String> {
    let w = &mut sys.wind;
    match func {
        "enable" => w.enable(),
        "disable" => w.disable(),
        "stop" => w.stop(),
        "update" => {
            let rng = &mut sys.rng;
            w.update(num(args, "dt")?, &mut || rng.next_f64());
        }
        "addParticle" => {
            let p: NewWindParticle = serde_json::from_value(args.clone())
                .map_err(|e| format!("bad wind particle: {e}"))?;
            w.add_particle(p);
        }
        "getParticles" => return to_json(&w.get_particles()),
        "getWindAt" => return to_json(&w.get_wind_at(num(args, "x")?, num(args, "y")?)),
        _ => return Err(format!("unknown function wind.{func}")),
    }
    Ok(Value::Null)
}

fn footprint_pair(v: Option<&Value>) -> Option<(f64, f64)> {
    let v = v?;
    Some((v.get("x")?.as_f64()?, v.get("y")?.as_f64()?))
}

fn ui_call(func: &str, args: &Value) -> Result<Value, String> {
    match func {
        // ---- lighting tint and placed lights
        "ambientColor" => to_json(&lighting_system::get_ambient_color(num(args, "minutes")?)),
        "placedLightSources" => {
            let world: Option<LightPlacementWorld> = match args.get("world") {
                None | Some(Value::Null) => None,
                Some(w) => {
                    Some(serde_json::from_value(w.clone()).map_err(|e| format!("bad world: {e}"))?)
                }
            };
            to_json(&lighting_system::placed_light_sources(world.as_ref()))
        }
        "placedLightRadius" => {
            let kind: PlacedLightKind = de(args, "kind")?;
            Ok(json!(lighting_system::placed_light_radius(kind)))
        }
        // ---- seasonal audio classification
        "canonicalSeason" => Ok(json!(sa::canonical_season(text(args, "season")?).as_str())),
        "isCricketHour" => Ok(json!(sa::is_cricket_hour(num(args, "hour")?))),
        "isRainyWeather" => Ok(json!(sa::is_rainy_weather(text(args, "weather")?))),
        "isPlayerIndoors" => {
            let px = footprint_pair(args.get("position")).ok_or("bad position")?;
            let buildings: Option<Vec<StructureFootprint>> = match args.get("buildings") {
                None | Some(Value::Null) => None,
                Some(Value::Array(items)) => Some(
                    items
                        .iter()
                        .map(|b| {
                            Ok(StructureFootprint {
                                position: footprint_pair(b.get("position"))
                                    .ok_or("building without position")?,
                                dimensions: footprint_pair(b.get("dimensions")),
                                size: footprint_pair(b.get("size")),
                            })
                        })
                        .collect::<Result<_, String>>()?,
                ),
                _ => return Err("buildings must be an array".into()),
            };
            Ok(json!(sa::is_player_indoors(px, buildings.as_deref())))
        }
        // ---- shipping summary
        "normalizeDayTime" => Ok(json!(ship::normalize_day_time(num(args, "dayTime")?))),
        "isEndOfDay" => Ok(json!(ship::is_end_of_day(num(args, "dayTime")?))),
        "minutesUntilNextSunrise" => Ok(json!(ship::minutes_until_next_sunrise(num(
            args, "dayTime"
        )?))),
        "shipmentGoldTotal" => {
            let rows: Vec<ShippedTodayEntry> = de(args, "rows").unwrap_or_default();
            Ok(json!(ship::shipment_gold_total(&rows)))
        }
        "formatShipmentGold" => Ok(json!(ship::format_shipment_gold(num(args, "gold")?))),
        "shippingSummaryView" => {
            let rows: Vec<ShippedTodayEntry> = de(args, "rows").unwrap_or_default();
            to_json(&ship::shipping_summary_view(&rows))
        }
        "shippingTotalLabel" => {
            let rows: Vec<ShippedTodayEntry> = de(args, "rows").unwrap_or_default();
            Ok(json!(ship::shipping_total_label(&rows)))
        }
        "nextRollingTotal" => Ok(json!(ship::next_rolling_total(
            num(args, "current")?,
            num(args, "target")?,
            args.get("reducedMotion")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        ))),
        // ---- crafting menu
        "filterCraftingRecipesByLevel" => {
            let recipes: Vec<CraftingRecipe> = de(args, "recipes")?;
            let level = args.get("playerLevel").and_then(Value::as_f64);
            to_json(
                &cozy_core::crafting_recipe_filter::filter_crafting_recipes_by_level(
                    &recipes, level,
                ),
            )
        }
        "recipesAvailableLabel" => Ok(json!(
            cozy_core::crafting_recipe_filter::recipes_available_label(num(args, "count")? as usize)
        )),
        _ => Err(format!("unknown function ui.{func}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_requires_init_and_runs_frames() {
        let mut s = EngineSystems::new(1);
        let e = dispatch_engine(
            &mut s,
            "engine",
            "start",
            &json!({"perfNow": 0, "dateNow": 0}),
        );
        assert!(e.unwrap().unwrap_err().contains("init"));
        dispatch_engine(&mut s, "engine", "init", &json!({}))
            .unwrap()
            .unwrap();
        dispatch_engine(
            &mut s,
            "engine",
            "start",
            &json!({"perfNow": 1000, "dateNow": 0}),
        )
        .unwrap()
        .unwrap();
        let f = dispatch_engine(&mut s, "engine", "beginFrame", &json!({"timestamp": 1100}))
            .unwrap()
            .unwrap();
        assert_eq!(f["steps"], json!(6));
        let outs = dispatch_engine(
            &mut s,
            "engine",
            "fixedUpdates",
            &json!({"count": 2, "step": 1.0 / 60.0, "hasWorld": true}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(outs.as_array().unwrap().len(), 2);
        assert!(outs[0]["gameMinutes"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn wind_and_ui_helpers() {
        let mut s = EngineSystems::new(2);
        dispatch_engine(&mut s, "wind", "update", &json!({"dt": 1.0}))
            .unwrap()
            .unwrap();
        let w = dispatch_engine(&mut s, "wind", "getWindAt", &json!({"x": 1, "y": 2}))
            .unwrap()
            .unwrap();
        assert!(w["strength"].as_f64().unwrap() >= 0.0);
        let r = dispatch_engine(&mut s, "ui", "recipesAvailableLabel", &json!({"count": 3}))
            .unwrap()
            .unwrap();
        assert_eq!(r, json!("3 recipes available"));
        let r = dispatch_engine(
            &mut s,
            "ui",
            "isPlayerIndoors",
            &json!({"position": {"x": 1.2, "y": 1.2},
                "buildings": [{"position": {"x": 1, "y": 1}, "dimensions": {"x": 2, "y": 1}}]}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(r, json!(true));
        assert!(dispatch_engine(&mut s, "nope", "x", &Value::Null).is_none());
    }
}
