//! `create::api::basin` for the machines over a basin. Create isn't linked into the unit tests,
//! where no block is a basin.

use mod_api::{LevelRef, ServerHost};

/// A recipe the basin has everything for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub recipe_type: String,
    pub id: String,
    pub processing_time: i32,
}

/// Whether a basin of Create's is at `pos`.
#[cfg(not(test))]
pub fn is_basin(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    create::api::basin::is_basin(host, level, pos)
}

/// The recipe of `types` the basin at `pos` can make now (`getMatchingRecipes`' first), None while
/// it still has results to give away.
#[cfg(not(test))]
pub fn find(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    types: &[&str],
) -> Option<Found> {
    if create::api::basin::can_continue(&*host, level, pos) != Some(true) {
        return None;
    }
    let first = create::api::basin::matching_recipes(host, level, pos, types)?
        .into_iter()
        .next()?;
    Some(Found {
        recipe_type: first.recipe_type,
        id: first.id,
        processing_time: first.processing_time,
    })
}

/// Whether the basin can make `recipe` again.
#[cfg(not(test))]
pub fn matches(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], recipe: &Found) -> bool {
    create::api::basin::can_continue(&*host, level, pos) == Some(true)
        && create::api::basin::recipe_matches(host, level, pos, &recipe.recipe_type, &recipe.id)
            == Some(true)
}

/// Makes `recipe` once in the basin. False when it no longer can.
#[cfg(not(test))]
pub fn apply(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], recipe: &Found) -> bool {
    create::api::basin::apply_recipe(host, level, pos, &recipe.recipe_type, &recipe.id)
        == Some(true)
}

#[cfg(test)]
pub fn is_basin(_: &dyn ServerHost, _: LevelRef, _: [i32; 3]) -> bool {
    false
}

#[cfg(test)]
pub fn find(_: &mut dyn ServerHost, _: LevelRef, _: [i32; 3], _: &[&str]) -> Option<Found> {
    None
}

#[cfg(test)]
pub fn matches(_: &mut dyn ServerHost, _: LevelRef, _: [i32; 3], _: &Found) -> bool {
    false
}

#[cfg(test)]
pub fn apply(_: &mut dyn ServerHost, _: LevelRef, _: [i32; 3], _: &Found) -> bool {
    false
}

/// Whether there is any fluid in the basin.
#[cfg(not(test))]
pub fn has_fluid(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    create::api::basin::contents(host, level, pos)
        .is_some_and(|all| !all.input_fluids.is_empty() || !all.output_fluids.is_empty())
}

#[cfg(test)]
pub fn has_fluid(_: &dyn ServerHost, _: LevelRef, _: [i32; 3]) -> bool {
    false
}
