//! Create: Factory for Sunrise, compatible with `create-sunrise`.
//!
//! The upstream mod is mostly food, four fluids and sixteen dyed glass jars
//! that hold fluid in a block entity. This port keeps that shape: the foods and
//! fluids are content declarations, and the jars are content blocks with native
//! Parts for dyeing, fluid transfer, drops, light and drawing.
//!
//! Ported:
//! - Sixteen dyed jars, each a 4,000 mB tank exposing `FLUIDS`, with dyeing,
//!   bucket and jar-item transfer, contents kept when broken, and the jar item
//!   exposing `ITEM_FLUIDS`. A held item is filled from a jar or emptied into it
//!   by Create's `create:filling` and `create:emptying` recipes, and goggles
//!   read the tank.
//! - Four fluids with world blocks and buckets: sweet berries jam, glow
//!   berries jam, chocolate walnut spread and nectar.
//! - The base food items, with their effects as consumable components.
//!
//! Not ported:
//! - The optional `create_confectionery` and `ecologics` items (their mods do
//!   not exist for Sunrise): caramel, ruby, white and dark chocolate rolls,
//!   apples and waffles, and the spread ones.
//! - The jar item's fluid-in-jar model (upstream's item model is
//!   `builtin/entity`).

mod fill;
mod food;
mod glow;
mod jar;
mod tank;

use glow::GlowJamPart;
use mod_api::{
    BlockDropsEvent, Flow, Hooks, HostSide, LevelHost, Registrar, RegistrationContext,
    ReloadContext, RightClickBlockEvent, TagsUpdatedEvent, TriState,
};

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _context: &RegistrationContext) {
        let wax_on = r.particle_key("minecraft:wax_on");
        jar::register(r, wax_on);
        food::register(r);
        let glowing = r.effect_key("minecraft:glowing");
        let glow_block = r.block_key(glow::GLOW_JAM_BLOCK);
        r.block_part(glow_block, GlowJamPart { glowing, wax_on });
    }

    fn tags_updated(&self, context: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        // The integrated client sees fewer recipes than the server it shares this table with.
        if event.cause.should_update_static_data() {
            fill::reload(context);
        }
    }

    /// While sneaking, vanilla skips a block's use for a full hand. A jar in hand
    /// on a jar still needs the block's use, as upstream's `JarItem.useOn` calls it
    /// by hand, so force it.
    fn right_click_block(
        &self,
        mut host: HostSide<'_>,
        event: &mut RightClickBlockEvent<'_>,
    ) -> Flow {
        let needs_block = match &mut host {
            HostSide::Server(host) => jar_click(*host, event.click),
            HostSide::Client(host) => jar_click(*host, event.click),
        };
        if needs_block {
            *event.use_block = TriState::True;
        }
        Flow::Continue
    }

    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        if level
            .state_block(event.state)
            .and_then(jar::jar_color)
            .is_some()
        {
            jar::carry_tank_to_drop(event);
        }
        Flow::Continue
    }
}

/// Whether a jar item in hand is clicked on a jar block.
fn jar_click(host: &dyn mod_api::Host, click: &mod_api::BlockClick<'_>) -> bool {
    let Some(level) = host.level(click.dimension.key().id()) else {
        return false;
    };
    let Some(state) = level.block_state(host, click.pos) else {
        return false;
    };
    if state.block().id(host).and_then(jar::jar_color).is_none() {
        return false;
    }
    click
        .stack
        .and_then(|stack| stack.item().id(host))
        .and_then(jar::jar_color)
        .is_some()
}

#[cfg(test)]
mod tests {
    #[test]
    fn jar_colours_and_dyes_map_both_ways() {
        assert_eq!(super::jar::jar_color("create_factory:red_jar"), Some("red"));
        assert_eq!(super::jar::jar_color("light_blue_jar"), Some("light_blue"));
        assert_eq!(super::jar::jar_color("create_factory:jar"), None);
        assert_eq!(super::jar::dye_color("minecraft:lime_dye"), Some("lime"));
        assert_eq!(super::jar::dye_color("minecraft:stick"), None);
        assert_eq!(super::jar::jar_item("black"), "create_factory:black_jar");
    }

    #[test]
    fn the_fluid_flow_matches_upstreams_slope_find_distance() {
        use mod_api::serde_json::Value;
        // CFFluids: sweet berries and glow berries search 3, spread and nectar 4.
        for (fluid, slope) in [
            ("sweet_berries_jam", 3),
            ("glow_berries_jam", 3),
            ("spread", 4),
            ("nectar", 4),
        ] {
            let text = std::fs::read_to_string(format!(
                "data/create_factory/sunrise/fluid/{fluid}.json"
            ))
            .unwrap();
            let json: Value = mod_api::serde_json::from_str(&text).unwrap();
            assert_eq!(json["world"]["slope_find_distance"], slope, "{fluid}");
        }
    }

    #[test]
    fn the_loot_tables_name_valid_random_sequences() {
        use mod_api::serde_json::Value;
        for entry in std::fs::read_dir("data/create_factory/loot_table/blocks").unwrap() {
            let path = entry.unwrap().path();
            let json: Value =
                mod_api::serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let sequence = json["random_sequence"].as_str().unwrap();
            // One namespace separator: `create_factory:blocks/<block>`.
            assert_eq!(sequence.matches(':').count(), 1, "{}", path.display());
            assert_eq!(
                sequence,
                format!(
                    "create_factory:blocks/{}",
                    path.file_stem().unwrap().to_str().unwrap()
                ),
                "{}",
                path.display()
            );
        }
    }

    #[test]
    fn the_update_tag_carries_the_tank_list() {
        use mod_api::Compound;
        let mut nbt = Compound::new();
        super::tank::Tank::of("create_factory:glow_berries_jam", 750).write_block(&mut nbt);
        let tag = super::jar::jar_update_tag(&nbt).expect("a jar with a tank list syncs");
        assert_eq!(
            super::tank::Tank::read_block(&tag),
            super::tank::Tank::of("create_factory:glow_berries_jam", 750)
        );
        // A jar with no list syncs an empty one, never a stale tank.
        let empty = super::jar::jar_update_tag(&Compound::new()).unwrap();
        assert_eq!(super::tank::Tank::read_block(&empty), super::tank::Tank::default());
    }

    #[test]
    fn the_fluid_box_matches_upstreams_jar_renderer() {
        assert_eq!(
            super::jar::fluid_bounds(0.0),
            [0.28125, 0.03125, 0.28125, 0.71875, 0.03125, 0.71875]
        );
        let full = super::jar::fluid_bounds(1.0);
        assert!((full[4] - 0.553125).abs() < 1e-6, "{full:?}");
        assert_eq!(super::jar::fluid_bounds(2.0), full, "clamped");
    }

    #[test]
    fn a_tank_change_is_noticed_once() {
        let empty = (None, 0);
        let jam = (Some("create_factory:glow_berries_jam".to_owned()), 500);
        // First sight of a non-empty tank syncs; an empty one has nothing to send.
        assert!(super::jar::tank_changed(None, &jam));
        assert!(!super::jar::tank_changed(None, &empty));
        assert!(super::jar::tank_changed(Some(&empty), &jam));
        assert!(super::jar::tank_changed(Some(&jam), &empty));
        assert!(!super::jar::tank_changed(Some(&jam), &jam));
        // A different amount of the same fluid is a change too.
        let half = (jam.0.clone(), 250);
        assert!(super::jar::tank_changed(Some(&jam), &half));
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("create_factory", Box::new(super::Mod))]
    }

    /// The game refuses to start over a part attached to one block twice, and a block entity
    /// part is already its blocks' part.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
