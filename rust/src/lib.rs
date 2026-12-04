//! Core game logic for cozy-game, ported from TypeScript.
//!
//! Phase 1 covers the deterministic parts of `src/engine/CropSystem.ts`.

pub mod crop;

pub use crop::{AdvancedCropSystem, Animation, CropPersonality, GrowthStage, Season, Temperament};
