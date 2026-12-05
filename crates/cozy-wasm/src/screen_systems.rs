//! Dispatcher arm `screen`: game logic of the isometric game screen and the dialogue box
//! (movement physics + collision, stamina / clock / hotbar HUD views, footstep surface,
//! typewriter reveal). The hot per-frame calls (`moveTick`, `hud`) read the world that already
//! lives in the core store, so only a handful of numbers cross the boundary.
use cozy_core::dialogue_script as dlg;
use cozy_core::screen_logic::{self as sl, MoveTickInput, MovementBounds};
use cozy_core::types::GameWorld;
use serde_json::{Value, json};

/// A number argument. JSON has no NaN/Infinity, so the shell sends non-finite values as `null`.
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

fn flag(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

fn world_of(world: Option<&GameWorld>) -> Result<&GameWorld, String> {
    world.ok_or_else(|| "no game world".to_string())
}

pub fn dispatch_screen(
    world: Option<&GameWorld>,
    func: &str,
    args: &Value,
) -> Result<Value, String> {
    match func {
        // Per frame: walking input -> velocity -> collision against the live world.
        "moveTick" => {
            let world = world_of(world)?;
            let input: MoveTickInput =
                serde_json::from_value(args.clone()).map_err(|e| format!("bad moveTick: {e}"))?;
            let blocks = sl::movement_blocks_of_world(world);
            let bounds = MovementBounds {
                min_x: 0.0,
                min_y: 0.0,
                max_x: world.map_size.x,
                max_y: world.map_size.y,
            };
            to_json(&sl::move_tick(&input, &blocks, &bounds))
        }
        "footstepSurface" => {
            let surface =
                sl::footstep_surface_of_world(world_of(world)?, num(args, "x")?, num(args, "y")?);
            to_json(&surface)
        }
        // Per render: stamina gauge, clock HUD and hotbar of the live world in one call.
        "hud" => {
            let world = world_of(world)?;
            let player = &world.player;
            let season = serde_json::to_value(world.season)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            Ok(json!({
                "stamina": sl::stamina_gauge_view(player.stamina, player.max_stamina),
                "clock": sl::clock_hud_view(&season, world.day_time, world.total_days_played, player.coins),
                "hotbar": sl::hotbar_layout_of_world(world, num(args, "selected").unwrap_or(0.0)),
            }))
        }
        "hotbarSlotFromKey" => Ok(json!(sl::hotbar_slot_from_key(
            text(args, "code")?,
            args.get("key").and_then(Value::as_str)
        ))),
        "selectHotbarSlot" => Ok(json!(sl::select_hotbar_slot(num(args, "index")?))),
        "hotbarWheelDelta" => Ok(json!(sl::hotbar_wheel_delta(num(args, "deltaY")?))),
        "cycleHotbarSlot" => Ok(json!(sl::cycle_hotbar_slot(
            num(args, "current")?,
            num(args, "delta")?
        ))),
        // Dialogue box typewriter.
        "dialogueExpression" => Ok(json!(dlg::dialogue_expression(
            args.get("value").and_then(Value::as_str)
        ))),
        "dialogueCharsForElapsed" => Ok(json!(dlg::dialogue_chars_for_elapsed(num(
            args,
            "elapsedMs"
        )?))),
        "revealedDialogueText" => Ok(json!(dlg::revealed_dialogue_text(
            text(args, "line")?,
            num(args, "typed")?,
            flag(args, "reducedMotion")
        ))),
        "dialogueOptionLabel" => Ok(json!(dlg::dialogue_option_label(
            num(args, "index")?,
            text(args, "label")?
        ))),
        "dialoguePressResult" => to_json(&dlg::dialogue_press_result(
            num(args, "revealed")?,
            num(args, "lineLength")?,
            flag(args, "hasOptions"),
        )),
        "nextTypedCount" => Ok(json!(dlg::next_typed_count(
            num(args, "current")?,
            num(args, "elapsedCount")?,
            num(args, "lineLength")?
        ))),
        _ => Err(format!("unknown function screen.{func}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_calls_and_missing_world() {
        let r = dispatch_screen(None, "hotbarSlotFromKey", &json!({"code": "Digit3"})).unwrap();
        assert_eq!(r, json!(2));
        let r = dispatch_screen(
            None,
            "dialoguePressResult",
            &json!({"revealed": 4, "lineLength": 30}),
        )
        .unwrap();
        assert_eq!(r, json!({"typed": 30.0, "continue": false}));
        assert!(dispatch_screen(None, "hud", &json!({})).is_err());
        assert!(dispatch_screen(None, "nope", &json!({})).is_err());
    }
}
