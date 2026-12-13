//! Port of `src/systems/RoadSystem.ts`.
use crate::types::{Road, RoadGrade, RoadType, Vector2D};
use serde::{Deserialize, Serialize};

pub const CONNECTION_TOP: u32 = 1;
pub const CONNECTION_RIGHT: u32 = 2;
pub const CONNECTION_BOTTOM: u32 = 4;
pub const CONNECTION_LEFT: u32 = 8;

/// Tile facts `build_road` needs. `walkable == Some(false)` blocks even when the type is not water.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoadPlacementTile {
    pub position: Vector2D,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walkable: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoadPlacementWorld {
    #[serde(default)]
    pub tiles: Vec<RoadPlacementTile>,
    #[serde(default)]
    pub roads: Vec<Road>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoadBuildResult {
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub road: Option<Road>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roads: Option<Vec<Road>>,
}

fn has_road_at(roads: &[Road], x: f64, y: f64) -> bool {
    roads.iter().any(|r| r.position.x == x && r.position.y == y)
}

pub fn calculate_connections(road: &Road, all: &[Road]) -> u32 {
    let (x, y) = (road.position.x, road.position.y);
    let mut c = 0;
    if has_road_at(all, x, y - 1.0) {
        c |= CONNECTION_TOP;
    }
    if has_road_at(all, x + 1.0, y) {
        c |= CONNECTION_RIGHT;
    }
    if has_road_at(all, x, y + 1.0) {
        c |= CONNECTION_BOTTOM;
    }
    if has_road_at(all, x - 1.0, y) {
        c |= CONNECTION_LEFT;
    }
    c
}

pub fn refresh_all_connections(roads: &[Road]) -> Vec<Road> {
    roads
        .iter()
        .map(|r| Road {
            connections: calculate_connections(r, roads),
            ..r.clone()
        })
        .collect()
}

/// Water is refused even if `walkable` is omitted; other tiles are refused when `walkable` is false.
/// A missing tile is not treated as blocked.
pub fn build_road(
    position: Vector2D,
    grade: RoadGrade,
    world: &RoadPlacementWorld,
) -> RoadBuildResult {
    let tile = world
        .tiles
        .iter()
        .find(|t| t.position.x == position.x && t.position.y == position.y);
    let is_water = tile.is_some_and(|t| t.kind.as_deref() == Some("water"));
    if is_water || tile.is_some_and(|t| t.walkable == Some(false)) {
        return RoadBuildResult {
            success: false,
            reason: Some(
                if is_water {
                    "Cannot build road on water"
                } else {
                    "Cannot build road on non-walkable tile"
                }
                .into(),
            ),
            road: None,
            roads: None,
        };
    }
    let road = Road {
        id: format!(
            "road_{}_{}",
            crate::js_fmt::num(position.x),
            crate::js_fmt::num(position.y)
        ),
        kind: if grade == RoadGrade::Paved {
            RoadType::Paved
        } else {
            RoadType::Dirt
        },
        grade,
        lanes: 1,
        position,
        connections: 0,
    };
    let mut all = world.roads.clone();
    all.push(road);
    let roads = refresh_all_connections(&all);
    RoadBuildResult {
        success: true,
        reason: None,
        road: roads.last().cloned(),
        roads: Some(roads),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(x: f64, y: f64, kind: &str, walkable: bool) -> RoadPlacementTile {
        RoadPlacementTile {
            position: Vector2D { x, y },
            kind: Some(kind.into()),
            walkable: Some(walkable),
        }
    }

    #[test]
    fn refuses_water_and_blocked() {
        let w = RoadPlacementWorld {
            tiles: vec![
                tile(2.0, 3.0, "water", false),
                tile(4.0, 5.0, "grass", true),
            ],
            roads: vec![],
        };
        let r = build_road(Vector2D { x: 2.0, y: 3.0 }, RoadGrade::Gravel, &w);
        assert!(!r.success);
        assert_eq!(r.reason.as_deref(), Some("Cannot build road on water"));
        assert!(r.road.is_none() && r.roads.is_none());

        let w = RoadPlacementWorld {
            tiles: vec![tile(1.0, 1.0, "stone", false)],
            roads: vec![],
        };
        let r = build_road(Vector2D { x: 1.0, y: 1.0 }, RoadGrade::Gravel, &w);
        assert_eq!(
            r.reason.as_deref(),
            Some("Cannot build road on non-walkable tile")
        );

        let w = RoadPlacementWorld {
            tiles: vec![tile(0.0, 0.0, "water", true)],
            roads: vec![],
        };
        let r = build_road(Vector2D { x: 0.0, y: 0.0 }, RoadGrade::Paved, &w);
        assert_eq!(r.reason.as_deref(), Some("Cannot build road on water"));
    }

    #[test]
    fn places_and_links_neighbor() {
        let neighbor = Road {
            id: "road_4_4".into(),
            kind: RoadType::Dirt,
            grade: RoadGrade::Gravel,
            lanes: 1,
            position: Vector2D { x: 4.0, y: 4.0 },
            connections: 0,
        };
        let w = RoadPlacementWorld {
            tiles: vec![tile(4.0, 5.0, "grass", true)],
            roads: vec![neighbor.clone()],
        };
        let r = build_road(Vector2D { x: 4.0, y: 5.0 }, RoadGrade::Gravel, &w);
        assert!(r.success && r.reason.is_none());
        let road = r.road.unwrap();
        assert_eq!(road.kind, RoadType::Dirt);
        assert_eq!(road.connections, CONNECTION_TOP);
        assert_eq!(road.id, "road_4_5");
        let roads = r.roads.unwrap();
        assert_eq!(roads.len(), 2);
        assert_eq!(
            roads
                .iter()
                .find(|x| x.id == neighbor.id)
                .unwrap()
                .connections,
            CONNECTION_BOTTOM
        );
        assert_eq!(neighbor.connections, 0);
    }
}
