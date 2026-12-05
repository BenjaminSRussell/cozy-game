//! Port of `src/components/craftingRecipeFilter.ts`.
use crate::types::CraftingRecipe;

/// Hide recipes above the player's level. A missing level is treated as 1.
pub fn filter_crafting_recipes_by_level(
    recipes: &[CraftingRecipe],
    player_level: Option<f64>,
) -> Vec<CraftingRecipe> {
    let level = player_level.unwrap_or(1.0);
    recipes
        .iter()
        .filter(|r| r.required_level <= level)
        .cloned()
        .collect()
}

pub fn recipes_available_label(count: usize) -> String {
    format!("{count} recipes available")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::crafting_recipes;

    fn ids(level: Option<f64>) -> Vec<String> {
        filter_crafting_recipes_by_level(&crafting_recipes(), level)
            .into_iter()
            .map(|r| r.id)
            .collect()
    }

    #[test]
    fn shows_only_recipes_at_or_below_level_1() {
        let all = crafting_recipes();
        let shown = filter_crafting_recipes_by_level(&all, Some(1.0));
        let expected: Vec<_> = all
            .iter()
            .filter(|r| r.required_level <= 1.0)
            .map(|r| r.id.clone())
            .collect();
        assert_eq!(
            shown.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
            expected
        );
        assert!(shown.iter().all(|r| r.required_level <= 1.0));
        assert!(all.iter().any(|r| r.required_level > 1.0));
        assert_eq!(
            recipes_available_label(shown.len()),
            format!("{} recipes available", shown.len())
        );
    }

    #[test]
    fn shows_level_5_and_hides_higher() {
        let all = crafting_recipes();
        let shown = filter_crafting_recipes_by_level(&all, Some(5.0));
        assert_eq!(
            shown
                .iter()
                .find(|r| r.id == "upgrade_hoe_iron")
                .map(|r| r.required_level),
            Some(5.0)
        );
        assert!(
            shown
                .iter()
                .all(|r| r.id != "craft_sprinkler_quality" && r.id != "craft_keg")
        );
        assert!(shown.len() < all.len());
    }

    #[test]
    fn shows_everything_at_a_high_level() {
        let all = crafting_recipes();
        assert_eq!(
            ids(Some(99.0)),
            all.iter().map(|r| r.id.clone()).collect::<Vec<_>>()
        );
        assert_eq!(
            recipes_available_label(all.len()),
            format!("{} recipes available", all.len())
        );
    }

    #[test]
    fn missing_level_is_level_1() {
        assert_eq!(ids(None), ids(Some(1.0)));
    }
}
