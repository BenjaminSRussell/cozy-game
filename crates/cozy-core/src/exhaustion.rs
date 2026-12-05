//! Pure exhaustion logic moved out of `rendering/IsometricRenderer.ts` (the renderer keeps only its hookup).
use crate::types::PlayerState;

pub const EXHAUSTED_MESSAGE: &str = "You are exhausted!";

/// Empty stamina, or the flag sleep clears. A missing flag is not exhaustion.
pub fn player_is_exhausted(player: &PlayerState) -> bool {
    player.is_exhausted == Some(true) || player.stamina <= 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::GameState;

    fn fresh() -> PlayerState {
        let mut s = GameState::default();
        s.create_new_game("T");
        s.world.unwrap().player
    }

    #[test]
    fn flag_or_empty_stamina() {
        let mut p = fresh();
        assert!(!player_is_exhausted(&p));
        p.is_exhausted = Some(true);
        assert!(player_is_exhausted(&p));
        p.is_exhausted = Some(false);
        p.stamina = 0.0;
        assert!(player_is_exhausted(&p));
        p.stamina = -1.0;
        assert!(player_is_exhausted(&p));
        p.stamina = 1.0;
        p.is_exhausted = None;
        assert!(!player_is_exhausted(&p));
    }
}
