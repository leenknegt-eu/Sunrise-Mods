//! What a fluid vessel shows of its contents: to comparators
//! (`FluidVesselBlock.getAnalogOutputSignal`) and in goggles
//! (`FluidVesselBlockEntity.addToGoggleTooltip`).

use crate::figures::{number, styled, translate};
use crate::kinetics::{CREATIVE_FLUID_VESSEL, FLUID_VESSEL};
use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntityTickEvent, BlockEntityUpdateTagEvent,
    BlockPart, Compound, HasAnalogOutputEvent, LevelHost, LevelRandomHost,
    NeighbourUpdate, Registrar, Tag, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

pub const CAPACITY: u32 = 8_000;
/// The tank as the game saves it.
const FLUIDS: &str = "fluids";
/// The fluid of a creative vessel, which is always full of it.
const CREATIVE: &str = "CreativeFluid";
/// `SYNC_RATE`: clients hear of it at most every eight ticks.
const SYNC_TICKS: i64 = 8;

type Contents = (Option<String>, u32);

/// What a vessel last told: the comparators, and the clients.
#[derive(Clone, Default, PartialEq)]
struct Told {
    signal: i32,
    sent: Option<Contents>,
}

thread_local! {
    static TOLD: RefCell<HashMap<(String, [i32; 3]), Told>> = RefCell::new(HashMap::new());
}

pub fn clear() {
    TOLD.with_borrow_mut(HashMap::clear);
}

/// The fluid and the mB in the vessel. None when `data` doesn't tell.
fn contents(data: &Compound) -> Option<Contents> {
    let Some(Tag::List(tanks)) = data.get(&FLUIDS.into()) else {
        return None;
    };
    let Some(Tag::Compound(tank)) = tanks.first() else {
        return Some((None, 0));
    };
    let amount = match tank.get(&"Amount".into()) {
        Some(Tag::Int(amount)) => u32::try_from(*amount).unwrap_or(0).min(CAPACITY),
        _ => 0,
    };
    let fluid = match tank.get(&"Fluid".into()) {
        Some(Tag::String(id)) if amount > 0 => Some(id.to_string_lossy()),
        _ => None,
    };
    Some(match fluid.filter(|id| id != "minecraft:empty") {
        Some(fluid) => (Some(fluid), amount),
        None => (None, 0),
    })
}

/// The mB a comparator reads.
fn level(data: &Compound) -> u32 {
    match data.get(&CREATIVE.into()) {
        Some(Tag::String(fluid)) if !fluid.to_string_lossy().is_empty() => CAPACITY,
        _ => contents(data).map_or(0, |(_, amount)| amount),
    }
}

/// `ComparatorUtil.fractionToRedstoneLevel`.
fn signal(amount: u32) -> i32 {
    let full = f64::from(amount.min(CAPACITY)) / f64::from(CAPACITY);
    (full * 14.0 + if amount > 0 { 1.0 } else { 0.0 }) as i32
}

/// `IHaveGoggleInformation.containedFluidTooltip`. Each line with its indent; none before the
/// server told the contents.
fn goggle_lines(data: &Compound) -> Vec<(u8, Text)> {
    let Some((fluid, amount)) = contents(data) else {
        return Vec::new();
    };
    let mb = |n: u32, color: &str| {
        let unit = translate("create.generic.unit.millibuckets");
        styled(Text::literal(number(f64::from(n))).append(unit), color)
    };
    let header = (0, translate("create.gui.goggles.fluid_container"));
    let Some(fluid) = fluid else {
        let capacity = translate("create.gui.goggles.fluid_container.capacity");
        return vec![header, (1, styled(capacity, "gray").append(mb(CAPACITY, "gold")))];
    };
    let name = match fluid.as_str() {
        "minecraft:water" => "block.minecraft.water".to_owned(),
        "minecraft:lava" => "block.minecraft.lava".to_owned(),
        _ => format!("fluid.{}", fluid.replacen(':', ".", 1).replace('/', ".")),
    };
    let name = Text::translate_with_fallback(name, &fluid, Vec::new());
    let figure = Text::literal(String::new())
        .append(mb(amount, "gold"))
        .append(styled(Text::literal(" / "), "gray"))
        .append(mb(CAPACITY, "dark_gray"));
    vec![header, (1, styled(name, "gray")), (1, figure)]
}

struct VesselPart;

#[mod_api::sunrise_part]
impl BlockPart for VesselPart {
    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let held = level
            .block_entity([event.pos.x, event.pos.y, event.pos.z])
            .and_then(|entity| level.block_entity_data(entity));
        event.output = signal(held.map_or(0, |data| self::level(&data)));
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for VesselPart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        // Both vessels share the block entity type; the creative one has its fluid's name.
        let nbt = event.entity.nbt();
        let tanks = nbt.get(&FLUIDS.into()).cloned();
        let mut sent = Compound::new();
        sent.insert(FLUIDS.into(), tanks.unwrap_or_else(|| Tag::List([].into_iter().collect())));
        if let Some(fluid) = nbt.get(&CREATIVE.into()) {
            sent.insert(CREATIVE.into(), fluid.clone());
        }
        Some(sent)
    }

    /// The tank fills and drains without telling anybody.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((level, pos, held, full)) = event.subject.with_view(|view| {
            let held = contents(view.nbt()).unwrap_or_default();
            (view.level(), view.position(), held, self::level(view.nbt()))
        }) else {
            return;
        };
        let host = event.subject.host();
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let ours = [FLUID_VESSEL, CREATIVE_FLUID_VESSEL];
        if !state.block().id(&*host).is_some_and(|id| ours.contains(&id)) {
            return;
        }
        let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let place = (dim, pos);
        let was = TOLD.with_borrow(|told| told.get(&place).cloned()).unwrap_or_default();
        let mut now = Told { signal: signal(full), ..was.clone() };
        let due = level.game_time(&*host).is_some_and(|time| time % SYNC_TICKS == 0);
        let send = due && was.sent.as_ref() != Some(&held);
        if send {
            now.sent = Some(held);
        }
        if now == was {
            return;
        }
        let compared = now.signal != was.signal;
        TOLD.with_borrow_mut(|told| told.insert(place, now));
        if compared {
            let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
        }
        if send && let Some(entity) = host.block_entity(level, pos) {
            let _ = entity.sync(host);
        }
    }
}

pub fn register(r: &mut dyn Registrar, kind: &mod_api::BlockEntityTypeKey) {
    let _ = r.block_entity_part(kind, VesselPart);
    #[cfg(not(test))]
    {
        use create::api::goggles::{for_goggles, register_goggle_tooltip};
        let tooltip = register_goggle_tooltip(FLUID_VESSEL, |q, lines| {
            let own = goggle_lines(q.data);
            let any = !own.is_empty();
            lines.extend(own.into_iter().map(|(indent, text)| for_goggles(text, indent)));
            any
        });
        if let Err(error) = tooltip {
            log::error!("the fluid vessel's goggle lines were refused: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tank(fluid: &str, amount: i32) -> Compound {
        let tank = Compound::from([
            ("Fluid".into(), Tag::String(fluid.into())),
            ("Amount".into(), Tag::Int(amount)),
        ]);
        let tanks = [Tag::Compound(tank)].into_iter().collect();
        Compound::from([(FLUIDS.into(), Tag::List(tanks))])
    }

    #[test]
    fn a_vessel_tells_its_contents_and_nothing_it_does_not_know() {
        assert_eq!(contents(&Compound::new()), None);
        assert!(goggle_lines(&Compound::new()).is_empty());
        let water = tank("minecraft:water", 2_500);
        assert_eq!(contents(&water), Some((Some("minecraft:water".into()), 2_500)));
        assert_eq!(goggle_lines(&water).len(), 3);
        for empty in [tank("minecraft:empty", 0), tank("minecraft:water", -4)] {
            assert_eq!(contents(&empty), Some((None, 0)));
            assert_eq!(goggle_lines(&empty).len(), 2);
        }
    }

    #[test]
    fn a_comparator_reads_how_full_it_is() {
        assert_eq!([0, 1, 4_000, 7_999, 8_000, 90_000].map(signal), [0, 1, 8, 14, 15, 15]);
        assert_eq!(level(&tank("minecraft:lava", 300)), 300);
        let creative = |id: &str| Compound::from([(CREATIVE.into(), Tag::String(id.into()))]);
        assert_eq!([level(&creative("minecraft:lava")), level(&creative(""))], [CAPACITY, 0]);
    }
}
