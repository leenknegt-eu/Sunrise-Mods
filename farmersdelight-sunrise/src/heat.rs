//! Heat from below (J/common/block/entity/HeatableBlockEntity.java, PORT_PLAN M2-01).
//!
//! A block is heated when the block below is in `#farmersdelight:heat_sources` (and, if that
//! block has a `lit` property, it is `true`), or — unless the heated block requires direct heat —
//! when the block below is in `#farmersdelight:heat_conductors` and the block two below is such a
//! source. Pure over a lookup so both sides (server ticks, client heat icon) share it.
//!
//! Add-ons can register heat readers (`api::heat`, Create: Central Kitchen's
//! `HeatableBlockEntityMixin` and cook-speed mixins): on the server, a heat source a reader
//! answers for is heated while its heat is at least 0 (in place of the `lit` rule), and a
//! positive heat adds whole ticks to each cooking tick of a cooking pot or skillet.
use mod_api::*;
use std::sync::{Arc, RwLock};

pub const HEAT_SOURCES: &str = "farmersdelight:heat_sources";
pub const HEAT_CONDUCTORS: &str = "farmersdelight:heat_conductors";

/// What the rule needs to know about one block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeatFacts {
    pub source: bool,
    pub conductor: bool,
    /// `Some(value)` if the state has `lit`.
    pub lit: Option<bool>,
    /// The heat a registered reader gives the block (`BoilerHeater.getHeat` upstream), `None`
    /// when no reader answers for it (no heater, or a client read).
    pub heater: Option<f32>,
}

/// A heat source gives heat while its heater's heat is at least 0, or, without a heater,
/// unless its `lit` is false.
fn gives_heat(f: HeatFacts) -> bool {
    f.source
        && match f.heater {
            Some(heat) => heat >= 0.0,
            None => f.lit.unwrap_or(true),
        }
}

/// The extra cooking ticks per tick from the heater under a heatable block (Central Kitchen's
/// `CookingPotBlockEntityMixin`/`SkilletBlockEntityMixin`): the heater below, or, when the block
/// below has no heater, is a conductor and direct heat is not required, the one two below; a
/// positive heat adds `(int) heat`. With `needs_source` (the cooking pot) the chosen block must
/// also be a heat source.
pub fn cook_bonus(
    below: HeatFacts,
    below2: impl FnOnce() -> HeatFacts,
    requires_direct_heat: bool,
    needs_source: bool,
) -> i32 {
    let chosen = if below.heater.is_none() && !requires_direct_heat && below.conductor {
        below2()
    } else {
        below
    };
    if needs_source && !chosen.source {
        return 0;
    }
    match chosen.heater {
        Some(heat) if heat > 0.0 => heat as i32,
        _ => 0,
    }
}

/// An add-on's heat reader (`api::heat::register_reader`).
pub type HeatReader = fn(&HeatQuery<'_>) -> Option<f32>;

/// What a heat reader is asked about: one block under a heatable block, on the server.
#[non_exhaustive]
pub struct HeatQuery<'a> {
    host: &'a dyn ServerHost,
    /// The level the block is in.
    pub level: LevelRef,
    /// The block's position.
    pub pos: [i32; 3],
    /// The block's state.
    pub state: BlockState,
}

impl<'a> HeatQuery<'a> {
    /// The server, to read the block or ask another mod's API (Create's `find_heat`).
    pub fn host(&self) -> &'a dyn ServerHost {
        self.host
    }
}

static READERS: RwLock<Option<Arc<[HeatReader]>>> = RwLock::new(None);

/// Adds `reader` after the ones registered before; registering the same reader again does
/// nothing.
pub fn register_reader(reader: HeatReader) {
    let Ok(mut readers) = READERS.write() else {
        return;
    };
    let mut all: Vec<HeatReader> = readers.as_deref().unwrap_or_default().to_vec();
    if all.iter().any(|r| std::ptr::fn_addr_eq(*r, reader)) {
        return;
    }
    all.push(reader);
    *readers = Some(all.into());
}

fn readers() -> Option<Arc<[HeatReader]>> {
    READERS.read().ok().and_then(|r| r.clone())
}

/// The first registered reader's answer for `state` at `pos`; `None` when none answers. The
/// readers run with no lock held.
pub fn heater(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
) -> Option<f32> {
    let readers = readers()?;
    let query = HeatQuery {
        host,
        level,
        pos,
        state,
    };
    readers.iter().find_map(|reader| reader(&query))
}

/// `HeatableBlockEntity#isHeated` over `below` and `below2` (the block two below).
pub fn is_heated(
    below: HeatFacts,
    below2: impl FnOnce() -> HeatFacts,
    requires_direct_heat: bool,
) -> bool {
    if below.source {
        return gives_heat(below);
    }
    if !requires_direct_heat && below.conductor {
        return gives_heat(below2());
    }
    false
}

/// Facts of the block at `pos` read through a level-scoped host (block-entity ticks, Parts).
pub fn facts_in_level(level: &dyn LevelHost, pos: [i32; 3]) -> HeatFacts {
    let Some(state) = level.block_state(pos) else {
        return HeatFacts::default();
    };
    let block = state.block();
    let lit = level
        .state_string(state)
        .and_then(|s| crate::blocks::cutting_board::state_value(&s, "lit").map(|v| v == "true"));
    HeatFacts {
        source: crate::tags::block_in_tag(level.tags(), block, HEAT_SOURCES) == Some(true),
        conductor: crate::tags::block_in_tag(level.tags(), block, HEAT_CONDUCTORS) == Some(true),
        lit,
        heater: None,
    }
}

/// Whether the block at `pos` is heated, read through a level-scoped host.
pub fn is_heated_in_level(
    level: &dyn LevelHost,
    pos: [i32; 3],
    requires_direct_heat: bool,
) -> bool {
    let [x, y, z] = pos;
    is_heated(
        facts_in_level(level, [x, y - 1, z]),
        || facts_in_level(level, [x, y - 2, z]),
        requires_direct_heat,
    )
}

/// Facts of the block at `pos` read through a full host and a level handle (block-entity Parts).
pub fn facts_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> HeatFacts {
    let Some(state) = level.block_state(host, pos) else {
        return HeatFacts::default();
    };
    let block = state.block();
    let lit = host
        .block_state_string(state)
        .and_then(|s| crate::blocks::cutting_board::state_value(&s, "lit").map(|v| v == "true"));
    HeatFacts {
        source: crate::tags::block_in_tag(host.tags(), block, HEAT_SOURCES) == Some(true),
        conductor: crate::tags::block_in_tag(host.tags(), block, HEAT_CONDUCTORS) == Some(true),
        lit,
        heater: None,
    }
}

/// `HeatableBlockEntity#isHeated` (conductors allowed) through a full host: the tag rule
/// only, as the client reads it (no heat reader runs there).
pub fn is_heated_in_level_ref(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let [x, y, z] = pos;
    is_heated(
        facts_at(host, level, [x, y - 1, z]),
        || facts_at(host, level, [x, y - 2, z]),
        false,
    )
}

/// [`facts_at`] plus the registered readers' heat, on the server.
pub fn facts_on_server(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> HeatFacts {
    let mut facts = facts_at(host, level, pos);
    if let Some(state) = level.block_state(host, pos) {
        facts.heater = heater(host, level, pos, state);
    }
    facts
}

/// `HeatableBlockEntity#isHeated` on the server, with the registered heat readers.
pub fn is_heated_on_server(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    requires_direct_heat: bool,
) -> bool {
    let [x, y, z] = pos;
    is_heated(
        facts_on_server(host, level, [x, y - 1, z]),
        || facts_on_server(host, level, [x, y - 2, z]),
        requires_direct_heat,
    )
}

/// [`cook_bonus`] for the heatable block at `pos`, on the server.
pub fn cook_bonus_on_server(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    requires_direct_heat: bool,
    needs_source: bool,
) -> i32 {
    if readers().is_none() {
        return 0;
    }
    let [x, y, z] = pos;
    cook_bonus(
        facts_on_server(host, level, [x, y - 1, z]),
        || facts_on_server(host, level, [x, y - 2, z]),
        requires_direct_heat,
        needs_source,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const AIR: HeatFacts = HeatFacts {
        source: false,
        conductor: false,
        lit: None,
        heater: None,
    };
    const STONE: HeatFacts = AIR;
    const fn src(lit: Option<bool>) -> HeatFacts {
        HeatFacts {
            source: true,
            conductor: false,
            lit,
            heater: None,
        }
    }
    const HOPPER: HeatFacts = HeatFacts {
        source: false,
        conductor: true,
        lit: None,
        heater: None,
    };
    /// A blaze burner in `tray_heat_sources` (no `lit`) with its heater's heat.
    const fn burner(heat: f32) -> HeatFacts {
        HeatFacts {
            source: true,
            conductor: false,
            lit: None,
            heater: Some(heat),
        }
    }
    /// A block with a heater that is not a heat source.
    const fn bare_heater(heat: f32) -> HeatFacts {
        HeatFacts {
            source: false,
            conductor: false,
            lit: None,
            heater: Some(heat),
        }
    }

    #[test]
    fn twelve_cases() {
        // (below, two below, requires direct heat, heated)
        let cases = [
            ("lit campfire", src(Some(true)), AIR, false, true),
            ("unlit campfire", src(Some(false)), AIR, false, false),
            ("magma block", src(None), AIR, false, true),
            ("lava", src(None), AIR, false, true),
            ("fire", src(None), AIR, false, true),
            ("lava cauldron", src(None), AIR, false, true),
            ("lit stove", src(Some(true)), AIR, false, true),
            ("unlit stove", src(Some(false)), AIR, false, false),
            (
                "hopper over lit campfire",
                HOPPER,
                src(Some(true)),
                false,
                true,
            ),
            (
                "hopper over unlit campfire",
                HOPPER,
                src(Some(false)),
                false,
                false,
            ),
            (
                "hopper over campfire, direct heat only",
                HOPPER,
                src(Some(true)),
                true,
                false,
            ),
            (
                "stone over lit campfire",
                STONE,
                src(Some(true)),
                false,
                false,
            ),
        ];
        for (name, below, below2, direct, expect) in cases {
            assert_eq!(is_heated(below, || below2, direct), expect, "{name}");
        }
    }

    #[test]
    fn a_heater_replaces_the_lit_rule() {
        // (below, two below, requires direct heat, heated)
        let cases = [
            ("smouldering burner", burner(0.0), AIR, false, true),
            ("kindled burner", burner(1.0), AIR, false, true),
            (
                "burner without a blaze level",
                burner(-1.0),
                AIR,
                false,
                false,
            ),
            (
                "lit-looking source whose heater says none",
                HeatFacts {
                    lit: Some(true),
                    ..burner(-1.0)
                },
                AIR,
                false,
                false,
            ),
            (
                "unlit source whose heater gives heat",
                HeatFacts {
                    lit: Some(false),
                    ..burner(0.0)
                },
                AIR,
                false,
                true,
            ),
            (
                "hopper over seething burner",
                HOPPER,
                burner(2.0),
                false,
                true,
            ),
            (
                "hopper over burner without level",
                HOPPER,
                burner(-1.0),
                false,
                false,
            ),
            (
                "hopper over burner, direct heat only",
                HOPPER,
                burner(2.0),
                true,
                false,
            ),
            (
                "heater outside heat_sources",
                bare_heater(2.0),
                AIR,
                false,
                false,
            ),
        ];
        for (name, below, below2, direct, expect) in cases {
            assert_eq!(is_heated(below, || below2, direct), expect, "{name}");
        }
    }

    #[test]
    fn cook_bonus_by_heat_level() {
        // (below, two below, requires direct heat, needs source, bonus)
        let cases = [
            ("no heater", src(Some(true)), AIR, false, true, 0),
            ("smouldering (passive)", burner(0.0), AIR, false, true, 0),
            ("no heat", burner(-1.0), AIR, false, true, 0),
            ("kindled", burner(1.0), AIR, false, true, 1),
            ("seething", burner(2.0), AIR, false, true, 2),
            (
                "fractional heat truncates",
                burner(1.75),
                AIR,
                false,
                true,
                1,
            ),
            ("through a conductor", HOPPER, burner(2.0), false, true, 2),
            (
                "conductor, direct heat only",
                HOPPER,
                burner(2.0),
                true,
                true,
                0,
            ),
            ("stone over a burner", STONE, burner(2.0), false, true, 0),
            (
                "pot: heater outside heat_sources",
                bare_heater(2.0),
                AIR,
                false,
                true,
                0,
            ),
            (
                "skillet: heater outside heat_sources",
                bare_heater(2.0),
                AIR,
                false,
                false,
                2,
            ),
            (
                "a heater below is used even when it is also a conductor",
                HeatFacts {
                    conductor: true,
                    ..burner(1.0)
                },
                burner(2.0),
                false,
                true,
                1,
            ),
        ];
        for (name, below, below2, direct, needs_source, expect) in cases {
            assert_eq!(
                cook_bonus(below, || below2, direct, needs_source),
                expect,
                "{name}"
            );
        }
    }

    #[test]
    fn carried_tags_name_the_sources() {
        use mod_api::serde_json;
        let tag = |name: &str| -> serde_json::Value {
            let path = format!(
                "{}/data/farmersdelight/tags/block/{name}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        let sources = tag("heat_sources").to_string();
        for id in [
            "minecraft:magma_block",
            "farmersdelight:stove",
            "minecraft:lava_cauldron",
            "#farmersdelight:tray_heat_sources",
        ] {
            assert!(sources.contains(id), "{id}");
        }
        assert!(
            tag("heat_conductors")
                .to_string()
                .contains("minecraft:hopper")
        );
        let tray = tag("tray_heat_sources").to_string();
        for id in ["minecraft:lava", "#minecraft:campfires", "#minecraft:fire"] {
            assert!(tray.contains(id), "{id}");
        }
    }
}
