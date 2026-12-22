//! The Liquid Blaze Burner (`LiquidBlazeBurnerBlock`, `LiquidBlazeBurnerBlockEntity`): a blaze
//! burner that also burns fluids. Its heat is its `blaze` property, which Create's basins and fans
//! read on any block; boilers ask through `create::api::boiler`, mechanical arms feed it through
//! `create::api::arms`.

use crate::figures::{self, styled, translate};
use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockPart,
    BlockUpdateFlags, Compound, FLUIDS, FluidKey, Hand, HasAnalogOutputEvent, Host,
    HostBlockStates, HostSide, HostTransaction, ITEM_FLUIDS, Identifier, InteractionResult,
    ItemPlace, ItemStack, LevelHost, LevelRandomHost, LevelRef, LevelSide, ModFluidTanks,
    PlacementSource, Registrar, ServerHost, SoundSource, StateForPlacementEvent, Tag, Text,
    UseItemOnEvent,
};
use std::cell::RefCell;
use std::collections::HashMap;

pub const BLOCK: &str = "createaddition:liquid_blaze_burner";
/// `liquid_blaze_burner_max_heat_capacity`.
const MAX_BURN: i32 = 10_000;
/// `liquid_blaze_burner_max_liquid_capacity`.
const TANK: i32 = 1_000;
/// What a recipe's fluid is burnt by.
const SIP: i32 = 100;
/// How often what goggles show is sent, while it changes.
const SEND_TICKS: i64 = 20;

/// `FuelType`, by its saved ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Fuel {
    #[default]
    None,
    Normal,
    Special,
}

/// What a burner burns, as its block entity saves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Burner {
    pub fuel: Fuel,
    pub left: i32,
    /// Fed a creative blaze cake: it burns for ever.
    pub creative: bool,
}

impl Burner {
    pub fn read(data: &Compound) -> Self {
        let int = |key: &str| match data.get(&key.into()) {
            Some(Tag::Int(v)) => Some(*v),
            _ => None,
        };
        // Before 1.7.2-sunrise.2 the port kept only a time, and whether it was superheated.
        let old = int("BurnTime").filter(|_| int("burnTimeRemaining").is_none());
        let left = int("burnTimeRemaining").or(old).unwrap_or(0).clamp(0, 2 * MAX_BURN);
        let fuel = match (int("fuelLevel"), old) {
            (_, Some(1..)) if flag(data, "Superheated") => Fuel::Special,
            (_, Some(1..)) => Fuel::Normal,
            (Some(1), _) => Fuel::Normal,
            (Some(2), _) => Fuel::Special,
            _ => Fuel::None,
        };
        Self { fuel, left, creative: flag(data, "isCreative") }
    }

    fn fields(self) -> [(&'static str, Option<Tag>); 5] {
        [
            ("fuelLevel", Some(Tag::Int(self.fuel as i32))),
            ("burnTimeRemaining", Some(Tag::Int(self.left))),
            ("isCreative", self.creative.then_some(Tag::Byte(1))),
            ("BurnTime", None),
            ("Superheated", None),
        ]
    }

    /// `getHeatLevelFromFuelType`.
    pub fn heat(self) -> &'static str {
        match self.fuel {
            Fuel::Special => "seething",
            Fuel::Normal if f64::from(self.left) / f64::from(MAX_BURN) < 0.0125 => "fading",
            Fuel::Normal => "kindled",
            Fuel::None => "smouldering",
        }
    }

    /// Whether it burns a sip of the fluid in its tank now (`burningTick`).
    fn sips(self, tank: i32) -> bool {
        tank >= SIP && self.left <= MAX_BURN
    }

    /// Burns a sip of a fluid whose recipe burns a bucket for `burn_time`.
    fn sip(&mut self, burn_time: u32, superheated: bool) {
        let fuel = if superheated { Fuel::Special } else { Fuel::Normal };
        let ticks = i32::try_from(burn_time / 10).unwrap_or(MAX_BURN);
        self.left = if self.fuel == fuel { self.left.saturating_add(ticks) } else { ticks };
        self.fuel = fuel;
    }

    /// One tick's burning (`tick`): true when it changed fuel, and its heat with it.
    fn burn(&mut self) -> bool {
        if self.creative {
            return false;
        }
        self.left = (self.left - 1).max(0);
        if self.left > 0 {
            return false;
        }
        if self.fuel == Fuel::Special {
            *self = Self { fuel: Fuel::Normal, left: MAX_BURN / 2, creative: false };
        } else {
            self.fuel = Fuel::None;
        }
        true
    }

    /// `tryUpdateFuel`: with `item`'s fuel in, or none when it isn't taken. A hand may
    /// `overflow` it; an arm may not.
    pub fn fed(self, item: (Fuel, i32), overflow: bool) -> Option<Self> {
        let (fuel, mut ticks) = item;
        if self.creative
            || fuel == Fuel::None
            || fuel < self.fuel
            || (self.fuel == Fuel::Special && self.left > 20)
        {
            return None;
        }
        if fuel == self.fuel {
            let sum = self.left.saturating_add(ticks);
            if sum > MAX_BURN && !overflow {
                return None;
            }
            ticks = sum.clamp(0, MAX_BURN);
        }
        Some(Self { fuel, left: ticks, creative: false })
    }
}

/// `HeatLevel.nextActiveLevel`, past `fading`, as a creative blaze cake turns it.
pub fn next_creative_heat(heat: &str) -> &'static str {
    match heat {
        "smouldering" | "fading" => "kindled",
        "kindled" => "seething",
        _ => "smouldering",
    }
}

/// `getAnalogOutputSignal`.
pub fn comparator(heat: &str) -> i32 {
    match heat {
        "fading" => 1,
        "kindled" => 2,
        "seething" => 3,
        _ => 0,
    }
}

fn flag(data: &Compound, key: &str) -> bool {
    matches!(data.get(&key.into()), Some(Tag::Byte(b)) if *b != 0)
}

/// The fluid the tank saves: its id and amount.
fn tank(data: &Compound) -> Option<(String, i32)> {
    let Some(Tag::List(list)) = data.get(&"fluids".into()) else {
        return None;
    };
    let Some(Tag::Compound(entry)) = list.first() else {
        return None;
    };
    match (entry.get(&"Fluid".into()), entry.get(&"Amount".into())) {
        (Some(Tag::String(id)), Some(Tag::Int(amount))) if *amount > 0 => {
            Some((id.to_string_lossy(), *amount))
        }
        _ => None,
    }
}

/// `addToGoggleTooltip`: Create's lines for a tank (`containedFluidTooltip`), then the time left.
/// Each line with its indent.
pub fn goggle_lines(data: &Compound, fluid_name: impl Fn(&str) -> String) -> Vec<(u8, Text)> {
    let mb = || translate("create.generic.unit.millibuckets");
    let mut lines = vec![(0, translate("create.gui.goggles.fluid_container"))];
    match tank(data) {
        Some((id, amount)) => {
            lines.push((1, styled(Text::literal(fluid_name(&id)), "gray")));
            lines.push((
                1,
                Text::literal("")
                    .append(styled(Text::literal(amount.to_string()).append(mb()), "gold"))
                    .append(styled(Text::literal(" / "), "gray"))
                    .append(styled(Text::literal(TANK.to_string()).append(mb()), "dark_gray")),
            ));
        }
        None => lines.push((
            1,
            Text::literal("")
                .append(styled(translate("create.gui.goggles.fluid_container.capacity"), "gray"))
                .append(styled(Text::literal(TANK.to_string()).append(mb()), "gold")),
        )),
    }
    let left = Burner::read(data).left;
    if left > 20 {
        lines.push((
            1,
            Text::literal("")
                .append(styled(
                    translate("createaddition.tooltip.liquid_burning.time_remaining"),
                    "gray",
                ))
                .append(styled(
                    Text::literal(format!(" {}", figures::time(left.into()))),
                    "aqua",
                )),
        ));
    }
    lines
}

type Place = (String, [i32; 3]);

thread_local! {
    /// What goggles were last sent of each burner: its fluid's amount and its time left.
    static SENT: RefCell<HashMap<Place, (i32, i32)>> = RefCell::new(HashMap::new());
}

pub fn forget() {
    SENT.with_borrow_mut(HashMap::clear);
}

fn item_tagged(host: &dyn Host, stack: &ItemStack, tag: &str) -> bool {
    Identifier::parse(tag)
        .ok()
        .and_then(|t| host.tags().key(&t))
        .is_some_and(|t| host.tags().is_in_tag(stack.item(), t.typed()) == Some(true))
}

/// What an item burns as here, and for how long.
fn item_fuel(host: &dyn Host, stack: &ItemStack) -> (Fuel, i32) {
    if item_tagged(host, stack, "create:blaze_burner_fuel/special") {
        return (Fuel::Special, 3_200);
    }
    match host.item_burn_time(stack.item()) {
        Some(ticks) if ticks > 0 => (Fuel::Normal, ticks),
        _ if item_tagged(host, stack, "create:blaze_burner_fuel/regular") => (Fuel::Normal, 1_600),
        _ => (Fuel::None, 0),
    }
}

/// How long a bucket of `fluid` burns, and whether superheated.
fn fluid_fuel(host: &dyn Host, fluid: FluidKey) -> Option<(u32, bool)> {
    crate::lookup_liquid_fuel(Some(fluid), fluid.id(host))
}

/// The heat the block at `pos` shows.
fn heat_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<&'static str> {
    let state = level.block_state(host, pos)?;
    let facts = host.block_states();
    let heat = state.property(&facts, "blaze").ok().flatten()?;
    ["none", "smouldering", "fading", "kindled", "seething"]
        .into_iter()
        .find(|h| *h == heat)
}

/// `setBlockHeat`: true when it changed.
fn set_heat(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], heat: &str) -> bool {
    if heat_at(host, level, pos) == Some(heat) {
        return false;
    }
    let next = level.block_state(&*host, pos).and_then(|state| {
        let facts = host.block_states();
        state.with(&facts, "blaze", heat).ok()
    });
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    next.is_some_and(|next| level.set_block(host, pos, next, flags).is_ok())
}

fn sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], id: &str, pitch: f32) {
    // Upstream draws the volume from 0.125 to 0.25 and the pitch 0.125 about this one.
    let _ = level.play_sound(host, id, crate::center(pos), SoundSource::Blocks, 0.1875, pitch, None);
}

/// The sounds of a new helping, and the heat it burns at.
fn flare(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], heat: &str) {
    sound(host, level, pos, "minecraft:entity.blaze.shoot", 0.625);
    if set_heat(host, level, pos, heat) {
        sound(host, level, pos, "minecraft:entity.blaze.ambient", 1.025);
    }
}

fn store(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], burner: Burner) -> bool {
    let Some(be) = host.block_entity(level, pos) else {
        return false;
    };
    let data = burner
        .fields()
        .into_iter()
        .filter_map(|(k, v)| Some((k.into(), v?)))
        .collect::<Compound>();
    be.merge_data(host, data).is_ok()
}

/// The container left when one of `stack`, a fluid container, is emptied into the burner's tank
/// (`tryEmptyFluidContainer`), or none when it isn't one, burns nothing or doesn't fit.
fn empty_container(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: &ItemStack,
) -> Option<Option<ItemStack>> {
    let one = stack.clone().split(1).taken?;
    let tank = level.capability(host, &FLUIDS, pos, None)?;
    let (_, (first, changed)) = host
        .scratch_slots(one, |host, tx, copy| {
            let copy = ItemPlace::OneByOne(Box::new(copy.clone()));
            let item = copy.capability(host, &ITEM_FLUIDS).ok_or(())?;
            let fluid = (0..item.size(host))
                .find_map(|i| item.resource(host, i).map(|r| (i, r)))
                .ok_or(())?;
            let (index, fluid) = fluid;
            let key = fluid.fluid().key().ok_or(())?;
            fluid_fuel(&*host, key).ok_or(())?;
            let held = item.amount(host, index);
            let taken = tank.insert(host, tx, &fluid, held).map_err(|_| ())?;
            let given = item.extract(host, tx, &fluid, taken).map_err(|_| ())?;
            (taken > 0 && given == taken).then_some(()).ok_or(())
        })
        .ok()?;
    let _ = level.play_sound(
        host,
        "minecraft:item.bucket.empty",
        crate::center(pos),
        SoundSource::Blocks,
        0.1875,
        0.625,
        None,
    );
    Some(first.or(changed))
}

/// `tryInsert`: feeds one of `stack` in. None when it isn't taken, else what is left of the one.
fn insert(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: &ItemStack,
    overflow: bool,
) -> Option<Option<ItemStack>> {
    let data = host.block_entity(level, pos)?.data(&*host)?;
    let burner = Burner::read(&data);
    if stack.item().id(&*host) == Some("create:creative_blaze_cake") {
        let heat = next_creative_heat(heat_at(host, level, pos)?);
        if !store(host, level, pos, Burner { creative: true, ..Burner::default() }) {
            return None;
        }
        sound(host, level, pos, "minecraft:entity.blaze.shoot", 0.625);
        set_heat(host, level, pos, heat);
        return Some(None);
    }
    if !burner.creative
        && let Some(left) = empty_container(host, level, pos, stack)
    {
        return Some(left);
    }
    let fed = burner.fed(item_fuel(&*host, stack), overflow)?;
    let left = host.item_crafting_remainder(stack);
    if !store(host, level, pos, fed) {
        return None;
    }
    flare(host, level, pos, fed.heat());
    Some(left)
}

struct BurnerPart;

#[mod_api::sunrise_part]
impl BlockPart for BurnerPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let PlacementSource::Player { yaw, .. } = event.context.source else {
            return None;
        };
        let quarter = ((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize;
        let facing = ["north", "east", "south", "west"][quarter];
        level.state_with_property(event.state, "facing", facing).map(Some)
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let heat = {
            let facts = level.block_states();
            event.state.property(&facts, "blaze").ok().flatten().map(str::to_owned)
        };
        event.output = comparator(heat.as_deref().unwrap_or("none"));
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        let pos = click.pos;
        let be = host.block_entity(level, pos)?;
        let goggles = flag(&be.data(&*host)?, "Goggles");
        let Some(stack) = click.stack else {
            // An empty hand takes its goggles off.
            if !goggles || click.hand != Hand::Main {
                return None;
            }
            be.merge_data(host, Compound::from([("Goggles".into(), Tag::Byte(0))])).ok()?;
            return Some(InteractionResult::Success);
        };
        if stack.item().id(&*host) == Some("create:goggles") {
            if goggles {
                return None;
            }
            be.merge_data(host, Compound::from([("Goggles".into(), Tag::Byte(1))])).ok()?;
            return Some(InteractionResult::Success);
        }
        let left = insert(host, level, pos, stack, true)?;
        if player.is_creative(&*host) != Some(true) {
            let _ = crate::held::use_one(host, player, click.hand);
            if let Some(left) = left {
                let _ = player.give_stack(host, left);
            }
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for BurnerPart {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        crate::burner_draw::submit(host, event);
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, data)) = event
            .subject
            .with_view(|v| (v.position(), v.level(), v.nbt().clone()))
        else {
            return;
        };
        let before = Burner::read(&data);
        let mut burner = before;
        let fluid = tank(&data);
        let host = event.subject.host();
        let mut fed = false;
        if let Some((_, amount)) = &fluid
            && burner.sips(*amount)
            && let Some(cap) = level.capability(host, &FLUIDS, pos, None)
            && let Some(resource) = cap.resource(host, 0)
            && let Some(key) = resource.fluid().key()
            && let Some((ticks, superheated)) = fluid_fuel(&*host, key)
            && host
                .transaction(|host, tx| {
                    match cap.extract_at(host, tx, 0, &resource, SIP as u32) {
                        Ok(took) if took == SIP as u32 => Ok(()),
                        _ => Err(()),
                    }
                })
                .is_ok()
        {
            burner.sip(ticks, superheated);
            fed = true;
        }
        if fed {
            flare(host, level, pos, burner.heat());
        }
        if burner.burn() {
            set_heat(host, level, pos, burner.heat());
        }
        if burner != before {
            event.subject.with_view(|mut v| {
                for (key, value) in burner.fields() {
                    v.set_nbt(key.into(), value);
                }
            });
        }

        let host = event.subject.host();
        let now = level.game_time(&*host).unwrap_or(0);
        if (now + i64::from(pos[0]) + i64::from(pos[2])).rem_euclid(SEND_TICKS) == 0
            && let Some(dim) = level.dimension().id(&*host).map(str::to_owned)
        {
            let shown = (fluid.map_or(0, |f| f.1), burner.left);
            if SENT.with_borrow_mut(|s| s.insert((dim, pos), shown)) != Some(shown) {
                let _ = level.send_block_updated(host, pos);
            }
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let data = event.entity.nbt();
        let keys = ["fluids", "fuelLevel", "burnTimeRemaining", "isCreative", "Goggles", "TrainHat"];
        Some(
            keys.into_iter()
                .filter_map(|k| Some((k.into(), data.get(&k.into())?.clone())))
                .collect(),
        )
    }
}

pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(BLOCK);
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![TANK];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    r.block_fluids(&block, tanks);
    let entity = r.block_entity_type("liquid_blaze_burner").blocks(&[BLOCK]).build();
    if let Err(e) = r.block_entity_part(&entity, BurnerPart) {
        log::error!("the liquid blaze burner's part was refused: {e:?}");
    }
    #[cfg(not(test))]
    with_create();
}

#[cfg(not(test))]
fn with_create() {
    use create::api::arms::{InteractionPoint, Point, Transfer, register_point};
    use create::api::{boiler, goggles};

    /// `tryInsert` as an arm's `BlazeBurnerPoint` asks it. What a simulated fluid container
    /// leaves is told only for buckets, whose fluid the item names.
    fn give(transfer: Transfer<'_>, point: Point, stack: ItemStack) -> Option<ItemStack> {
        match transfer {
            Transfer::Commit(host) => {
                match insert(host, point.level, point.pos, &stack, false) {
                    None => Some(stack),
                    Some(left) => {
                        let rest = stack.shrink(1);
                        if let (Some(_), Some(left)) = (&rest, &left)
                            && let Some(level) = Some(point.level)
                        {
                            // The rest of the stack stays in the claw: the container drops.
                            let _ = level.pop_resource(host, point.pos, left.clone());
                            return rest;
                        }
                        rest.or(left)
                    }
                }
            }
            Transfer::Simulate(host) => {
                if takes(host, point, &stack) { stack.shrink(1) } else { Some(stack) }
            }
        }
    }

    fn takes(host: &dyn ServerHost, point: Point, stack: &ItemStack) -> bool {
        let Some(data) = host.block_entity(point.level, point.pos).and_then(|be| be.data(host))
        else {
            return false;
        };
        if stack.item().id(host) == Some("create:creative_blaze_cake") {
            return true;
        }
        let burner = Burner::read(&data);
        if !burner.creative
            && let Some(fluid) = stack.item().bucket_fluid(&host.block_states())
            && fluid_fuel(host, fluid).is_some()
            && tank(&data).is_none()
        {
            return true;
        }
        burner.fed(item_fuel(host, stack), false).is_some()
    }

    if let Err(e) = boiler::register_heater(BLOCK, boiler::blaze_burner) {
        log::error!("the liquid blaze burner's boiler heat was refused: {e}");
    }
    if let Err(e) = register_point(BLOCK, InteractionPoint::new(|_, _| true, give)) {
        log::error!("the liquid blaze burner's arm point was refused: {e}");
    }
    if let Err(e) = goggles::register_goggle_tooltip(BLOCK, |q, lines| {
        lines.extend(
            goggle_lines(q.data, |id| q.host().fluid_name(id))
                .into_iter()
                .map(|(indent, text)| goggles::for_goggles(text, indent)),
        );
        true
    }) {
        log::error!("the liquid blaze burner's goggle lines were refused: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn burning(fuel: Fuel, left: i32) -> Burner {
        Burner { fuel, left, creative: false }
    }

    fn saved(burner: Burner) -> Compound {
        burner.fields().into_iter().filter_map(|(k, v)| Some((k.into(), v?))).collect()
    }

    #[test]
    fn a_burner_saves_under_upstreams_keys_and_reads_what_the_port_saved_before() {
        for burner in [
            Burner::default(),
            burning(Fuel::Normal, 812),
            burning(Fuel::Special, 3_200),
            Burner { creative: true, ..Burner::default() },
        ] {
            assert_eq!(Burner::read(&saved(burner)), burner);
        }
        assert_eq!(saved(burning(Fuel::Special, 5))[&"fuelLevel".into()], Tag::Int(2));
        let old = |superheated| {
            Compound::from([
                ("BurnTime".into(), Tag::Int(48)),
                ("Superheated".into(), Tag::Byte(superheated)),
            ])
        };
        assert_eq!(Burner::read(&old(1)), burning(Fuel::Special, 48));
        assert_eq!(Burner::read(&old(0)), burning(Fuel::Normal, 48));
        // A broken save burns neither backwards nor for ever.
        let bad = Compound::from([("burnTimeRemaining".into(), Tag::Int(-5))]);
        assert_eq!(Burner::read(&bad), Burner::default());
    }

    #[test]
    fn a_sip_adds_to_its_own_fuel_and_replaces_another() {
        let mut b = burning(Fuel::Normal, 50);
        b.sip(4_800, false);
        assert_eq!(b, burning(Fuel::Normal, 530));
        b.sip(4_800, true);
        assert_eq!(b, burning(Fuel::Special, 480));
        assert_eq!(b.heat(), "seething");
        assert!(!b.sips(99) && b.sips(100));
        assert!(burning(Fuel::Normal, 10_000).sips(100));
        assert!(!burning(Fuel::Normal, 10_001).sips(100));
    }

    /// The tank held 4,000 mB before. The game keeps what a tank holds above its size, and lets
    /// none in until there is room.
    #[test]
    fn a_tank_filled_past_todays_size_is_burnt_down() {
        let held = |amount| {
            Compound::from([(
                "fluids".into(),
                Tag::List(vec![Tag::Compound(Compound::from([
                    ("Fluid".into(), Tag::String("createaddition:bioethanol".into())),
                    ("Amount".into(), Tag::Int(amount)),
                ]))]),
            )])
        };
        let (mut amount, mut sips) = (4_000, 0);
        let mut b = Burner::default();
        while let Some((_, left)) = tank(&held(amount)) {
            assert_eq!(left, amount);
            assert!(b.sips(left), "{left} mB");
            b.sip(4_800, false);
            amount -= SIP;
            sips += 1;
            b.left = 0;
        }
        assert_eq!(sips, 40);
        let lines = format!("{:?}", goggle_lines(&held(3_500), |id| id.to_owned()));
        assert!(lines.contains("3500"));
    }

    #[test]
    fn a_superheated_burner_cools_to_a_kindled_one_then_smoulders() {
        let mut b = burning(Fuel::Special, 2);
        assert!(!b.burn());
        assert!(b.burn());
        assert_eq!((b, b.heat()), (burning(Fuel::Normal, 5_000), "kindled"));
        b.left = 1;
        assert!(b.burn());
        assert_eq!((b, b.heat()), (Burner::default(), "smouldering"));
        assert_eq!(burning(Fuel::Normal, 124).heat(), "fading");
        assert_eq!(burning(Fuel::Normal, 125).heat(), "kindled");
        let mut creative = Burner { creative: true, ..Burner::default() };
        assert!(!creative.burn());
    }

    #[test]
    fn items_feed_it_as_they_feed_creates_burner() {
        let coal = (Fuel::Normal, 1_600);
        let cake = (Fuel::Special, 3_200);
        let cold = Burner::default();
        assert_eq!(cold.fed(coal, false), Some(burning(Fuel::Normal, 1_600)));
        assert_eq!(cold.fed((Fuel::None, 0), true), None);
        let full = burning(Fuel::Normal, 9_000);
        assert_eq!(full.fed(coal, false), None, "an arm doesn't waste fuel");
        assert_eq!(full.fed(coal, true), Some(burning(Fuel::Normal, 10_000)));
        assert_eq!(full.fed(cake, false), Some(burning(Fuel::Special, 3_200)));
        let hot = burning(Fuel::Special, 21);
        assert_eq!(hot.fed(cake, true), None);
        assert_eq!(hot.fed(coal, true), None);
        assert_eq!(burning(Fuel::Special, 20).fed(cake, true), Some(burning(Fuel::Special, 3_220)));
        assert_eq!(Burner { creative: true, ..cold }.fed(coal, true), None);
    }

    #[test]
    fn heat_drives_the_comparator_and_a_creative_cake_turns_it() {
        let heats = ["none", "smouldering", "fading", "kindled", "seething"];
        assert_eq!(heats.map(comparator), [0, 0, 1, 2, 3]);
        assert_eq!(next_creative_heat("smouldering"), "kindled");
        assert_eq!(next_creative_heat("kindled"), "seething");
        assert_eq!(next_creative_heat("seething"), "smouldering");
    }

    #[test]
    fn the_block_declares_the_heats_the_burner_sets_and_their_light() {
        let json = include_str!("../data/createaddition/sunrise/block/liquid_blaze_burner.json");
        let json: mod_api::serde_json::Value = mod_api::serde_json::from_str(json).unwrap();
        let values = json["state_properties"]["blaze"]["values"].as_array().unwrap();
        for burner in [
            Burner::default(),
            burning(Fuel::Normal, 1),
            burning(Fuel::Normal, 1_000),
            burning(Fuel::Special, 1),
        ] {
            assert!(values.iter().any(|v| v == burner.heat()), "{}", burner.heat());
        }
        let light = &json["state_light"]["values"];
        assert_eq!((&light["smouldering"], &light["seething"]), (&8.into(), &15.into()));
        assert!(json["properties"].get("light").is_none());
    }

    #[test]
    fn goggles_show_the_tank_and_the_time_left() {
        let lines = |data: &Compound| {
            goggle_lines(data, |id| id.to_owned())
                .iter()
                .map(|(_, t)| format!("{t:?}"))
                .collect::<Vec<_>>()
        };
        let empty = lines(&Compound::new());
        assert_eq!(empty.len(), 2);
        assert!(empty[1].contains("fluid_container.capacity") && empty[1].contains("1000"));
        let mut data = saved(burning(Fuel::Normal, 400));
        data.insert(
            "fluids".into(),
            Tag::List(vec![Tag::Compound(Compound::from([
                ("Fluid".into(), Tag::String("createaddition:seed_oil".into())),
                ("Amount".into(), Tag::Int(300)),
            ]))]),
        );
        let full = lines(&data);
        assert_eq!(full.len(), 4);
        assert!(full[1].contains("createaddition:seed_oil") && full[2].contains("300"));
        assert!(full[3].contains("time_remaining") && full[3].contains("20s"));
    }
}
