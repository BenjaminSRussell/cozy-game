//! Port of `src/engine/TileMap.ts`: tile grid, elevation noise, collision mask, isometric projection.
//! Note: elevation uses `sin`; JS (fdlibm) and a native libm may differ by 1 ulp, so parity compares with 1e-9.
use crate::types::{Building, TileType, Vector2D, Vector3D, double_option};
use serde::{Deserialize, Serialize};

pub const COLLISION_NONE: u8 = 0;
pub const COLLISION_WATER: u8 = 1 << 0;
pub const COLLISION_CLIFF: u8 = 1 << 1;
pub const COLLISION_BUILDING: u8 = 1 << 2;
pub const COLLISION_FENCE: u8 = 1 << 3;
pub const COLLISION_TREE: u8 = 1 << 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TileData {
    #[serde(rename = "type")]
    pub kind: TileType,
    pub position: Vector2D,
    pub elevation: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub building: Option<Building>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop_stage: Option<f64>,
    pub walkable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<f64>,
}

/// `Partial<TileData>`. Absent = leave as is; for `building`/`crop`/`cropStage`/`variant`,
/// JSON `null` clears the field (TS passes `undefined`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TilePatch {
    #[serde(default, rename = "type")]
    pub kind: Option<TileType>,
    #[serde(default)]
    pub elevation: Option<f64>,
    #[serde(
        default,
        with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub building: Option<Option<Building>>,
    #[serde(
        default,
        with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub crop: Option<Option<String>>,
    #[serde(
        default,
        with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub crop_stage: Option<Option<f64>>,
    #[serde(default)]
    pub walkable: Option<bool>,
    #[serde(
        default,
        with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub variant: Option<Option<f64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TileMapConfig {
    pub width: u32,
    pub height: u32,
    pub tile_size: f64,
    pub elevation_scale: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TileMap {
    config: TileMapConfig,
    /// Insertion order matches the TS `Map` (x outer loop, y inner): index = x * height + y.
    tiles: Vec<TileData>,
    /// Collision bits; index = y * width + x.
    pub collision_matrix: Vec<u8>,
}

/// LCG shared with GameEngine.seededRandom. Returns the first value of the stream seeded with `seed`.
fn seeded_first(seed: f64) -> f64 {
    let s = (seed * 9301.0 + 49297.0) % 233_280.0;
    s / 233_280.0
}

fn determine_tile_type(elevation: f64) -> TileType {
    if elevation < 0.2 {
        TileType::Water
    } else if elevation < 0.4 {
        TileType::Sand
    } else if elevation < 0.8 {
        TileType::Grass
    } else if elevation < 1.2 {
        TileType::Dirt
    } else {
        TileType::Stone
    }
}

fn hash(n: f64) -> f64 {
    let v = n.sin() * 43758.5453;
    v - v.floor()
}

/// True when `type sprite_id` (lowercased) contains `tree` as a whole word.
fn is_tree_obstacle(b: &Building) -> bool {
    let label = format!("{} {}", b.kind, b.sprite_id).to_lowercase();
    let chars: Vec<char> = label.chars().collect();
    let pat: Vec<char> = "tree".chars().collect();
    if chars.len() < pat.len() {
        return false;
    }
    for i in 0..=(chars.len() - pat.len()) {
        if chars[i..i + pat.len()] == pat[..] {
            let before_ok = i == 0 || !chars[i - 1].is_ascii_lowercase();
            let after_ok =
                i + pat.len() == chars.len() || !chars[i + pat.len()].is_ascii_lowercase();
            if before_ok && after_ok {
                return true;
            }
        }
    }
    false
}

fn flags_for_tile(tile: &TileData) -> u8 {
    let mut f = COLLISION_NONE;
    if tile.kind == TileType::Water {
        f |= COLLISION_WATER;
    }
    if let Some(b) = &tile.building {
        f |= if is_tree_obstacle(b) {
            COLLISION_TREE
        } else {
            COLLISION_BUILDING
        };
    }
    f
}

impl TileMap {
    pub fn new(config: TileMapConfig) -> Self {
        let mut m = Self {
            config,
            tiles: Vec::with_capacity((config.width * config.height) as usize),
            collision_matrix: vec![0; (config.width * config.height) as usize],
        };
        m.generate_base_terrain();
        m
    }

    fn generate_base_terrain(&mut self) {
        for x in 0..self.config.width {
            for y in 0..self.config.height {
                let elevation = self.generate_elevation(f64::from(x), f64::from(y));
                let kind = determine_tile_type(elevation);
                let tile = TileData {
                    kind,
                    position: Vector2D {
                        x: f64::from(x),
                        y: f64::from(y),
                    },
                    elevation,
                    building: None,
                    crop: None,
                    crop_stage: None,
                    walkable: kind != TileType::Water,
                    variant: Some(
                        (seeded_first(f64::from(x) * 1000.0 + f64::from(y)) * 4.0).floor(),
                    ),
                };
                self.sync_collision(x as i64, y as i64, &tile);
                self.tiles.push(tile);
            }
        }
    }

    fn generate_elevation(&self, x: f64, y: f64) -> f64 {
        let cx = f64::from(self.config.width) / 2.0;
        let cy = f64::from(self.config.height) / 2.0;
        let distance = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        let max_distance = (cx.powi(2) + cy.powi(2)).sqrt();
        let base = (1.0 - distance / max_distance).max(0.0) * 3.0;
        let noise = (hash(x * 127.1 + y * 311.7) * 2.0 - 1.0) * 0.5;
        (base + noise).max(0.0)
    }

    fn tile_index(&self, x: f64, y: f64) -> Option<usize> {
        if x < 0.0
            || y < 0.0
            || x >= f64::from(self.config.width)
            || y >= f64::from(self.config.height)
        {
            return None;
        }
        if x.fract() != 0.0 || y.fract() != 0.0 {
            return None;
        }
        Some(x as usize * self.config.height as usize + y as usize)
    }

    /// Out-of-range (or fractional) coordinates return `None`.
    pub fn get_tile(&self, x: f64, y: f64) -> Option<&TileData> {
        self.tile_index(x, y).map(|i| &self.tiles[i])
    }

    pub fn set_tile(&mut self, x: f64, y: f64, patch: TilePatch) {
        let Some(i) = self.tile_index(x, y) else {
            return;
        };
        let t = &mut self.tiles[i];
        if let Some(k) = patch.kind {
            t.kind = k;
        }
        if let Some(e) = patch.elevation {
            t.elevation = e;
        }
        if let Some(b) = patch.building {
            t.building = b;
        }
        if let Some(c) = patch.crop {
            t.crop = c;
        }
        if let Some(c) = patch.crop_stage {
            t.crop_stage = c;
        }
        if let Some(w) = patch.walkable {
            t.walkable = w;
        }
        if let Some(v) = patch.variant {
            t.variant = v;
        }
        let snapshot = t.clone();
        self.sync_collision(x as i64, y as i64, &snapshot);
    }

    pub fn get_all_tiles(&self) -> &[TileData] {
        &self.tiles
    }

    pub fn get_tiles_in_range(&self, center_x: f64, center_y: f64, radius: f64) -> Vec<&TileData> {
        let mut out = Vec::new();
        let mut x = center_x - radius;
        while x <= center_x + radius {
            let mut y = center_y - radius;
            while y <= center_y + radius {
                if let Some(t) = self.get_tile(x, y) {
                    let d = ((x - center_x).powi(2) + (y - center_y).powi(2)).sqrt();
                    if d <= radius {
                        out.push(t);
                    }
                }
                y += 1.0;
            }
            x += 1.0;
        }
        out
    }

    pub fn tile_to_world_position(&self, tile: &TileData) -> Vector3D {
        Vector3D {
            x: tile.position.x * self.config.tile_size,
            y: tile.position.y * self.config.tile_size
                - tile.elevation * self.config.elevation_scale,
            z: tile.elevation,
        }
    }

    pub fn world_to_tile_position(&self, p: Vector2D) -> Vector2D {
        Vector2D {
            x: (p.x / self.config.tile_size).floor(),
            y: (p.y / self.config.tile_size).floor(),
        }
    }

    pub fn is_walkable(&self, x: f64, y: f64) -> bool {
        self.get_tile(x, y).is_some_and(|t| t.walkable) && self.is_tile_walkable(x, y)
    }

    /// True only when the cell is on the map and its collision mask is NONE.
    pub fn is_tile_walkable(&self, x: f64, y: f64) -> bool {
        match self.collision_index(x, y) {
            Some(i) => self.collision_matrix[i] == COLLISION_NONE,
            None => false,
        }
    }

    pub fn place_building(&mut self, x: f64, y: f64, building: Building) -> bool {
        match self.get_tile(x, y) {
            Some(t) if t.walkable && self.is_tile_walkable(x, y) => {}
            _ => return false,
        }
        self.set_tile(
            x,
            y,
            TilePatch {
                building: Some(Some(building)),
                walkable: Some(false),
                ..Default::default()
            },
        );
        true
    }

    pub fn place_crop(&mut self, x: f64, y: f64, crop_type: &str) -> bool {
        match self.get_tile(x, y) {
            Some(t) if t.walkable && self.is_tile_walkable(x, y) && t.building.is_none() => {}
            _ => return false,
        }
        self.set_tile(
            x,
            y,
            TilePatch {
                crop: Some(Some(crop_type.to_string())),
                crop_stage: Some(Some(0.0)),
                ..Default::default()
            },
        );
        true
    }

    fn collision_index(&self, x: f64, y: f64) -> Option<usize> {
        if x.fract() != 0.0 || y.fract() != 0.0 || !x.is_finite() || !y.is_finite() {
            return None;
        }
        if x < 0.0
            || y < 0.0
            || x >= f64::from(self.config.width)
            || y >= f64::from(self.config.height)
        {
            return None;
        }
        Some(y as usize * self.config.width as usize + x as usize)
    }

    fn sync_collision(&mut self, x: i64, y: i64, tile: &TileData) {
        if let Some(i) = self.collision_index(x as f64, y as f64) {
            self.collision_matrix[i] = flags_for_tile(tile);
        }
    }

    pub fn get_config(&self) -> TileMapConfig {
        self.config
    }
}

/// Isometric grid point. x grows down-right and y grows down-left.
pub fn grid_to_screen(grid_x: f64, grid_y: f64, tile_width: f64, tile_height: f64) -> (f64, f64) {
    (
        (grid_x - grid_y) * (tile_width / 2.0),
        (grid_x + grid_y) * (tile_height / 2.0),
    )
}

/// Inverse of `grid_to_screen`; floor keeps a sample in [n, n + 1) on cell n.
pub fn screen_to_grid(
    screen_x: f64,
    screen_y: f64,
    tile_width: f64,
    tile_height: f64,
) -> (f64, f64) {
    let hw = tile_width / 2.0;
    let hh = tile_height / 2.0;
    (
        ((screen_x / hw + screen_y / hh) / 2.0).floor(),
        ((screen_y / hh - screen_x / hw) / 2.0).floor(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: TileMapConfig = TileMapConfig {
        width: 3,
        height: 2,
        tile_size: 16.0,
        elevation_scale: 8.0,
    };

    fn house(x: f64, y: f64) -> Building {
        Building {
            id: "house-1".into(),
            kind: "house".into(),
            position: Vector3D { x, y, z: 0.0 },
            rotation: 0.0,
            unlocked: true,
            level: 1.0,
            sprite_id: "house".into(),
            customization: None,
            automation_type: None,
            range: None,
            dimensions: None,
            machine_state: None,
            extra: Default::default(),
        }
    }

    fn grass() -> TilePatch {
        TilePatch {
            kind: Some(TileType::Grass),
            walkable: Some(true),
            building: Some(None),
            crop: Some(None),
            ..Default::default()
        }
    }

    #[test]
    fn creates_all_tiles_and_nulls_out_of_range() {
        let m = TileMap::new(CFG);
        assert_eq!(m.get_all_tiles().len(), 6);
        assert!(m.get_tile(0.0, 0.0).is_some());
        assert!(m.get_tile(3.0, 0.0).is_none());
        assert!(!m.is_walkable(-1.0, 0.0));
        assert!(m.get_tile(-1.0, 5.0).is_none());
        assert!(m.get_tile(0.0, -1.0).is_none());
        assert!(m.get_tile(0.0, 2.0).is_none());
        assert!(m.get_tile(9999.0, 9999.0).is_none());
        assert_eq!(
            m.get_tile(0.0, 0.0).unwrap().position,
            Vector2D { x: 0.0, y: 0.0 }
        );
    }

    #[test]
    fn config_is_a_copy() {
        let m = TileMap::new(CFG);
        let mut c = m.get_config();
        c.width = 99;
        assert_eq!(c.width, 99);
        assert_eq!(m.get_config().width, 3);
    }

    #[test]
    fn projects_world_and_back() {
        let mut m = TileMap::new(CFG);
        m.set_tile(
            1.0,
            1.0,
            TilePatch {
                elevation: Some(2.0),
                ..Default::default()
            },
        );
        let tile = m.get_tile(1.0, 1.0).unwrap().clone();
        let w = m.tile_to_world_position(&tile);
        assert_eq!(
            w,
            Vector3D {
                x: 16.0,
                y: 0.0,
                z: 2.0
            }
        );
        assert_eq!(
            m.world_to_tile_position(Vector2D {
                x: w.x + 15.0,
                y: 31.0
            }),
            Vector2D { x: 1.0, y: 1.0 }
        );
    }

    #[test]
    fn refuses_offmap_and_unwalkable() {
        let mut m = TileMap::new(CFG);
        m.set_tile(
            0.0,
            0.0,
            TilePatch {
                kind: Some(TileType::Water),
                walkable: Some(false),
                building: Some(None),
                crop: Some(None),
                ..Default::default()
            },
        );
        assert!(!m.place_crop(0.0, 0.0, "wheat"));
        assert!(!m.place_building(0.0, 0.0, house(0.0, 0.0)));
        assert!(!m.place_crop(9.0, 9.0, "wheat"));
        assert!(m.get_tile(0.0, 0.0).unwrap().crop.is_none());
    }

    #[test]
    fn crop_then_building_blocks() {
        let mut m = TileMap::new(CFG);
        m.set_tile(
            1.0,
            0.0,
            TilePatch {
                elevation: Some(1.0),
                ..grass()
            },
        );
        assert!(m.place_crop(1.0, 0.0, "carrot"));
        let t = m.get_tile(1.0, 0.0).unwrap();
        assert_eq!(
            (t.crop.as_deref(), t.crop_stage, t.walkable),
            (Some("carrot"), Some(0.0), true)
        );
        assert!(m.place_building(1.0, 0.0, house(1.0, 0.0)));
        let t = m.get_tile(1.0, 0.0).unwrap();
        assert!(!t.walkable);
        assert_eq!(t.building.as_ref().unwrap().id, "house-1");
        assert!(!m.is_walkable(1.0, 0.0));
        assert!(!m.place_crop(1.0, 0.0, "wheat"));
        assert_eq!(
            m.get_tile(1.0, 0.0).unwrap().crop.as_deref(),
            Some("carrot")
        );
    }

    #[test]
    fn variants_are_stable_and_in_range() {
        let wide = TileMapConfig {
            width: 4,
            height: 3,
            tile_size: 16.0,
            elevation_scale: 8.0,
        };
        let a = TileMap::new(wide);
        let b = TileMap::new(wide);
        for x in 0..4 {
            for y in 0..3 {
                let va = a
                    .get_tile(f64::from(x), f64::from(y))
                    .unwrap()
                    .variant
                    .unwrap();
                assert_eq!(
                    va,
                    b.get_tile(f64::from(x), f64::from(y))
                        .unwrap()
                        .variant
                        .unwrap()
                );
                assert!((0.0..4.0).contains(&va) && va.fract() == 0.0);
            }
        }
        assert_eq!(a.get_tile(0.0, 0.0).unwrap().variant, Some(0.0));
        assert_eq!(a.get_tile(2.0, 0.0).unwrap().variant, Some(3.0));
    }

    #[test]
    fn elevation_stable_nonnegative_smooth() {
        let wide = TileMapConfig {
            width: 16,
            height: 16,
            tile_size: 16.0,
            elevation_scale: 8.0,
        };
        let a = TileMap::new(wide);
        let b = TileMap::new(wide);
        for y in 0..16 {
            for x in 0..16 {
                let (fx, fy) = (f64::from(x), f64::from(y));
                let t = a.get_tile(fx, fy).unwrap();
                assert_eq!(t.elevation, b.get_tile(fx, fy).unwrap().elevation);
                assert!((0.0..=4.0).contains(&t.elevation));
                if x + 1 < 16 {
                    assert!(
                        (t.elevation - a.get_tile(fx + 1.0, fy).unwrap().elevation).abs() <= 1.5
                    );
                }
                if y + 1 < 16 {
                    assert!(
                        (t.elevation - a.get_tile(fx, fy + 1.0).unwrap().elevation).abs() <= 1.5
                    );
                }
            }
        }
    }

    #[test]
    fn collision_flags() {
        let mut m = TileMap::new(TileMapConfig {
            width: 4,
            height: 2,
            tile_size: 16.0,
            elevation_scale: 8.0,
        });
        assert_eq!(m.collision_matrix.len(), 8);
        for t in m.get_all_tiles() {
            let i = (t.position.y * 4.0 + t.position.x) as usize;
            if t.kind == TileType::Water {
                assert_eq!(m.collision_matrix[i], COLLISION_WATER);
                assert!(!m.is_tile_walkable(t.position.x, t.position.y));
            } else {
                assert_eq!(m.collision_matrix[i], COLLISION_NONE);
                assert!(m.is_tile_walkable(t.position.x, t.position.y));
            }
        }
        m.set_tile(0.0, 0.0, grass());
        m.set_tile(
            1.0,
            0.0,
            TilePatch {
                kind: Some(TileType::Water),
                walkable: Some(false),
                ..Default::default()
            },
        );
        m.set_tile(2.0, 0.0, grass());
        m.set_tile(3.0, 0.0, grass());
        assert!(m.is_tile_walkable(0.0, 0.0) && m.is_walkable(0.0, 0.0));
        assert_eq!(m.collision_matrix[1], COLLISION_WATER);
        let mut tree = house(2.0, 0.0);
        tree.id = "tree-1".into();
        tree.kind = "tree".into();
        tree.sprite_id = "tree".into();
        assert!(m.place_building(2.0, 0.0, tree));
        assert_eq!(m.collision_matrix[2], COLLISION_TREE);
        let mut barn = house(3.0, 0.0);
        barn.kind = "barn".into();
        barn.sprite_id = "barn".into();
        assert!(m.place_building(3.0, 0.0, barn));
        assert_eq!(m.collision_matrix[3], COLLISION_BUILDING);
        assert!(!m.is_walkable(3.0, 0.0));
        assert!(!m.is_tile_walkable(-1.0, 0.0));
        assert!(!m.is_tile_walkable(0.0, -1.0));
        assert!(!m.is_tile_walkable(4.0, 0.0));
        assert!(!m.is_tile_walkable(0.0, 2.0));
        assert!(!m.is_tile_walkable(1.5, 0.0));
    }

    #[test]
    fn tiles_in_range_radius() {
        let m = TileMap::new(TileMapConfig {
            width: 5,
            height: 5,
            tile_size: 16.0,
            elevation_scale: 8.0,
        });
        let pos: Vec<(f64, f64)> = m
            .get_tiles_in_range(2.0, 2.0, 1.0)
            .iter()
            .map(|t| (t.position.x, t.position.y))
            .collect();
        assert!(pos.contains(&(2.0, 2.0)) && pos.contains(&(3.0, 2.0)));
        assert!(!pos.contains(&(4.0, 2.0)) && !pos.contains(&(0.0, 0.0)));
    }

    #[test]
    fn iso_roundtrip() {
        for gx in -3..6 {
            for gy in -3..6 {
                let (sx, sy) = grid_to_screen(f64::from(gx), f64::from(gy), 64.0, 32.0);
                assert_eq!(
                    screen_to_grid(sx, sy, 64.0, 32.0),
                    (f64::from(gx), f64::from(gy))
                );
            }
        }
    }
}
