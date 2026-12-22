//! The basin foundry lid (`BasinFoundryBlockEntity`): melts what is in the basin under it.

use mod_api::{BlockEntityPart, BlockEntityTickEvent, BlockPart, Compound, Registrar, Tag};

const LID: &str = "createbigcannons:basin_foundry_lid";
pub const MELTING: &str = "createbigcannons:melting";
/// How often an idle lid looks for a recipe, in ticks.
const LOOK_EVERY: i32 = 20;

/// The basin under the lid.
trait Basin {
    fn present(&mut self) -> bool;
    /// The recipe to melt now, as its id and duration.
    fn find(&mut self) -> Option<(String, i32)>;
    fn apply(&mut self, recipe: &str);
}

/// The lid's saved state. `recipe` is this port's own key: upstream forgets the running recipe
/// when its chunk unloads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Melting {
    running: bool,
    /// Ticks left.
    time: i32,
    recipe: Option<String>,
}

impl Melting {
    fn read(nbt: &Compound) -> Self {
        Self {
            running: matches!(nbt.get(&"Running".into()), Some(Tag::Byte(v)) if *v != 0),
            time: match nbt.get(&"MeltingTime".into()) {
                Some(Tag::Int(time)) => (*time).max(0),
                _ => 0,
            },
            recipe: match nbt.get(&"Recipe".into()) {
                Some(Tag::String(id)) => Some(id.to_string_lossy()),
                _ => None,
            },
        }
    }

    fn tags(&self) -> [(&'static str, Option<Tag>); 3] {
        [
            ("Running", Some(Tag::Byte(i8::from(self.running)))),
            ("MeltingTime", Some(Tag::Int(self.time))),
            ("Recipe", self.recipe.as_deref().map(|id| Tag::String(id.into()))),
        ]
    }

    /// `BasinFoundryBlockEntity.tick`; `look` on the ticks an idle lid may start.
    fn tick(&mut self, basin: &mut impl Basin, look: bool) {
        if self.running && !basin.present() {
            *self = Self::default();
        }
        if !self.running {
            if !look {
                return;
            }
            let Some((recipe, time)) = basin.find() else {
                return;
            };
            *self = Self { running: true, time: time.max(0), recipe: Some(recipe) };
        }
        if self.time > 0 {
            self.time -= 1;
            return;
        }
        if let Some(recipe) = &self.recipe {
            basin.apply(recipe);
        }
        *self = Self::default();
        if let Some((recipe, time)) = basin.find() {
            *self = Self { running: true, time: time.max(0), recipe: Some(recipe) };
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    #[cfg(not(test))]
    if let Err(error) = create::api::basin::register_recipe_type(r, MELTING) {
        log::error!("the melting recipe type was refused: {error}");
    }
    let kind = r.block_entity_type("basin_foundry_lid").blocks(&[LID]).build();
    let _ = r.block_entity_part(&kind, LidPart);
}

struct LidPart;

#[mod_api::sunrise_part]
impl BlockPart for LidPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for LidPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, mut melting)) = event
            .subject
            .with_view(|v| (v.position(), v.level(), Melting::read(v.nbt())))
        else {
            return;
        };
        let host = event.subject.host();
        let Some(now) = level.game_time(&*host) else {
            return;
        };
        let look = (now + i64::from(pos[0]) + i64::from(pos[2])).rem_euclid(LOOK_EVERY.into()) == 0;
        let before = melting.clone();
        #[cfg(not(test))]
        melting.tick(&mut Below { host, level, pos: [pos[0], pos[1] - 1, pos[2]] }, look);
        #[cfg(test)]
        let _ = (&mut melting, look);
        if melting != before {
            event.subject.with_view(|mut v| {
                for (key, tag) in melting.tags() {
                    v.set_nbt(key.into(), tag);
                }
            });
        }
    }
}

#[cfg(not(test))]
struct Below<'a> {
    host: &'a mut dyn mod_api::ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
}

#[cfg(not(test))]
impl Basin for Below<'_> {
    fn present(&mut self) -> bool {
        create::api::basin::is_basin(self.host, self.level, self.pos)
    }

    /// `updateBasin`: nothing may wait in the basin's spouts.
    fn find(&mut self) -> Option<(String, i32)> {
        use create::api::basin::{can_continue, matching_recipes};
        if !self.present() || can_continue(self.host, self.level, self.pos) != Some(true) {
            return None;
        }
        let recipe = matching_recipes(self.host, self.level, self.pos, &[MELTING])?
            .into_iter()
            .next()?;
        Some((recipe.id, recipe.processing_time))
    }

    fn apply(&mut self, recipe: &str) {
        use create::api::basin::{apply_recipe, recipe_matches};
        if recipe_matches(self.host, self.level, self.pos, MELTING, recipe) == Some(true) {
            let _ = apply_recipe(self.host, self.level, self.pos, MELTING, recipe);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        present: bool,
        ingots: u32,
        molten: u32,
    }

    impl Basin for Fake {
        fn present(&mut self) -> bool {
            self.present
        }
        fn find(&mut self) -> Option<(String, i32)> {
            (self.present && self.ingots > 0).then(|| ("ingot".into(), 3))
        }
        fn apply(&mut self, recipe: &str) {
            assert_eq!(recipe, "ingot");
            self.ingots -= 1;
            self.molten += 90;
        }
    }

    #[test]
    fn a_lid_melts_one_recipe_after_another() {
        let mut basin = Fake { present: true, ingots: 2, molten: 0 };
        let mut melting = Melting::default();
        melting.tick(&mut basin, false);
        assert!(!melting.running, "an idle lid only looks now and then");
        melting.tick(&mut basin, true);
        for _ in 0..2 {
            melting.tick(&mut basin, false);
        }
        assert_eq!(basin.molten, 0);
        melting.tick(&mut basin, false);
        assert_eq!((basin.molten, melting.time), (90, 3));
        for _ in 0..4 {
            melting.tick(&mut basin, false);
        }
        assert_eq!((basin.molten, melting), (180, Melting::default()));
    }

    #[test]
    fn a_lid_stops_when_its_basin_goes() {
        let mut basin = Fake { present: true, ingots: 1, molten: 0 };
        let mut melting = Melting::default();
        melting.tick(&mut basin, true);
        basin.present = false;
        melting.tick(&mut basin, true);
        assert_eq!((basin.molten, melting), (0, Melting::default()));
    }

    #[test]
    fn a_running_melt_is_saved() {
        let melting = Melting { running: true, time: 7, recipe: Some("a:b".into()) };
        let nbt: Compound = melting
            .tags()
            .into_iter()
            .filter_map(|(key, tag)| Some((key.into(), tag?)))
            .collect();
        assert_eq!(Melting::read(&nbt), melting);
        assert_eq!(Melting::read(&Compound::new()), Melting::default());
    }
}
