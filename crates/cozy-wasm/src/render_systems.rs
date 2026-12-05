//! Dispatcher arms for the ported rendering-system logic (`cozy_core::render_*`, `engine_particle`).
//! Each module is created with `init` (constructor arguments in `args`), after which every other function
//! name equals the TS method name and is forwarded to the module's `call(func, args, rng)`.
//! Modules: renderCrop, renderBuilding, renderMining, renderTerrain, renderLayer, renderDecoration,
//! renderParticle, engineParticle. Random draws come from the shared `rng` (seeded by the `Game` seed).
use cozy_core::engine_particle::{AdvancedParticleSystem, PartialConfig};
use cozy_core::render_building::BuildingSystem;
use cozy_core::render_crop::CropSystem;
use cozy_core::render_decoration::DecorationSystem;
use cozy_core::render_layer::LayerSystem;
use cozy_core::render_mining::MiningSystem;
use cozy_core::render_particle::ParticleSystem;
use cozy_core::render_terrain::{TerrainConfig, TerrainSystem};
use cozy_core::rng::Rng;
use serde_json::Value;

#[derive(Debug)]
pub struct RenderSystems {
    pub rng: Rng,
    pub crop: Option<CropSystem>,
    pub building: Option<BuildingSystem>,
    pub mining: Option<MiningSystem>,
    pub terrain: Option<TerrainSystem>,
    pub layer: Option<LayerSystem>,
    pub decoration: Option<DecorationSystem>,
    pub particle: Option<ParticleSystem>,
    pub engine_particle: Option<AdvancedParticleSystem>,
}

impl RenderSystems {
    pub fn new(seed: u32) -> Self {
        RenderSystems {
            rng: Rng::new(seed),
            crop: None,
            building: None,
            mining: None,
            terrain: None,
            layer: None,
            decoration: None,
            particle: None,
            engine_particle: None,
        }
    }
}

fn need<'a, T>(slot: &'a mut Option<T>, module: &str) -> Result<&'a mut T, String> {
    slot.as_mut()
        .ok_or_else(|| format!("{module} not initialised: call {module}.init first"))
}

/// `None` when `module` is not one of the rendering-system modules.
pub fn dispatch_render(
    sys: &mut RenderSystems,
    module: &str,
    func: &str,
    args: &Value,
) -> Option<Result<Value, String>> {
    let rng = &mut sys.rng;
    let r = match (module, func) {
        ("renderCrop", "init") => {
            sys.crop = Some(CropSystem::new(args["nowMs"].as_f64().unwrap_or(0.0)));
            Ok(Value::Null)
        }
        ("renderCrop", _) => need(&mut sys.crop, module).and_then(|m| m.call(func, args, rng)),
        ("renderBuilding", "init") => {
            sys.building = Some(BuildingSystem::new());
            Ok(Value::Null)
        }
        ("renderBuilding", _) => {
            need(&mut sys.building, module).and_then(|m| m.call(func, args, rng))
        }
        ("renderMining", "init") => {
            sys.mining = Some(MiningSystem::new(rng));
            Ok(Value::Null)
        }
        ("renderMining", _) => need(&mut sys.mining, module).and_then(|m| m.call(func, args, rng)),
        ("renderTerrain", "init") => {
            serde_json::from_value::<TerrainConfig>(args["config"].clone())
                .map_err(|e| format!("bad terrain config: {e}"))
                .map(|c| {
                    sys.terrain = Some(TerrainSystem::new(c, rng));
                    Value::Null
                })
        }
        ("renderTerrain", _) => {
            need(&mut sys.terrain, module).and_then(|m| m.call(func, args, rng))
        }
        ("renderLayer", "init") => {
            sys.layer = Some(LayerSystem::new());
            Ok(Value::Null)
        }
        ("renderLayer", _) => need(&mut sys.layer, module).and_then(|m| m.call(func, args, rng)),
        ("renderDecoration", "init") => {
            sys.decoration = Some(DecorationSystem::new(rng));
            Ok(Value::Null)
        }
        ("renderDecoration", _) => {
            need(&mut sys.decoration, module).and_then(|m| m.call(func, args, rng))
        }
        ("renderParticle", "init") => {
            sys.particle = Some(ParticleSystem::new());
            Ok(Value::Null)
        }
        ("renderParticle", _) => {
            need(&mut sys.particle, module).and_then(|m| m.call(func, args, rng))
        }
        ("engineParticle", "init") => {
            let cfg: PartialConfig = if args["config"].is_null() {
                PartialConfig::default()
            } else {
                match serde_json::from_value(args["config"].clone()) {
                    Ok(c) => c,
                    Err(e) => return Some(Err(format!("bad particle config: {e}"))),
                }
            };
            sys.engine_particle = Some(AdvancedParticleSystem::new(
                args["width"].as_f64().unwrap_or(800.0),
                args["height"].as_f64().unwrap_or(600.0),
                &cfg,
            ));
            Ok(Value::Null)
        }
        ("engineParticle", _) => {
            need(&mut sys.engine_particle, module).and_then(|m| m.call(func, args, rng))
        }
        _ => return None,
    };
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn crop_roundtrip_and_errors() {
        let mut s = RenderSystems::new(1);
        let e = dispatch_render(&mut s, "renderCrop", "plantCrop", &json!({})).unwrap();
        assert!(e.unwrap_err().contains("init"));
        dispatch_render(&mut s, "renderCrop", "init", &json!({"nowMs": 5}))
            .unwrap()
            .unwrap();
        let ok = dispatch_render(
            &mut s,
            "renderCrop",
            "plantCrop",
            &json!({"x": 1, "y": 2, "cropType": "wheat"}),
        );
        assert_eq!(ok.unwrap().unwrap(), json!(true));
        assert!(dispatch_render(&mut s, "nope", "x", &Value::Null).is_none());
    }

    #[test]
    fn mining_layer_building_init() {
        let mut s = RenderSystems::new(3);
        for m in [
            "renderMining",
            "renderBuilding",
            "renderLayer",
            "renderDecoration",
            "renderParticle",
            "engineParticle",
        ] {
            dispatch_render(&mut s, m, "init", &json!({}))
                .unwrap()
                .unwrap();
        }
        let n = dispatch_render(&mut s, "renderMining", "getSurfaceOres", &json!([]))
            .unwrap()
            .unwrap();
        assert!(n.is_array());
    }
}
