//! Heat readers for add-ons (added in API 1, additive): how hot the block under a cooking pot
//! or skillet is, for heat that FD's tags cannot say (Create's blaze burner heat levels, as
//! Create: Central Kitchen's `HeatableBlockEntityMixin`, `CookingPotBlockEntityMixin` and
//! `SkilletBlockEntityMixin` read it upstream).
//!
//! A reader answers for one block on the server with its heat (`BoilerHeater.getHeat`:
//! negative = no heat, 0 = passive, 1 kindled, 2 seething, …) or `None` when it has no
//! heater there. Register it once from the add-on's `register` hook:
//!
//! ```ignore
//! fn blaze_heat(q: &HeatQuery<'_>) -> Option<f32> {
//!     my_heaters::heat(q.host(), q.level, q.pos, q.state)
//! }
//! ported_farmersdelight::api::heat::register_reader(blaze_heat);
//! ```
//!
//! FD's own cooking pot and skillet then ask the readers (first answer wins) on every server
//! tick:
//!
//! - **Is heated** (`HeatableBlockEntity#isHeated`): a block in `#farmersdelight:heat_sources`
//!   that a reader answers for is heated while its heat is at least 0, in place of the `lit`
//!   rule; through a conductor two below the same holds unless the block requires direct heat.
//!   A heat source no reader answers for keeps FD's rule.
//! - **Cooks faster**: the heater below, or, when the block below has no heater and is a
//!   conductor (and direct heat is not required), the one two below, adds `(int) heat` extra
//!   cooking ticks per tick when its heat is positive. The cooking pot counts it only when that
//!   block is also a heat source; the skillet does not ask.
//!
//! Readers run on the server only: the client's heat icon, boiling sounds and sizzle keep FD's
//! tag rule.

pub use crate::heat::{HeatQuery, HeatReader};
use mod_api::{LevelRef, ServerHost};

/// How a heatable block reads the heat under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Heatable {
    /// `HeatableBlockEntity#requiresDirectHeat`: heat through a conductor does not count.
    pub requires_direct_heat: bool,
    /// The cook-speed bonus counts only from a block in `#farmersdelight:heat_sources` (the
    /// cooking pot's rule upstream).
    pub bonus_needs_heat_source: bool,
}

impl Heatable {
    /// FD's cooking pot: conductors count, the bonus needs a heat source.
    pub const COOKING_POT: Heatable = Heatable::new(false, true);
    /// FD's skillet: conductors count, any heater gives the bonus.
    pub const SKILLET: Heatable = Heatable::new(false, false);

    /// An add-on's heatable block.
    pub const fn new(requires_direct_heat: bool, bonus_needs_heat_source: bool) -> Self {
        Self {
            requires_direct_heat,
            bonus_needs_heat_source,
        }
    }
}

/// Adds `reader` after the ones registered before (the first answer wins); registering the same
/// reader again does nothing. Call from the add-on's `register` hook, not from a reader.
pub fn register_reader(reader: HeatReader) {
    crate::heat::register_reader(reader);
}

/// The registered readers' heat for the block at `pos`; `None` when the block is unavailable
/// or no reader answers for it.
pub fn heat_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    let state = level.block_state(host, pos)?;
    crate::heat::heater(host, level, pos, state)
}

/// Whether the heatable block at `pos` is heated, with the readers (the rule FD's cooking pot
/// and skillet tick use).
pub fn is_heated(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    heatable: Heatable,
) -> bool {
    crate::heat::is_heated_on_server(host, level, pos, heatable.requires_direct_heat)
}

/// The extra cooking ticks per tick the heat under the heatable block at `pos` gives (0 without
/// a reader's positive heat).
pub fn cook_bonus(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    heatable: Heatable,
) -> i32 {
    crate::heat::cook_bonus_on_server(
        host,
        level,
        pos,
        heatable.requires_direct_heat,
        heatable.bonus_needs_heat_source,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::FakeHost;

    /// The one position the test reader answers for, far from any other test's blocks.
    const HEATER: [i32; 3] = [3_000_001, 63, -3_000_001];

    fn test_reader(q: &HeatQuery<'_>) -> Option<f32> {
        (q.pos == HEATER).then_some(2.0)
    }

    #[test]
    fn a_registered_reader_answers_for_its_block() {
        register_reader(test_reader);
        register_reader(test_reader); // a no-op the second time
        let host = FakeHost::new();
        let level = host.level.level();
        let [x, y, z] = HEATER;
        // The fake host's level-scoped read gives a stand-in state; its `LevelRef` read gives
        // none, so the readers are asked through the dispatch the public calls use.
        let state = mod_api::LevelHost::block_state(&host, HEATER).expect("stand-in state");
        assert_eq!(crate::heat::heater(&host, level, HEATER, state), Some(2.0));
        assert_eq!(
            crate::heat::heater(&host, level, [x, y - 1, z], state),
            None,
            "no heater"
        );
    }

    #[test]
    fn an_unavailable_block_reads_as_no_heat() {
        register_reader(test_reader);
        let host = FakeHost::new();
        let level = host.level.level();
        let [x, y, z] = HEATER;
        // `LevelRef::block_state` answers nothing on this host: no heat, no bonus, and the
        // tag rule (no tags here) says not heated.
        assert_eq!(heat_at(&host, level, HEATER), None);
        let above = [x, y + 1, z];
        assert_eq!(cook_bonus(&host, level, above, Heatable::SKILLET), 0);
        assert_eq!(cook_bonus(&host, level, above, Heatable::COOKING_POT), 0);
        assert!(!is_heated(&host, level, above, Heatable::SKILLET));
    }

    #[test]
    fn utensils_read_heat_like_upstream() {
        assert!(!Heatable::COOKING_POT.requires_direct_heat);
        assert!(Heatable::COOKING_POT.bonus_needs_heat_source);
        assert!(!Heatable::SKILLET.requires_direct_heat);
        assert!(!Heatable::SKILLET.bonus_needs_heat_source);
    }
}
