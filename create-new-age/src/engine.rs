//! Create: New Age's machines and their figures; how energy and heat move is in `power` and `heat`.

use mod_api::Direction;
use std::collections::{BTreeMap, HashMap};

/// Custom recipe type declared by Create: New Age.
pub const CNA_RECIPE_TYPE: &str = "create_new_age:energising";

/// Default `suToEnergy` ratio in `CNAConfig` (`15 / 512`).
pub const SU_TO_ENERGY: f64 = 0.029296875;

/// Default plain stress impact per RPM of a Generator Coil (`CNABlocks.GENERATOR_COIL`).
pub const GENERATOR_PLAIN_IMPACT: f32 = 24.0;

/// Wire tiers (`WireType` in Create: New Age).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WireTier {
    Copper,
    OverchargedIron,
    OverchargedGolden,
    OverchargedDiamond,
}

impl WireTier {
    pub fn from_item(item_id: &str) -> Option<Self> {
        match item_id {
            "create_new_age:copper_wire" => Some(Self::Copper),
            "create_new_age:overcharged_iron_wire" => Some(Self::OverchargedIron),
            "create_new_age:overcharged_golden_wire" => Some(Self::OverchargedGolden),
            "create_new_age:overcharged_diamond_wire" => Some(Self::OverchargedDiamond),
            _ => None,
        }
    }

    pub fn item_id(self) -> &'static str {
        match self {
            Self::Copper => "create_new_age:copper_wire",
            Self::OverchargedIron => "create_new_age:overcharged_iron_wire",
            Self::OverchargedGolden => "create_new_age:overcharged_golden_wire",
            Self::OverchargedDiamond => "create_new_age:overcharged_diamond_wire",
        }
    }

    pub fn wire_block_id(self) -> &'static str {
        match self {
            Self::Copper => "create_new_age:copper_wire_block",
            Self::OverchargedIron => "create_new_age:overcharged_iron_wire_block",
            Self::OverchargedGolden => "create_new_age:overcharged_golden_wire_block",
            Self::OverchargedDiamond => "create_new_age:overcharged_diamond_wire_block",
        }
    }

    pub fn max_transfer_fe(self) -> u64 {
        match self {
            Self::Copper => 1_024,
            Self::OverchargedIron => 2_048,
            Self::OverchargedGolden => 4_096,
            Self::OverchargedDiamond => 8_192,
        }
    }

    pub fn max_length(self) -> i32 {
        16
    }
}

/// Role of a tracked block in Create: New Age's energy, heat, or nuclear networks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineKind {
    GeneratorCoil,
    CarbonBrushes,
    ElectricalConnector,
    BasicEnergiser,
    AdvancedEnergiser,
    ReinforcedEnergiser,
    BasicMotor,
    AdvancedMotor,
    ReinforcedMotor,
    StreetLight,
    StirlingEngine,
    BasicSolarPlate,
    AdvancedSolarPlate,
    HeatPipe,
    HeatPump,
    Heater,
    ReactorFuelAcceptor,
    ReactorHeatVent,
    ReactorRod,
}

impl MachineKind {
    pub const ALL: [Self; 19] = [
        Self::GeneratorCoil,
        Self::CarbonBrushes,
        Self::ElectricalConnector,
        Self::BasicEnergiser,
        Self::AdvancedEnergiser,
        Self::ReinforcedEnergiser,
        Self::BasicMotor,
        Self::AdvancedMotor,
        Self::ReinforcedMotor,
        Self::StreetLight,
        Self::StirlingEngine,
        Self::BasicSolarPlate,
        Self::AdvancedSolarPlate,
        Self::HeatPipe,
        Self::HeatPump,
        Self::Heater,
        Self::ReactorFuelAcceptor,
        Self::ReactorHeatVent,
        Self::ReactorRod,
    ];

    pub fn from_block_id(id: &str) -> Option<Self> {
        // Asked of every block that changes in the world.
        id.starts_with("create_new_age:")
            .then(|| Self::ALL.into_iter().find(|kind| kind.block_id() == id))?
    }

    pub fn block_id(self) -> &'static str {
        match self {
            Self::GeneratorCoil => "create_new_age:generator_coil",
            Self::CarbonBrushes => "create_new_age:carbon_brushes",
            Self::ElectricalConnector => "create_new_age:electrical_connector",
            Self::BasicEnergiser => "create_new_age:basic_energiser",
            Self::AdvancedEnergiser => "create_new_age:advanced_energiser",
            Self::ReinforcedEnergiser => "create_new_age:reinforced_energiser",
            Self::BasicMotor => "create_new_age:basic_motor",
            Self::AdvancedMotor => "create_new_age:advanced_motor",
            Self::ReinforcedMotor => "create_new_age:reinforced_motor",
            Self::StreetLight => "create_new_age:street_light",
            Self::StirlingEngine => "create_new_age:stirling_engine",
            Self::BasicSolarPlate => "create_new_age:basic_solar_heating_plate",
            Self::AdvancedSolarPlate => "create_new_age:advanced_solar_heating_plate",
            Self::HeatPipe => "create_new_age:heat_pipe",
            Self::HeatPump => "create_new_age:heat_pump",
            Self::Heater => "create_new_age:heater",
            Self::ReactorFuelAcceptor => "create_new_age:reactor_fuel_acceptor",
            Self::ReactorHeatVent => "create_new_age:reactor_heat_vent",
            Self::ReactorRod => "create_new_age:reactor_rod",
        }
    }

    pub fn is_motor(self) -> bool {
        matches!(
            self,
            Self::BasicMotor | Self::AdvancedMotor | Self::ReinforcedMotor
        )
    }

    pub fn is_energiser(self) -> bool {
        matches!(
            self,
            Self::BasicEnergiser | Self::AdvancedEnergiser | Self::ReinforcedEnergiser
        )
    }

    /// `(max_rpm, total_stress_su)` for New Age electric motors (`CNAConfig` defaults).
    pub fn motor_spec(self) -> Option<(i32, f32)> {
        match self {
            Self::BasicMotor => Some((128, 512.0)),
            Self::AdvancedMotor => Some((256, 2_048.0)),
            Self::ReinforcedMotor => Some((256, 8_192.0)),
            _ => None,
        }
    }

    /// FE/t charged by an Energiser at `rpm` (`4^tier * floor(|rpm| * 0.1)`).
    pub fn energiser_rate_at(self, rpm: f32) -> u64 {
        if rpm.abs() < 1.0 {
            return 0;
        }
        let strength = match self {
            Self::BasicEnergiser => 4_u64,
            Self::AdvancedEnergiser => 16_u64,
            Self::ReinforcedEnergiser => 64_u64,
            _ => return 0,
        };
        let steps = (f64::from(rpm.abs()) * 0.1).floor() as u64;
        strength * steps
    }

    /// Whether wires join to it (`AbstractElectricalConnector`).
    pub fn is_wired(self) -> bool {
        matches!(self, Self::ElectricalConnector | Self::StreetLight)
    }

    /// Whether it gives its energy to others (`supportsExtraction`).
    pub fn gives(self) -> bool {
        self == Self::CarbonBrushes || self.is_energiser()
    }

    /// Whether it takes energy in (`supportsInsertion`).
    pub fn takes(self) -> bool {
        self.is_motor() || self.is_energiser() || self == Self::StreetLight
    }

    pub fn has_energy_buffer(self) -> bool {
        self.energy_capacity() > 0
    }

    pub fn is_heat_node(self) -> bool {
        matches!(
            self,
            Self::BasicSolarPlate
                | Self::AdvancedSolarPlate
                | Self::HeatPipe
                | Self::HeatPump
                | Self::Heater
                | Self::ReactorHeatVent
                | Self::ReactorRod
                | Self::StirlingEngine
        )
    }

    /// What it holds, in FE (the config's defaults). Brushes hold twenty times what they gave
    /// last, and connectors only what another mod's block pushed into them this tick.
    pub fn energy_capacity(self) -> u64 {
        match self {
            Self::CarbonBrushes => 1_000_000,
            Self::ElectricalConnector => 8_192,
            Self::BasicEnergiser => 10_000,
            Self::AdvancedEnergiser => 100_000,
            Self::ReinforcedEnergiser => 1_000_000,
            Self::BasicMotor => 16_000,
            Self::AdvancedMotor => 64_000,
            Self::ReinforcedMotor => 128_000,
            Self::StreetLight => 10_000,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MachineNode {
    pub kind: MachineKind,
    /// Its state when it was last read.
    pub state: Option<mod_api::BlockState>,
    /// Its chunk is loaded; nothing happens otherwise.
    pub loaded: bool,
    pub facing: Option<Direction>,
    /// The axis a coil turns about.
    pub axis: Option<u8>,
    pub stored_fe: u64,
    pub last_synced_fe: u64,
    /// What a coil makes this tick, or brushes gave last.
    pub makes: u64,
    /// The strength of the magnets around a coil.
    pub magnets: u32,
    pub heat: f32,
    /// What goggles tell beside its heat: what it makes, pumps or draws, a second.
    pub figure: f32,
    pub fuel: i32,
    /// Whether a rod shows as working.
    pub working: bool,
    pub target_rpm: i32,
    /// The speed a motor or engine gives, and a motor's stress capacity (SU) and FE a tick.
    pub turns: i32,
    pub stress: f32,
    pub used: u64,
    /// The redstone signal at a motor, and whether it runs with one instead of without.
    pub signal: bool,
    pub wants_signal: bool,
    /// A connector's mode is *Pull*.
    pub pulls: bool,
    pub desired_light: u8,
    /// The light an older save kept here, until it is set on the value box.
    pub old_light: Option<u8>,
    pub ext_mult: f32,
    pub extra_energy_cap: u64,
    /// What an Energiser put into an item this tick, while it has one.
    pub charging: Option<u64>,
    /// An Energiser's charge towards the item on the belt or depot below it
    /// (`EnergiserBehaviour.charged`).
    pub belt_charged: u64,
    /// What that item needs (`needed`): an energising recipe's cost times the item's count,
    /// or an FE item's capacity.
    pub belt_needed: u64,
    /// Ticks since the belt last asked (`sinceUpdate`); the charge goes back after
    /// [`BELT_TIMEOUT_TICKS`] without one.
    pub belt_since_update: u32,
    /// Whether it is filling an FE item (`capacitorMode`) rather than running a recipe.
    pub belt_capacitor: bool,
}

impl MachineNode {
    pub fn new(kind: MachineKind) -> Self {
        let target_rpm = if kind.is_motor() {
            16
        } else {
            0
        };
        Self {
            kind,
            state: None,
            loaded: false,
            facing: None,
            axis: None,
            stored_fe: 0,
            last_synced_fe: 0,
            makes: 0,
            magnets: 0,
            heat: 0.0,
            figure: 0.0,
            fuel: 0,
            working: false,
            target_rpm,
            turns: 0,
            stress: 0.0,
            used: 0,
            signal: false,
            wants_signal: false,
            pulls: false,
            desired_light: 15,
            old_light: None,
            ext_mult: 1.0,
            extra_energy_cap: 0,
            charging: None,
            belt_charged: 0,
            belt_needed: 0,
            belt_since_update: 0,
            belt_capacitor: false,
        }
    }

    pub fn capacity(&self) -> u64 {
        self.kind.energy_capacity() + self.extra_energy_cap
    }

    /// Sets a motor's speed, within what it can turn at.
    pub fn set_target(&mut self, rpm: i32) {
        let most = self.kind.motor_spec().map_or(0, |(most, _)| most);
        self.target_rpm = rpm.clamp(-most, most);
    }

    /// Takes up what others put into or took from the block's own energy store, which holds
    /// `current`, since it was written.
    pub fn take_buffer(&mut self, current: u64) {
        let put = current.saturating_sub(self.last_synced_fe);
        let taken = self.last_synced_fe.saturating_sub(current);
        self.stored_fe = (self.stored_fe + put).min(self.capacity()).saturating_sub(taken);
        self.last_synced_fe = current;
    }

    /// What the block's own energy store is to hold now, if that isn't what it holds. A motor
    /// with an extension holds more than its store can.
    pub fn give_buffer(&mut self) -> Option<u64> {
        let fe = self.stored_fe.min(self.kind.energy_capacity());
        (std::mem::replace(&mut self.last_synced_fe, fe) != fe).then_some(fe)
    }

    /// Marks the belt as having just asked (`sinceUpdate = 10`).
    pub fn belt_touch(&mut self) {
        self.belt_since_update = BELT_TIMEOUT_TICKS;
    }

    /// Forgets the item being charged, keeping none of its charge.
    pub fn belt_reset(&mut self) {
        self.belt_charged = 0;
        self.belt_needed = 0;
        self.belt_since_update = 0;
        self.belt_capacitor = false;
    }

    /// Takes up to `rate` FE from the buffer into the belt charge, as `EnergiserBehaviour.tick`
    /// extracts `min(eSpeed, needed - charged)`. Returns how much moved.
    pub fn belt_extract(&mut self, rate: u64) -> u64 {
        let want = rate.min(self.belt_needed.saturating_sub(self.belt_charged));
        let moved = self.stored_fe.min(want);
        self.stored_fe -= moved;
        self.belt_charged = self.belt_charged.saturating_add(moved);
        self.charging = Some(moved);
        moved
    }

    /// A tick without the belt asking: `Some(charge)` once it has been away
    /// [`BELT_TIMEOUT_TICKS`], to go back to the buffer (`internalInsert`). An FE item being
    /// filled keeps its energy, so none goes back for it.
    pub fn belt_idle_tick(&mut self) -> Option<u64> {
        if self.belt_needed == 0 {
            return None;
        }
        self.belt_since_update = self.belt_since_update.saturating_sub(1);
        if self.belt_since_update > 0 {
            return None;
        }
        let refund = if self.belt_capacitor {
            0
        } else {
            self.belt_charged
        };
        self.belt_reset();
        Some(refund)
    }
}

/// Ticks an Energiser keeps its belt charge after the belt stops asking
/// (`EnergiserBehaviour.sinceUpdate = 10`).
pub const BELT_TIMEOUT_TICKS: u32 = 10;

/// What an Energiser shows after moving `moved` FE into the FE item it fills
/// (`EnergiserBehaviour.itemHeld`, capacitor mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapacitorAfter {
    /// The item still has room: its new charge of its capacity.
    Charging { charged: u64, needed: u64 },
    /// The item is full: the machine is reset and its particles shown.
    Full,
}

/// Whether an FE item became full from a charge. Either way the charged item is the one the
/// belt must get back: a full item is not dropped, or the energy just moved into it is lost.
pub fn capacitor_after(stored: u64, moved: u64, capacity: u64) -> CapacitorAfter {
    let charged = stored.saturating_add(moved);
    if charged >= capacity {
        CapacitorAfter::Full
    } else {
        CapacitorAfter::Charging {
            charged,
            needed: capacity,
        }
    }
}

/// What an Energiser does with an item arriving on a belt or depot
/// (`EnergiserBehaviour.itemEnter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnergiserEnter {
    /// Let it go by.
    Pass,
    /// Hold it and fill it as an FE item (`capacitorMode`), from `stored` of `capacity`.
    Charge { stored: u64, capacity: u64 },
    /// Hold it while the energising recipe costing `cost` FE runs.
    Energise { cost: u64 },
}

/// `itemEnter`: at a standstill nothing happens; an FE item with room is filled first, else
/// an item with an energising recipe is held, and anything else passes.
pub fn energiser_enter(
    speed: f32,
    item_energy: Option<(u64, u64)>,
    recipe_cost: Option<u64>,
) -> EnergiserEnter {
    if speed == 0.0 {
        return EnergiserEnter::Pass;
    }
    if let Some((stored, capacity)) = item_energy
        && stored < capacity
    {
        return EnergiserEnter::Charge { stored, capacity };
    }
    match recipe_cost {
        Some(cost) => EnergiserEnter::Energise { cost },
        None => EnergiserEnter::Pass,
    }
}

/// What one item of an energising recipe needs: its count times the recipe's cost
/// (`needed = count * recipe.getEnergyNeeded()`).
pub fn energiser_needed(count: u32, cost: u64) -> u64 {
    u64::from(count).saturating_mul(cost)
}

/// What [`NewAgeWorld::connect`] says of connectors out of each other's reach.
pub const TOO_FAR: &str = "create_new_age.sunrise.wire.too_far";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireLink {
    pub a: [i32; 3],
    pub b: [i32; 3],
    pub tier: WireTier,
}

/// Per-dimension state for Create: New Age energy, heat, and nuclear networks.
#[derive(Debug, Default)]
pub struct NewAgeWorld {
    pub nodes: HashMap<[i32; 3], MachineNode>,
    pub links: Vec<WireLink>,
    /// The other mods' blocks around, as they were asked this tick.
    pub foreign: BTreeMap<[i32; 3], crate::power::Foreign>,
}

impl NewAgeWorld {
    pub fn ensure(&mut self, pos: [i32; 3], kind: MachineKind) -> &mut MachineNode {
        self.nodes
            .entry(pos)
            .or_insert_with(|| MachineNode::new(kind))
    }

    pub fn remove(&mut self, pos: [i32; 3]) -> Vec<WireTier> {
        self.nodes.remove(&pos);
        let mut dropped = Vec::new();
        self.links.retain(|l| {
            if l.a == pos || l.b == pos {
                dropped.push(l.tier);
                false
            } else {
                true
            }
        });
        dropped
    }

    pub fn connect(&mut self, a: [i32; 3], b: [i32; 3], tier: WireTier) -> Result<(), &'static str> {
        if a == b {
            return Err("create_new_age.sunrise.wire.self");
        }
        let d2 = i64::from(a[0] - b[0]).pow(2)
            + i64::from(a[1] - b[1]).pow(2)
            + i64::from(a[2] - b[2]).pow(2);
        let max = i64::from(tier.max_length());
        if d2 > max * max {
            return Err(TOO_FAR);
        }
        if self
            .links
            .iter()
            .any(|l| (l.a == a && l.b == b) || (l.a == b && l.b == a))
        {
            return Err("create_new_age.sunrise.wire.already_linked");
        }
        self.links.push(WireLink { a, b, tier });
        Ok(())
    }

}

pub fn dir_offset(d: Direction) -> [i32; 3] {
    match d {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    }
}

pub const DIRECTIONS: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

/// The place next to `pos`, that way.
pub fn offset(pos: [i32; 3], dir: Direction) -> [i32; 3] {
    let o = dir_offset(dir);
    std::array::from_fn(|i| pos[i].wrapping_add(o[i]))
}

/// The axis a direction lies on: 0 for x, 1 for y, 2 for z.
pub fn axis_of(dir: Direction) -> u8 {
    match dir {
        Direction::West | Direction::East => 0,
        Direction::Down | Direction::Up => 1,
        Direction::North | Direction::South => 2,
    }
}

/// Where magnets act on a Generator Coil turning about `axis`: the middle three places of each
/// side of the square two blocks around it.
pub fn coil_magnet_offsets(axis: u8) -> [[i32; 3]; 12] {
    let mut out = [[0; 3]; 12];
    let (u, v) = match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    for (i, at) in out.iter_mut().enumerate() {
        let along = (i % 3) as i32 - 1;
        let far = if i % 2 == 0 { 2 } else { -2 };
        let (a, b) = if i < 6 { (u, v) } else { (v, u) };
        at[a] = far;
        at[b] = if i % 2 == 0 { along } else { -along };
    }
    out
}

/// The straight pieces a wire hanging from `from` to `to` is drawn as.
pub fn catenary_segments(from: [f32; 3], to: [f32; 3], steps: usize) -> Vec<([f32; 3], [f32; 3])> {
    let steps = steps.max(2);
    let way: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
    let len = way.iter().map(|v| v * v).sum::<f32>().sqrt();
    let sag = (len * 0.04).min(0.8);
    let pts: Vec<[f32; 3]> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let drop = 4.0 * sag * t * (1.0 - t);
            [from[0] + way[0] * t, from[1] + way[1] * t - drop, from[2] + way[2] * t]
        })
        .collect();
    pts.windows(2).map(|w| (w[0], w[1])).collect()
}

/// Magnetic strength of each New Age magnet block surrounding a Generator Coil.
pub fn magnet_strength(block_id: &str) -> u32 {
    match block_id {
        "create_new_age:magnetite_block" => 1,
        "create_new_age:redstone_magnet" => 2,
        "create_new_age:layered_magnet" => 4,
        "create_new_age:fluxuated_magnetite" => 8,
        "create_new_age:netherite_magnet" => 24,
        // `#create_new_age:magnet/force_4`.
        "minecraft:respawn_anchor" => 4,
        _ => 0,
    }
}

/// Total stress impact per RPM of a Generator Coil (`24.0 + sum(magnet_strength)`).
pub fn generator_total_impact(total_magnet_strength: u32) -> f32 {
    GENERATOR_PLAIN_IMPACT + total_magnet_strength as f32
}

/// Compute FE/t output of a Generator Coil from surrounding magnet strength and rotational RPM
/// (`(int)(magnet_strength * |rpm| * suToEnergy)`).
pub fn generator_fe_per_tick(total_magnet_strength: u32, rpm: f32) -> u64 {
    if total_magnet_strength == 0 {
        return 0;
    }
    ((f64::from(total_magnet_strength) * f64::from(rpm.abs())) * SU_TO_ENERGY) as u64
}

/// Built-in energising recipe mapping (`input_item -> (output_item, energy_fe)`).
#[cfg(not(test))]
pub fn builtin_energising(item_id: &str) -> Option<(&'static str, u64)> {
    match item_id {
        "minecraft:iron_ingot" => Some(("create_new_age:overcharged_iron", 1000)),
        "minecraft:gold_ingot" => Some(("create_new_age:overcharged_gold", 2000)),
        "minecraft:diamond" => Some(("create_new_age:overcharged_diamond", 10_000)),
        "create:iron_sheet" => Some(("create_new_age:overcharged_iron_sheet", 1000)),
        "create:golden_sheet" => Some(("create_new_age:overcharged_golden_sheet", 2000)),
        _ => None,
    }
}

/// A quarter turn of `facing` about the axis of a clicked face, clockwise, as Create's wrench
/// turns a block; None when it doesn't turn that way.
pub fn turned(facing: Direction, face: Direction) -> Option<Direction> {
    use Direction::{Down, East, North, South, Up, West};
    let about = match axis_of(face) {
        0 => [Up, North, Down, South],
        1 => [North, East, South, West],
        _ => [Up, East, Down, West],
    };
    let at = about.iter().position(|d| *d == facing)?;
    Some(about[(at + 1) % 4])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coil_feels_the_twelve_places_two_blocks_around_it() {
        for axis in 0..3 {
            let mut at = coil_magnet_offsets(axis).to_vec();
            at.sort_unstable();
            at.dedup();
            assert_eq!(at.len(), 12);
            for o in at {
                assert_eq!(o[axis as usize], 0);
                let mut far = o.map(i32::abs);
                far.sort_unstable();
                assert!(matches!(far, [0, 0, 2] | [0, 1, 2]), "{o:?}");
            }
        }
        // Twelve netherite magnets at 256 RPM.
        assert_eq!(generator_fe_per_tick(12 * 24, 256.0), 2_160);
        assert_eq!(generator_total_impact(12 * 24), 312.0);
        assert_eq!(generator_fe_per_tick(0, 256.0), 0);
        assert_eq!(magnet_strength("minecraft:respawn_anchor"), 4);
    }

    #[test]
    fn energisers_charge_by_their_speed_and_hold_ten_times_as_much_a_tier() {
        assert_eq!(MachineKind::BasicEnergiser.energiser_rate_at(256.0), 100);
        assert_eq!(MachineKind::ReinforcedEnergiser.energiser_rate_at(-256.0), 1_600);
        assert_eq!(MachineKind::BasicEnergiser.energiser_rate_at(9.0), 0);
        assert_eq!(MachineKind::ReinforcedEnergiser.energy_capacity(), 1_000_000);
    }

    #[test]
    fn a_wrench_turns_a_block_about_the_face_it_is_used_on() {
        for face in DIRECTIONS {
            for facing in DIRECTIONS {
                let next = turned(facing, face);
                assert_eq!(next.is_none(), axis_of(facing) == axis_of(face));
                let mut at = facing;
                for _ in 0..4 {
                    at = turned(at, face).unwrap_or(at);
                }
                assert_eq!(at, facing);
            }
        }
        assert_eq!(turned(Direction::North, Direction::Up), Some(Direction::East));
    }

    #[test]
    fn a_motor_keeps_what_its_extension_holds_beyond_its_own_store() {
        let mut motor = MachineNode::new(MachineKind::BasicMotor);
        motor.extra_energy_cap = 64_000;
        motor.stored_fe = 70_000;
        assert_eq!(motor.give_buffer(), Some(16_000));
        motor.take_buffer(16_000);
        assert_eq!(motor.stored_fe, 70_000, "nobody touched it");
        motor.take_buffer(15_000);
        assert_eq!(motor.stored_fe, 69_000, "someone took 1000");
        assert_eq!(motor.give_buffer(), Some(16_000));
        assert_eq!(motor.give_buffer(), None, "it is there already");
    }

    #[test]
    fn energiser_enter_fills_fe_items_first_then_runs_recipes() {
        assert_eq!(
            energiser_enter(0.0, Some((1, 2)), Some(5)),
            EnergiserEnter::Pass,
            "a stopped energiser does nothing"
        );
        assert_eq!(
            energiser_enter(16.0, Some((1, 2)), Some(5)),
            EnergiserEnter::Charge {
                stored: 1,
                capacity: 2
            },
            "an FE item with room is filled even when it has a recipe"
        );
        assert_eq!(
            energiser_enter(16.0, Some((2, 2)), Some(5)),
            EnergiserEnter::Energise { cost: 5 },
            "a full FE item falls through to its recipe"
        );
        assert_eq!(
            energiser_enter(16.0, Some((2, 2)), None),
            EnergiserEnter::Pass
        );
        assert_eq!(
            energiser_enter(16.0, None, Some(5)),
            EnergiserEnter::Energise { cost: 5 }
        );
        assert_eq!(energiser_enter(16.0, None, None), EnergiserEnter::Pass);
        assert_eq!(energiser_needed(3, 1_000), 3_000);
    }

    #[test]
    fn a_capacitor_charge_is_kept_whether_or_not_the_item_fills() {
        assert_eq!(
            capacitor_after(10, 5, 100),
            CapacitorAfter::Charging {
                charged: 15,
                needed: 100
            }
        );
        // The ask that fills the item is Full: the machine resets, and the item is returned
        // with its charge (dropping it would lose the moved FE).
        assert_eq!(capacitor_after(90, 10, 100), CapacitorAfter::Full);
        assert_eq!(capacitor_after(100, 0, 100), CapacitorAfter::Full);
    }

    #[test]
    fn energiser_belt_charge_takes_rate_and_times_out_back_into_the_buffer() {
        let mut node = MachineNode::new(MachineKind::BasicEnergiser);
        node.stored_fe = 500;
        node.belt_needed = 300;
        // At most the rate, and at most what is still needed.
        assert_eq!(node.belt_extract(100), 100);
        assert_eq!(node.belt_extract(1_000), 200);
        assert_eq!(node.belt_charged, 300);
        assert_eq!(node.stored_fe, 200);
        assert_eq!(node.belt_extract(100), 0, "nothing more is needed");

        // What the buffer holds is all that can be charged.
        node.belt_needed = 400;
        node.stored_fe = 50;
        assert_eq!(node.belt_extract(1_000), 50);
        assert_eq!(node.belt_charged, 350);
        assert_eq!(node.stored_fe, 0);
        node.belt_charged = 300;
        node.belt_needed = 300;

        node.belt_touch();
        for _ in 1..BELT_TIMEOUT_TICKS {
            assert_eq!(node.belt_idle_tick(), None);
        }
        assert_eq!(node.belt_idle_tick(), Some(300), "the charge goes back");
        assert_eq!(node.belt_charged, 0);
        assert_eq!(node.belt_needed, 0);

        // An FE item being filled keeps its energy: nothing is given back for it.
        node.belt_capacitor = true;
        node.belt_charged = 50;
        node.belt_needed = 100;
        node.belt_touch();
        for _ in 1..BELT_TIMEOUT_TICKS {
            assert_eq!(node.belt_idle_tick(), None);
        }
        assert_eq!(node.belt_idle_tick(), Some(0));
        assert!(!node.belt_capacitor);
    }
}
