//! The Basin Lid: closed on Create's basin it ferments what is in it
//! (`BasinLidBlockEntity`, a `BasinOperatingBlockEntity`). Create reads, matches and applies the
//! recipes; the lid keeps its running one and the time left.

use crate::machines::BASIN_FERMENTING;
use mod_api::{Compound, LevelRef, ServerHost, Tag};

/// An idle lid looks for a recipe this often: Create doesn't wake an addon's block when a basin's
/// contents change.
const LOOK_EVERY: i32 = 10;

/// What a lid keeps (`Running`, `ProcessingTime` and the recipe it runs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lid {
    pub recipe: Option<String>,
    /// Ticks left of the recipe, or, idle, until the next look.
    pub time: i32,
}

impl Lid {
    pub fn read(data: &Compound) -> Self {
        let recipe = match data.get(&"Recipe".into()) {
            Some(Tag::String(id)) => Some(id.to_string_lossy()).filter(|id| !id.is_empty()),
            _ => None,
        };
        let time = match data.get(&"ProcessingTime".into()) {
            Some(Tag::Int(time)) => (*time).max(0),
            _ => 0,
        };
        Self { recipe, time }
    }

    pub fn entries(&self) -> [(&'static str, Tag); 2] {
        let recipe = self.recipe.as_deref().unwrap_or("");
        [
            ("Recipe", Tag::String(recipe.into())),
            ("ProcessingTime", Tag::Int(self.time)),
        ]
    }

    /// One tick on `basin`; `shut` while the lid is closed on one. What it is doing to the basin
    /// is dropped when the lid opens.
    pub fn step(&mut self, shut: bool, basin: &mut dyn Basin) {
        if !shut {
            *self = Self::default();
            return;
        }
        if self.time > 0 {
            self.time -= 1;
            return;
        }
        if let Some(done) = self.recipe.take() {
            basin.apply(&done);
        }
        match basin.matching() {
            Some((recipe, time)) => {
                self.recipe = Some(recipe);
                self.time = time.max(0);
            }
            None => self.time = LOOK_EVERY,
        }
    }
}

/// The basin under a lid.
pub trait Basin {
    /// The first recipe that can run in it now, and its processing time.
    fn matching(&mut self) -> Option<(String, i32)>;
    /// Runs the recipe, if what it needs is still there.
    fn apply(&mut self, recipe: &str);
}

/// Create's basin at `pos`.
pub struct CreateBasin<'a> {
    pub host: &'a mut dyn ServerHost,
    pub level: LevelRef,
    pub pos: [i32; 3],
}

#[cfg(not(test))]
impl Basin for CreateBasin<'_> {
    fn matching(&mut self) -> Option<(String, i32)> {
        use create::api::basin;
        if basin::can_continue(&*self.host, self.level, self.pos) != Some(true) {
            return None;
        }
        basin::matching_recipes(self.host, self.level, self.pos, &[BASIN_FERMENTING])?
            .first()
            .map(|r| (r.id.clone(), r.processing_time))
    }

    fn apply(&mut self, recipe: &str) {
        let _ = create::api::basin::apply_recipe(
            self.host,
            self.level,
            self.pos,
            BASIN_FERMENTING,
            recipe,
        );
    }
}

#[cfg(test)]
impl Basin for CreateBasin<'_> {
    fn matching(&mut self) -> Option<(String, i32)> {
        let _ = (&self.host, self.level, self.pos, BASIN_FERMENTING);
        None
    }

    fn apply(&mut self, _recipe: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A basin holding `batches` of what one recipe takes.
    struct Dough {
        batches: u32,
        made: u32,
    }

    impl Basin for Dough {
        fn matching(&mut self) -> Option<(String, i32)> {
            (self.batches > 0).then(|| ("a:dough".to_owned(), 200))
        }

        fn apply(&mut self, recipe: &str) {
            assert_eq!(recipe, "a:dough");
            if self.batches > 0 {
                self.batches -= 1;
                self.made += 1;
            }
        }
    }

    #[test]
    fn a_shut_lid_runs_one_recipe_after_another() {
        let (mut lid, mut basin) = (Lid::default(), Dough { batches: 2, made: 0 });
        for _ in 0..=200 {
            assert_eq!(basin.made, 0);
            lid.step(true, &mut basin);
        }
        lid.step(true, &mut basin);
        assert_eq!(basin.made, 1);
        for _ in 0..1_000 {
            lid.step(true, &mut basin);
        }
        assert_eq!((basin.made, basin.batches), (2, 0));
        assert_eq!(lid.recipe, None);
    }

    #[test]
    fn opening_the_lid_starts_the_recipe_over() {
        let (mut lid, mut basin) = (Lid::default(), Dough { batches: 1, made: 0 });
        for _ in 0..150 {
            lid.step(true, &mut basin);
        }
        lid.step(false, &mut basin);
        assert_eq!(lid, Lid::default());
        for _ in 0..200 {
            lid.step(true, &mut basin);
        }
        assert_eq!(basin.made, 0, "the time before it was opened counts for nothing");
    }

    #[test]
    fn a_running_recipe_survives_a_reload() {
        let (mut lid, mut basin) = (Lid::default(), Dough { batches: 1, made: 0 });
        for _ in 0..60 {
            lid.step(true, &mut basin);
        }
        let saved: Compound = lid.entries().into_iter().map(|(k, v)| (k.into(), v)).collect();
        let loaded = Lid::read(&saved);
        assert_eq!(loaded, lid);
        assert_eq!(loaded.recipe.as_deref(), Some("a:dough"));
        assert_eq!(Lid::read(&Compound::new()), Lid::default());
        let bad = Compound::from([("ProcessingTime".into(), Tag::Int(-7))]);
        assert_eq!(Lid::read(&bad).time, 0);
    }
}
