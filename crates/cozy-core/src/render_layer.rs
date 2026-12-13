//! Port of the logic of `src/rendering/LayerSystem.ts` (layer + object state, ordering, culling, stats).
//!
//! `new LayerSystem(pipeline, camera)` == [`LayerSystem::new`]`()`: the `RenderPipeline` is unused by the TS logic
//! and the `CameraSystem` is passed per call as plain data (`&CameraSystem`; in `call()` as a `camera` object
//! `{position, zoom, rotation?, viewport}`). Canvas code (`render`, `renderLayer`, `applyLayerEffects`,
//! `applyBuiltinEffect`, `renderBatched`, `renderIndividual`, `renderTextureBatch`, `renderObject`) stays in TS;
//! [`LayerSystem::render_plan`] reproduces its state updates and per-object screen math for the TS drawer.
//! `LayerEffect.apply` / `LayerConfig.updateCallback` are JS closures and stay in TS (so `update` is a no-op here).
use crate::camera_system::{CameraSystem, CullObject, Vec2};
use crate::math::{js_max, js_min};
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Insertion-ordered string-keyed map (JS `Map` semantics: re-`set` keeps the original position).
#[derive(Debug, Clone)]
pub struct OrdMap<V> {
    entries: Vec<(String, V)>,
    index: HashMap<String, usize>,
}

impl<V> Default for OrdMap<V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<V> OrdMap<V> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn contains(&self, k: &str) -> bool {
        self.index.contains_key(k)
    }
    pub fn get(&self, k: &str) -> Option<&V> {
        self.index.get(k).map(|i| &self.entries[*i].1)
    }
    pub fn get_mut(&mut self, k: &str) -> Option<&mut V> {
        let i = *self.index.get(k)?;
        Some(&mut self.entries[i].1)
    }
    pub fn set(&mut self, k: String, v: V) {
        if let Some(i) = self.index.get(&k) {
            self.entries[*i].1 = v;
        } else {
            self.index.insert(k.clone(), self.entries.len());
            self.entries.push((k, v));
        }
    }
    pub fn remove(&mut self, k: &str) -> Option<V> {
        let i = self.index.remove(k)?;
        let (_, v) = self.entries.remove(i);
        for (j, (key, _)) in self.entries.iter().enumerate().skip(i) {
            self.index.insert(key.clone(), j);
        }
        Some(v)
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }
    pub fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().map(|(_, v)| v)
    }
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.entries.iter_mut().map(|(_, v)| v)
    }
}

/// `RenderObject` from `RenderPipeline.ts`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderObject {
    pub id: String,
    pub layer_id: String,
    pub position: Vec2,
    pub size: Vec2,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<Vec2>,
    pub texture_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
}

impl RenderObject {
    fn cull(&self) -> CullObject {
        CullObject {
            position: self.position,
            size: self.size,
            scale: self.scale,
            visible: self.visible,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerEffect {
    pub id: String,
    #[serde(rename = "type")]
    pub effect_type: String,
    pub enabled: bool,
    #[serde(default)]
    pub parameters: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerConfig {
    pub id: String,
    pub name: String,
    pub z_index: f64,
    pub visible: bool,
    pub parallax_factor: Vec2,
    pub opacity: f64,
    pub blend_mode: String,
    pub effects: Vec<LayerEffect>,
    pub culling_enabled: bool,
    pub batching_enabled: bool,
    pub render_order: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerStats {
    pub object_count: usize,
    pub visible_object_count: usize,
    pub culled_object_count: usize,
    pub render_time: f64,
    pub effect_count: usize,
    pub memory_usage: f64,
}

#[derive(Debug, Clone)]
pub struct Layer {
    pub config: LayerConfig,
    pub objects: OrdMap<RenderObject>,
    pub dirty: bool,
    pub last_render_time: f64,
    pub stats: LayerStats,
}

impl Layer {
    /// `new Layer(config)`.
    pub fn new(config: LayerConfig) -> Self {
        let stats = LayerStats {
            object_count: 0,
            visible_object_count: 0,
            culled_object_count: 0,
            render_time: 0.0,
            effect_count: config.effects.len(),
            memory_usage: 0.0,
        };
        Self {
            config,
            objects: OrdMap::new(),
            dirty: true,
            last_render_time: 0.0,
            stats,
        }
    }

    pub fn add_object(&mut self, object: RenderObject) {
        self.objects.set(object.id.clone(), object);
        self.dirty = true;
        self.stats.object_count = self.objects.len();
    }

    pub fn remove_object(&mut self, object_id: &str) -> bool {
        let removed = self.objects.remove(object_id).is_some();
        if removed {
            self.dirty = true;
            self.stats.object_count = self.objects.len();
        }
        removed
    }

    pub fn get_object(&self, object_id: &str) -> Option<&RenderObject> {
        self.objects.get(object_id)
    }

    /// `Object.assign(object, updates)` with JSON `updates` (a `null` value clears an optional field).
    pub fn update_object(&mut self, object_id: &str, updates: &Value) -> Result<(), String> {
        let Some(obj) = self.objects.get_mut(object_id) else {
            return Ok(());
        };
        let mut cur = serde_json::to_value(&*obj).map_err(|e| e.to_string())?;
        if let (Some(c), Some(u)) = (cur.as_object_mut(), updates.as_object()) {
            for (k, v) in u {
                if v.is_null() {
                    c.remove(k);
                } else {
                    c.insert(k.clone(), v.clone());
                }
            }
        }
        *obj = serde_json::from_value(cur).map_err(|e| e.to_string())?;
        self.dirty = true;
        Ok(())
    }

    pub fn clear_objects(&mut self) {
        self.objects.clear();
        self.dirty = true;
        self.stats.object_count = 0;
    }

    pub fn get_visible_objects(&self, camera: &CameraSystem) -> Vec<&RenderObject> {
        self.objects
            .values()
            .filter(|o| o.visible != Some(false))
            .filter(|o| !self.config.culling_enabled || camera.is_visible(&o.cull(), 0.0))
            .collect()
    }

    pub fn add_effect(&mut self, effect: LayerEffect) {
        self.config.effects.push(effect);
        self.stats.effect_count = self.config.effects.len();
        self.dirty = true;
    }

    pub fn remove_effect(&mut self, effect_id: &str) -> bool {
        if let Some(i) = self.config.effects.iter().position(|e| e.id == effect_id) {
            self.config.effects.remove(i);
            self.stats.effect_count = self.config.effects.len();
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn get_effect(&self, effect_id: &str) -> Option<&LayerEffect> {
        self.config.effects.iter().find(|e| e.id == effect_id)
    }

    /// JSON snapshot: `{config, objects:[...], dirty, lastRenderTime, stats}`.
    pub fn to_json(&self) -> Value {
        json!({
            "config": self.config,
            "objects": self.objects.values().collect::<Vec<_>>(),
            "dirty": self.dirty,
            "lastRenderTime": self.last_render_time,
            "stats": self.stats,
        })
    }
}

/// One object ready to draw (screen-space).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedObject {
    pub id: String,
    pub texture_id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedBatch {
    /// `None` for the single unbatched list.
    pub texture_id: Option<String>,
    pub objects: Vec<PlannedObject>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerPlan {
    pub layer_id: String,
    pub parallax_offset: Vec2,
    pub batched: bool,
    pub batches: Vec<PlannedBatch>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStats {
    pub total_layers: usize,
    pub visible_layers: usize,
    pub total_objects: usize,
    pub total_render_time: f64,
    pub memory_usage: f64,
}

#[derive(Debug, Clone)]
pub struct LayerSystem {
    pub layers: OrdMap<Layer>,
    pub render_order: Vec<String>,
}

impl Default for LayerSystem {
    fn default() -> Self {
        Self::new()
    }
}

const MAX_LAYERS: usize = 10;

fn default_layer(
    id: &str,
    name: &str,
    z: f64,
    parallax: f64,
    blend: &str,
    culling: bool,
    batching: bool,
) -> LayerConfig {
    LayerConfig {
        id: id.into(),
        name: name.into(),
        z_index: z,
        visible: true,
        parallax_factor: Vec2::new(parallax, parallax),
        opacity: 1.0,
        blend_mode: blend.into(),
        effects: vec![],
        culling_enabled: culling,
        batching_enabled: batching,
        render_order: "back-to-front".into(),
    }
}

impl LayerSystem {
    /// `new LayerSystem(pipeline, camera)` (pipeline/camera are not stored; see module docs). Creates the 8 default layers.
    pub fn new() -> Self {
        let mut s = Self {
            layers: OrdMap::new(),
            render_order: Vec::new(),
        };
        let defaults = [
            default_layer(
                "background",
                "Background",
                0.0,
                0.2,
                "source-over",
                false,
                true,
            ),
            default_layer(
                "far_background",
                "Far Background",
                50.0,
                0.5,
                "source-over",
                false,
                true,
            ),
            default_layer("terrain", "Terrain", 100.0, 1.0, "source-over", true, true),
            default_layer(
                "buildings",
                "Buildings",
                200.0,
                1.0,
                "source-over",
                true,
                true,
            ),
            default_layer("objects", "Objects", 300.0, 1.0, "source-over", true, true),
            default_layer(
                "characters",
                "Characters",
                400.0,
                1.0,
                "source-over",
                true,
                true,
            ),
            default_layer("effects", "Effects", 500.0, 1.0, "screen", true, false),
            default_layer("ui", "UI", 1000.0, 0.0, "source-over", false, true),
        ];
        for c in defaults {
            s.create_layer(c).expect("default layers fit under the cap");
        }
        s
    }

    pub fn create_layer(&mut self, config: LayerConfig) -> Result<&mut Layer, String> {
        let id = config.id.clone();
        if self.layers.contains(&id) {
            let l = self.layers.get_mut(&id).expect("exists");
            l.stats.effect_count = config.effects.len();
            l.config = config;
            l.dirty = true;
            self.update_render_order();
            return Ok(self.layers.get_mut(&id).expect("exists"));
        }
        if self.layers.len() >= MAX_LAYERS {
            return Err(format!(
                "Layer index {} exceeds max ({MAX_LAYERS})",
                self.layers.len()
            ));
        }
        self.layers.set(id.clone(), Layer::new(config));
        self.update_render_order();
        Ok(self.layers.get_mut(&id).expect("just inserted"))
    }

    pub fn remove_layer(&mut self, layer_id: &str) -> bool {
        let removed = self.layers.remove(layer_id).is_some();
        if removed {
            self.update_render_order();
        }
        removed
    }

    pub fn get_layer(&self, layer_id: &str) -> Option<&Layer> {
        self.layers.get(layer_id)
    }

    pub fn get_layer_mut(&mut self, layer_id: &str) -> Option<&mut Layer> {
        self.layers.get_mut(layer_id)
    }

    pub fn get_all_layers(&self) -> Vec<&Layer> {
        self.layers.values().collect()
    }

    pub fn get_visible_layers(&self) -> Vec<&Layer> {
        self.render_order
            .iter()
            .filter_map(|id| self.layers.get(id))
            .filter(|l| l.config.visible)
            .collect()
    }

    pub fn update_render_order(&mut self) {
        let mut v: Vec<(&String, f64)> = self
            .layers
            .iter()
            .map(|(k, l)| (k, l.config.z_index))
            .collect();
        v.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        self.render_order = v.into_iter().map(|(k, _)| k.clone()).collect();
    }

    pub fn add_object_to_layer(&mut self, object: RenderObject, layer_id: &str) -> bool {
        if let Some(l) = self.layers.get_mut(layer_id) {
            l.add_object(object);
            true
        } else {
            false
        }
    }

    pub fn remove_object_from_layer(&mut self, object_id: &str, layer_id: Option<&str>) -> bool {
        match layer_id {
            Some(id) if !id.is_empty() => self
                .layers
                .get_mut(id)
                .is_some_and(|l| l.remove_object(object_id)),
            _ => self.layers.values_mut().any(|l| l.remove_object(object_id)),
        }
    }

    pub fn move_object_to_layer(&mut self, object_id: &str, from: &str, to: &str) -> bool {
        if !self.layers.contains(from) || !self.layers.contains(to) {
            return false;
        }
        let Some(obj) = self
            .layers
            .get(from)
            .and_then(|l| l.get_object(object_id))
            .cloned()
        else {
            return false;
        };
        self.layers
            .get_mut(from)
            .expect("checked")
            .remove_object(object_id);
        self.layers.get_mut(to).expect("checked").add_object(obj);
        true
    }

    pub fn set_layer_visibility(&mut self, layer_id: &str, visible: bool) {
        if let Some(l) = self.layers.get_mut(layer_id) {
            l.config.visible = visible;
            l.dirty = true;
        }
    }

    pub fn set_layer_opacity(&mut self, layer_id: &str, opacity: f64) {
        if let Some(l) = self.layers.get_mut(layer_id) {
            l.config.opacity = js_max(0.0, js_min(1.0, opacity));
            l.dirty = true;
        }
    }

    pub fn set_layer_parallax(&mut self, layer_id: &str, factor: Vec2) {
        if let Some(l) = self.layers.get_mut(layer_id) {
            l.config.parallax_factor = factor;
            l.dirty = true;
        }
    }

    pub fn add_layer_effect(&mut self, layer_id: &str, effect: LayerEffect) -> bool {
        if let Some(l) = self.layers.get_mut(layer_id) {
            l.add_effect(effect);
            true
        } else {
            false
        }
    }

    pub fn remove_layer_effect(&mut self, layer_id: &str, effect_id: &str) -> bool {
        self.layers
            .get_mut(layer_id)
            .is_some_and(|l| l.remove_effect(effect_id))
    }

    /// `update(deltaTime)`: only invokes per-layer JS `updateCallback`s, which stay in TS. No state here.
    pub fn update(&mut self, _delta_time: f64) {}

    /// State part of `render`/`renderLayer`: for every visible layer in z order, culls, updates
    /// `visibleObjectCount`/`culledObjectCount`, and returns the parallax offset plus screen-space batches.
    /// The caller draws them and then reports timing via [`LayerSystem::record_render_time`].
    pub fn render_plan(&mut self, camera: &CameraSystem) -> Vec<LayerPlan> {
        let ids: Vec<String> = self
            .get_visible_layers()
            .iter()
            .map(|l| l.config.id.clone())
            .collect();
        let mut plans = Vec::new();
        for id in ids {
            let layer = self.layers.get_mut(&id).expect("visible layer exists");
            let (visible, planned_objs, parallax) = {
                let vis = layer.get_visible_objects(camera);
                let pf = layer.config.parallax_factor;
                let parallax = Vec2::new(
                    camera.position.x * (1.0 - pf.x),
                    camera.position.y * (1.0 - pf.y),
                );
                let objs: Vec<PlannedObject> = vis
                    .iter()
                    .map(|o| plan_object(camera, o, parallax))
                    .collect();
                (vis.len(), objs, parallax)
            };
            layer.stats.visible_object_count = visible;
            layer.stats.culled_object_count = layer.stats.object_count.saturating_sub(visible);
            let batched = layer.config.batching_enabled;
            let batches = if batched {
                let mut b: Vec<PlannedBatch> = Vec::new();
                for o in planned_objs {
                    if let Some(x) = b
                        .iter_mut()
                        .find(|x| x.texture_id.as_deref() == Some(&o.texture_id))
                    {
                        x.objects.push(o);
                    } else {
                        b.push(PlannedBatch {
                            texture_id: Some(o.texture_id.clone()),
                            objects: vec![o],
                        });
                    }
                }
                b
            } else {
                vec![PlannedBatch {
                    texture_id: None,
                    objects: planned_objs,
                }]
            };
            plans.push(LayerPlan {
                layer_id: id,
                parallax_offset: parallax,
                batched,
                batches,
            });
        }
        plans
    }

    /// Stores the measured draw time (`performance.now()` delta) of a layer.
    pub fn record_render_time(&mut self, layer_id: &str, ms: f64) {
        if let Some(l) = self.layers.get_mut(layer_id) {
            l.last_render_time = ms;
            l.stats.render_time = ms;
        }
    }

    pub fn get_layer_stats(&self) -> Value {
        let mut m = serde_json::Map::new();
        for (id, l) in self.layers.iter() {
            m.insert(id.clone(), json!(l.stats));
        }
        Value::Object(m)
    }

    pub fn get_system_stats(&self) -> SystemStats {
        SystemStats {
            total_layers: self.layers.len(),
            visible_layers: self.layers.values().filter(|l| l.config.visible).count(),
            total_objects: self.layers.values().map(|l| l.stats.object_count).sum(),
            total_render_time: self.layers.values().map(|l| l.last_render_time).sum(),
            memory_usage: self.layers.values().map(|l| l.stats.memory_usage).sum(),
        }
    }

    pub fn clear_all_layers(&mut self) {
        for l in self.layers.values_mut() {
            l.clear_objects();
        }
    }

    pub fn dispose(&mut self) {
        self.clear_all_layers();
        self.layers.clear();
        self.render_order.clear();
    }

    /// JSON dispatch by TS method name (args keyed by TS parameter names). `camera` args are
    /// `{position:{x,y}, zoom, rotation?, viewport:{x,y}}`. Layer methods are prefixed `layer.` and take `layerId`.
    /// System: `createLayer{config}`, `removeLayer{layerId}`, `getLayer{layerId}`, `getAllLayers`, `getVisibleLayers`,
    /// `updateRenderOrder`, `addObjectToLayer{object,layerId}`, `removeObjectFromLayer{objectId,layerId?}`,
    /// `moveObjectToLayer{objectId,fromLayerId,toLayerId}`, `setLayerVisibility{layerId,visible}`,
    /// `setLayerOpacity{layerId,opacity}`, `setLayerParallax{layerId,factor}`, `addLayerEffect{layerId,effect}`,
    /// `removeLayerEffect{layerId,effectId}`, `update{deltaTime}`, `renderPlan{camera}`,
    /// `recordRenderTime{layerId,ms}`, `getLayerStats`, `getSystemStats`, `clearAllLayers`, `dispose`.
    /// Layer: `layer.addObject{layerId,object}`, `layer.removeObject{layerId,objectId}`, `layer.getObject`,
    /// `layer.updateObject{layerId,objectId,updates}`, `layer.clearObjects`, `layer.getVisibleObjects{layerId,camera}`,
    /// `layer.addEffect{layerId,effect}`, `layer.removeEffect{layerId,effectId}`, `layer.getEffect{layerId,effectId}`.
    pub fn call(&mut self, func: &str, args: &Value, _rng: &mut Rng) -> Result<Value, String> {
        let s = |k: &str| {
            args[k]
                .as_str()
                .ok_or_else(|| format!("missing string '{k}'"))
        };
        let lid = || s("layerId");
        match func {
            "createLayer" => Ok(self.create_layer(args_de(args, "config")?)?.to_json()),
            "removeLayer" => Ok(json!(self.remove_layer(lid()?))),
            "getLayer" => Ok(self.get_layer(lid()?).map_or(Value::Null, Layer::to_json)),
            "getAllLayers" => Ok(Value::Array(
                self.get_all_layers().iter().map(|l| l.to_json()).collect(),
            )),
            "getVisibleLayers" => Ok(Value::Array(
                self.get_visible_layers()
                    .iter()
                    .map(|l| l.to_json())
                    .collect(),
            )),
            "updateRenderOrder" => {
                self.update_render_order();
                Ok(Value::Null)
            }
            "addObjectToLayer" => Ok(json!(
                self.add_object_to_layer(args_de(args, "object")?, lid()?)
            )),
            "removeObjectFromLayer" => Ok(json!(
                self.remove_object_from_layer(s("objectId")?, args["layerId"].as_str())
            )),
            "moveObjectToLayer" => Ok(json!(self.move_object_to_layer(
                s("objectId")?,
                s("fromLayerId")?,
                s("toLayerId")?
            ))),
            "setLayerVisibility" => {
                let v = args["visible"].as_bool().ok_or("missing 'visible'")?;
                self.set_layer_visibility(lid()?, v);
                Ok(Value::Null)
            }
            "setLayerOpacity" => {
                let v = args["opacity"].as_f64().ok_or("missing 'opacity'")?;
                self.set_layer_opacity(lid()?, v);
                Ok(Value::Null)
            }
            "setLayerParallax" => {
                self.set_layer_parallax(lid()?, args_de(args, "factor")?);
                Ok(Value::Null)
            }
            "addLayerEffect" => Ok(json!(
                self.add_layer_effect(lid()?, args_de(args, "effect")?)
            )),
            "removeLayerEffect" => Ok(json!(self.remove_layer_effect(lid()?, s("effectId")?))),
            "update" => {
                self.update(args["deltaTime"].as_f64().unwrap_or(0.0));
                Ok(Value::Null)
            }
            "renderPlan" => {
                let cam = camera_from_json(&args["camera"])?;
                serde_json::to_value(self.render_plan(&cam)).map_err(|e| e.to_string())
            }
            "recordRenderTime" => {
                let ms = args["ms"].as_f64().ok_or("missing 'ms'")?;
                self.record_render_time(lid()?, ms);
                Ok(Value::Null)
            }
            "getLayerStats" => Ok(self.get_layer_stats()),
            "getSystemStats" => {
                serde_json::to_value(self.get_system_stats()).map_err(|e| e.to_string())
            }
            "clearAllLayers" => {
                self.clear_all_layers();
                Ok(Value::Null)
            }
            "dispose" => {
                self.dispose();
                Ok(Value::Null)
            }
            f if f.starts_with("layer.") => {
                let id = lid()?.to_string();
                let Some(l) = self.layers.get_mut(&id) else {
                    return Err(format!("no layer '{id}'"));
                };
                match &f["layer.".len()..] {
                    "addObject" => {
                        l.add_object(args_de(args, "object")?);
                        Ok(Value::Null)
                    }
                    "removeObject" => Ok(json!(l.remove_object(s("objectId")?))),
                    "getObject" => Ok(l
                        .get_object(s("objectId")?)
                        .map_or(Value::Null, |o| json!(o))),
                    "updateObject" => {
                        l.update_object(s("objectId")?, &args["updates"])?;
                        Ok(Value::Null)
                    }
                    "clearObjects" => {
                        l.clear_objects();
                        Ok(Value::Null)
                    }
                    "getVisibleObjects" => {
                        let cam = camera_from_json(&args["camera"])?;
                        Ok(json!(l.get_visible_objects(&cam)))
                    }
                    "addEffect" => {
                        l.add_effect(args_de(args, "effect")?);
                        Ok(Value::Null)
                    }
                    "removeEffect" => Ok(json!(l.remove_effect(s("effectId")?))),
                    "getEffect" => Ok(l
                        .get_effect(s("effectId")?)
                        .map_or(Value::Null, |e| json!(e))),
                    _ => Err(format!("unknown Layer function '{f}'")),
                }
            }
            _ => Err(format!("unknown LayerSystem function '{func}'")),
        }
    }
}

fn args_de<T: serde::de::DeserializeOwned>(args: &Value, k: &str) -> Result<T, String> {
    serde_json::from_value(args[k].clone()).map_err(|e| format!("{k}: {e}"))
}

/// Build a plain-data camera: `{position, zoom, rotation?, viewport}`.
pub fn camera_from_json(c: &Value) -> Result<CameraSystem, String> {
    let n = |v: &Value, k: &str| {
        v[k].as_f64()
            .ok_or_else(|| format!("camera: missing '{k}'"))
    };
    let mut cam = CameraSystem::new(n(&c["viewport"], "x")?, n(&c["viewport"], "y")?);
    cam.position = Vec2::new(n(&c["position"], "x")?, n(&c["position"], "y")?);
    cam.zoom = n(c, "zoom")?;
    cam.rotation = c["rotation"].as_f64().unwrap_or(0.0);
    Ok(cam)
}

fn plan_object(camera: &CameraSystem, o: &RenderObject, parallax: Vec2) -> PlannedObject {
    let adjusted = Vec2::new(o.position.x - parallax.x, o.position.y - parallax.y);
    let screen = camera.world_to_screen(adjusted);
    let scale = o.scale.unwrap_or(Vec2::new(1.0, 1.0));
    PlannedObject {
        id: o.id.clone(),
        texture_id: o.texture_id.clone(),
        x: screen.x,
        y: screen.y,
        width: o.size.x * scale.x * camera.zoom,
        height: o.size.y * scale.y * camera.zoom,
        rotation: o.rotation,
        tint: o.tint.clone(),
        opacity: o.opacity,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer_config(id: &str, z: f64) -> LayerConfig {
        LayerConfig {
            id: id.into(),
            name: id.into(),
            z_index: z,
            visible: true,
            parallax_factor: Vec2::new(1.0, 1.0),
            opacity: 1.0,
            blend_mode: "source-over".into(),
            effects: vec![],
            culling_enabled: false,
            batching_enabled: true,
            render_order: "back-to-front".into(),
        }
    }

    fn camera() -> CameraSystem {
        CameraSystem::new(800.0, 600.0)
    }

    #[test]
    fn keeps_at_most_10_layers_after_3600_frames_and_reuses_layer_0() {
        let mut layers = LayerSystem::new();
        let cam = camera();
        for _ in 0..3600 {
            layers.render_plan(&cam);
        }
        assert!(layers.get_system_stats().total_layers <= 10);
        assert_eq!(
            layers.get_layer("background").unwrap().config.id,
            "background"
        );
        assert_eq!(layers.layers.iter().next().unwrap().0, "background");
    }

    #[test]
    fn returns_the_same_layer_when_an_id_is_created_again() {
        let mut layers = LayerSystem::new();
        let cfg = layers.get_layer("terrain").unwrap().config.clone();
        let n = layers.get_system_stats().total_layers;
        let again = layers.create_layer(cfg.clone()).unwrap();
        assert_eq!(again.config, cfg);
        assert_eq!(layers.get_system_stats().total_layers, n);
        assert!(layers.get_system_stats().total_layers <= 10);
    }

    #[test]
    fn refuses_new_layer_ids_once_the_cap_is_reached() {
        let mut layers = LayerSystem::new();
        let starting = layers.get_system_stats().total_layers;
        let mut created = 0;
        let mut rejected = false;
        for i in 0..3600 {
            match layers.create_layer(layer_config(&format!("extra_{i}"), 2000.0 + f64::from(i))) {
                Ok(_) => created += 1,
                Err(e) => {
                    assert!(e.contains("exceeds max (10)"), "{e}");
                    rejected = true;
                    break;
                }
            }
        }
        assert!(rejected);
        assert!(created > 0);
        assert_eq!(layers.get_system_stats().total_layers, starting + created);
        assert_eq!(layers.get_system_stats().total_layers, 10);
    }

    fn obj(id: &str, x: f64, tex: &str) -> RenderObject {
        RenderObject {
            id: id.into(),
            layer_id: "terrain".into(),
            position: Vec2::new(x, 0.0),
            size: Vec2::new(10.0, 10.0),
            rotation: None,
            scale: None,
            texture_id: tex.into(),
            tint: None,
            opacity: None,
            visible: None,
        }
    }

    #[test]
    fn objects_move_cull_and_plan() {
        let mut layers = LayerSystem::new();
        assert!(layers.add_object_to_layer(obj("a", 0.0, "t1"), "terrain"));
        assert!(layers.add_object_to_layer(obj("b", 99999.0, "t2"), "terrain"));
        assert!(layers.add_object_to_layer(obj("c", 5.0, "t1"), "terrain"));
        assert!(!layers.add_object_to_layer(obj("z", 0.0, "t1"), "nope"));
        let plans = layers.render_plan(&camera());
        let t = plans.iter().find(|p| p.layer_id == "terrain").unwrap();
        assert_eq!(t.batches.len(), 1);
        assert_eq!(t.batches[0].objects.len(), 2);
        let st = &layers.get_layer("terrain").unwrap().stats;
        assert_eq!((st.visible_object_count, st.culled_object_count), (2, 1));
        assert!(layers.move_object_to_layer("b", "terrain", "objects"));
        assert!(!layers.move_object_to_layer("b", "terrain", "objects"));
        assert!(layers.remove_object_from_layer("a", None));
        layers.set_layer_opacity("terrain", 5.0);
        assert_eq!(layers.get_layer("terrain").unwrap().config.opacity, 1.0);
        layers.set_layer_visibility("ui", false);
        assert_eq!(layers.get_visible_layers().len(), 7);
        assert_eq!(layers.get_layer("terrain").unwrap().stats.object_count, 1);
    }

    #[test]
    fn call_dispatch_and_update_object() {
        let mut layers = LayerSystem::new();
        let mut rng = Rng::new(1);
        let o = serde_json::to_value(obj("a", 1.0, "t")).unwrap();
        assert_eq!(
            layers
                .call(
                    "addObjectToLayer",
                    &json!({"object": o, "layerId": "terrain"}),
                    &mut rng
                )
                .unwrap(),
            json!(true)
        );
        layers
            .call(
                "layer.updateObject",
                &json!({"layerId":"terrain","objectId":"a","updates":{"tint":"#fff","opacity":0.5}}),
                &mut rng,
            )
            .unwrap();
        let got = layers
            .call(
                "layer.getObject",
                &json!({"layerId":"terrain","objectId":"a"}),
                &mut rng,
            )
            .unwrap();
        assert_eq!(got["tint"], "#fff");
        assert!(layers.call("bogus", &Value::Null, &mut rng).is_err());
    }
}
