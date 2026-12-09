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
//!   exposing `ITEM_FLUIDS`.
//! - Four fluids with world blocks and buckets: sweet berries jam, glow
//!   berries jam, chocolate walnut spread and nectar.
//! - The base food items, with their effects as consumable components.
//!
//! Not ported:
//! - The optional `create_confectionery` and `ecologics` items (their mods do
//!   not exist for Sunrise): caramel, ruby, white and dark chocolate rolls,
//!   apples and waffles, and the spread ones.
//! - Create-spout filling by clicking a jar (Create's `FillingBySpout` is not
//!   in the mod API).
//! - The jar item's fluid-in-jar model (upstream's item model is
//!   `builtin/entity`), and the goggles fluid tooltip.

mod food;
mod glow;
mod jar;
mod tank;

use glow::GlowJamPart;
use mod_api::{
    BlockDropsEvent, Flow, Hooks, HostSide, LevelHost, Registrar, RegistrationContext,
    RightClickBlockEvent, TriState,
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
