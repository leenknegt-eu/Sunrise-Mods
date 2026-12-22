//! Pure Rust rules for Create Big Cannons (no game types, unit-tested directly).

use std::collections::HashMap;

/// All custom recipe types declared by Create Big Cannons.
pub const CBC_RECIPE_TYPES: [&str; 12] = [
    "createbigcannons:melting",
    "createbigcannons:munition_fuzing",
    "createbigcannons:munition_fuzing_deployer",
    "createbigcannons:fuze_removal",
    "createbigcannons:tracer_application",
    "createbigcannons:tracer_application_deployer",
    "createbigcannons:tracer_removal",
    "createbigcannons:cartridge_assembly",
    "createbigcannons:cartridge_assembly_deployer",
    "createbigcannons:big_cartridge_filling",
    "createbigcannons:big_cartridge_filling_deployer",
    "createbigcannons:autocannon_ammo_container_filling_deployer",
];

/// Cannon material strength tiers determining safe charge count & barrel stress rating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CannonMaterial {
    Log,
    WroughtIron,
    CastIron,
    Bronze,
    Steel,
    Nethersteel,
}

impl CannonMaterial {
    pub fn from_block_id(block_id: &str) -> Option<Self> {
        let path = block_id.strip_prefix("createbigcannons:")?;
        if path.starts_with("log_cannon") {
            Some(Self::Log)
        } else if path.starts_with("wrought_iron_cannon") {
            Some(Self::WroughtIron)
        } else if path.starts_with("cast_iron_") {
            Some(Self::CastIron)
        } else if path.starts_with("bronze_") {
            Some(Self::Bronze)
        } else if path.starts_with("nethersteel_") {
            Some(Self::Nethersteel)
        } else if path.starts_with("steel_") {
            Some(Self::Steel)
        } else {
            None
        }
    }

    pub fn max_safe_charges(self) -> u32 {
        match self {
            Self::Log => 1,
            Self::WroughtIron => 2,
            Self::CastIron => 2,
            Self::Bronze => 4,
            Self::Steel => 6,
            Self::Nethersteel => 8,
        }
    }
}

/// Distinct detonation behavior for each shell type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Solid,
    Ap,
    He,
    Shrapnel,
    Grapeshot,
    Mortar,
    Smoke,
    Fluid,
}

impl ShellKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Ap => "ap",
            Self::He => "he",
            Self::Shrapnel => "shrapnel",
            Self::Grapeshot => "grapeshot",
            Self::Mortar => "mortar",
            Self::Smoke => "smoke",
            Self::Fluid => "fluid",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "solid" => Some(Self::Solid),
            "ap" => Some(Self::Ap),
            "he" => Some(Self::He),
            "shrapnel" => Some(Self::Shrapnel),
            "grapeshot" => Some(Self::Grapeshot),
            "mortar" => Some(Self::Mortar),
            "smoke" => Some(Self::Smoke),
            "fluid" => Some(Self::Fluid),
            _ => None,
        }
    }

    pub fn default_spec(self) -> ShellSpec {
        let item_id = match self {
            Self::Solid => "createbigcannons:solid_shot",
            Self::Ap => "createbigcannons:ap_shell",
            Self::He => "createbigcannons:he_shell",
            Self::Shrapnel => "createbigcannons:shrapnel_shell",
            Self::Grapeshot => "createbigcannons:bag_of_grapeshot",
            Self::Mortar => "createbigcannons:mortar_stone",
            Self::Smoke => "createbigcannons:smoke_shell",
            Self::Fluid => "createbigcannons:fluid_shell",
        };
        ShellSpec::from_item_id(item_id).expect("every ShellKind has a declared item_id")
    }
}

/// Munition properties for loaded cannon shells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellSpec {
    pub kind: ShellKind,
    pub explosion_power: f32,
    pub mass: f32,
    pub breaks_blocks: bool,
}

impl ShellSpec {
    pub fn from_item_id(item_id: &str) -> Option<Self> {
        match item_id {
            "createbigcannons:solid_shot" => Some(Self {
                kind: ShellKind::Solid,
                explosion_power: 2.0,
                mass: 1.0,
                breaks_blocks: true,
            }),
            "createbigcannons:ap_shot" => Some(Self {
                kind: ShellKind::Ap,
                explosion_power: 2.5,
                mass: 1.2,
                breaks_blocks: true,
            }),
            "createbigcannons:he_shell" => Some(Self {
                kind: ShellKind::He,
                explosion_power: 5.5,
                mass: 1.1,
                breaks_blocks: true,
            }),
            "createbigcannons:ap_shell" => Some(Self {
                kind: ShellKind::Ap,
                explosion_power: 4.0,
                mass: 1.3,
                breaks_blocks: true,
            }),
            "createbigcannons:shrapnel_shell" => Some(Self {
                kind: ShellKind::Shrapnel,
                explosion_power: 3.5,
                mass: 0.9,
                breaks_blocks: false,
            }),
            "createbigcannons:bag_of_grapeshot" => Some(Self {
                kind: ShellKind::Grapeshot,
                explosion_power: 2.5,
                mass: 1.0,
                breaks_blocks: false,
            }),
            "createbigcannons:mortar_stone" | "createbigcannons:drop_mortar_shell" => Some(Self {
                kind: ShellKind::Mortar,
                explosion_power: 3.0,
                mass: 1.4,
                breaks_blocks: true,
            }),
            "createbigcannons:smoke_shell" => Some(Self {
                kind: ShellKind::Smoke,
                explosion_power: 0.5,
                mass: 1.0,
                breaks_blocks: false,
            }),
            "createbigcannons:fluid_shell" => Some(Self {
                kind: ShellKind::Fluid,
                explosion_power: 1.0,
                mass: 1.0,
                breaks_blocks: false,
            }),
            _ => None,
        }
    }
}

pub fn is_propellant(item_id: &str) -> bool {
    matches!(
        item_id,
        "createbigcannons:powder_charge" | "createbigcannons:big_cartridge"
    )
}

/// Fuze attached to a loaded shell (all 7 Create Big Cannons fuzes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuzeKind {
    Impact,
    Timed,
    Proximity,
    DelayedImpact,
    Inertia,
    DelayedInertia,
    Wired,
}

impl FuzeKind {
    pub fn from_item_id(id: &str) -> Option<Self> {
        match id {
            "createbigcannons:impact_fuze" => Some(Self::Impact),
            "createbigcannons:timed_fuze" => Some(Self::Timed),
            "createbigcannons:proximity_fuze" => Some(Self::Proximity),
            "createbigcannons:delayed_impact_fuze" => Some(Self::DelayedImpact),
            "createbigcannons:inertia_fuze" => Some(Self::Inertia),
            "createbigcannons:delayed_inertia_fuze" => Some(Self::DelayedInertia),
            "createbigcannons:wired_fuze" => Some(Self::Wired),
            _ => None,
        }
    }

    pub fn item_id(self) -> &'static str {
        match self {
            Self::Impact => "createbigcannons:impact_fuze",
            Self::Timed => "createbigcannons:timed_fuze",
            Self::Proximity => "createbigcannons:proximity_fuze",
            Self::DelayedImpact => "createbigcannons:delayed_impact_fuze",
            Self::Inertia => "createbigcannons:inertia_fuze",
            Self::DelayedInertia => "createbigcannons:delayed_inertia_fuze",
            Self::Wired => "createbigcannons:wired_fuze",
        }
    }

    pub fn translation_key(self) -> &'static str {
        match self {
            Self::Impact => "createbigcannons.sunrise.fuze.impact",
            Self::Timed => "createbigcannons.sunrise.fuze.timed",
            Self::Proximity => "createbigcannons.sunrise.fuze.proximity",
            Self::DelayedImpact => "createbigcannons.sunrise.fuze.delayed_impact",
            Self::Inertia => "createbigcannons.sunrise.fuze.inertia",
            Self::DelayedInertia => "createbigcannons.sunrise.fuze.delayed_inertia",
            Self::Wired => "createbigcannons.sunrise.fuze.wired",
        }
    }
}

/// Loaded state of a cannon mount at a given position.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CannonLoad {
    pub charges: u32,
    /// The items the charges were, to give back.
    pub charge_items: Vec<String>,
    pub shell_item: Option<String>,
    pub fuze: Option<FuzeKind>,
    pub rammed: bool,
}

impl CannonLoad {
    pub fn load_charge(&mut self, max_charges: u32) -> bool {
        if self.charges >= max_charges {
            return false;
        }
        self.charges += 1;
        self.rammed = false;
        true
    }

    pub fn load_shell(&mut self, item_id: &str) -> bool {
        if self.shell_item.is_some() || ShellSpec::from_item_id(item_id).is_none() {
            return false;
        }
        self.shell_item = Some(item_id.to_owned());
        self.rammed = false;
        true
    }

    pub fn ram(&mut self) -> bool {
        if (self.charges == 0 && self.shell_item.is_none()) || self.rammed {
            return false;
        }
        self.rammed = true;
        true
    }

    pub fn unload(&mut self) -> (u32, Option<String>) {
        let charges = self.charges;
        let shell = self.shell_item.take();
        self.charges = 0;
        self.fuze = None;
        self.rammed = false;
        (charges, shell)
    }

    /// Requires at least 1 propellant charge, a loaded shell, AND ramming via `ram_rod` / `cannon_loader`.
    pub fn ready_to_fire(&self) -> bool {
        self.charges > 0 && self.shell_item.is_some() && self.rammed
    }
}

/// One sub-step sample along a projectile's flight path during a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaySample {
    pub pos: [f64; 3],
    pub cell: [i32; 3],
}

pub const DEFAULT_GRAVITY: f64 = 0.05;
pub const DEFAULT_DRAG: f64 = 0.99;

/// A live in-flight ballistic shell.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveProjectile {
    pub dim: String,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub spec: ShellSpec,
    pub fuze: Option<FuzeKind>,
    pub delay_countdown: Option<u32>,
    pub age_ticks: u32,
    pub gravity: f64,
    pub drag: f64,
    pub origin: Option<[i32; 3]>,
}

impl ActiveProjectile {
    #[allow(dead_code)]
    pub fn launch(
        dim: String,
        muzzle_pos: [f64; 3],
        dir: [f64; 3],
        charges: u32,
        barrel_length: u32,
        spec: ShellSpec,
    ) -> Self {
        Self::launch_fuzed(dim, muzzle_pos, dir, charges, barrel_length, spec, None)
    }

    pub fn launch_fuzed(
        dim: String,
        muzzle_pos: [f64; 3],
        dir: [f64; 3],
        charges: u32,
        barrel_length: u32,
        spec: ShellSpec,
        fuze: Option<FuzeKind>,
    ) -> Self {
        let speed = (0.9 + (charges as f64) * 0.55 + (barrel_length.min(12) as f64) * 0.12)
            / f64::from(spec.mass);
        Self {
            dim,
            pos: muzzle_pos,
            vel: [dir[0] * speed, dir[1] * speed, dir[2] * speed],
            spec,
            fuze,
            delay_countdown: None,
            age_ticks: 0,
            gravity: DEFAULT_GRAVITY,
            drag: DEFAULT_DRAG,
            origin: None,
        }
    }

    pub fn with_origin(mut self, origin: [i32; 3]) -> Self {
        self.origin = Some(origin);
        self
    }

    /// Sub-stepped advance along velocity (half-block resolution) so fast shells cannot tunnel
    /// through walls. Returns every distinct block cell traversed this tick in travel order.
    pub fn step_substeps(&mut self) -> Vec<RaySample> {
        let start = self.pos;
        let speed =
            (self.vel[0] * self.vel[0] + self.vel[1] * self.vel[1] + self.vel[2] * self.vel[2])
                .sqrt();
        let steps = (speed * 2.0).ceil().clamp(1.0, 64.0) as usize;
        let mut samples = Vec::with_capacity(steps);
        let mut last_cell: Option<[i32; 3]> = None;
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let p = [
                start[0] + self.vel[0] * t,
                start[1] + self.vel[1] * t,
                start[2] + self.vel[2] * t,
            ];
            let cell = [
                p[0].floor() as i32,
                p[1].floor() as i32,
                p[2].floor() as i32,
            ];
            if last_cell != Some(cell) {
                samples.push(RaySample { pos: p, cell });
                last_cell = Some(cell);
            }
        }
        self.pos = [
            start[0] + self.vel[0],
            start[1] + self.vel[1],
            start[2] + self.vel[2],
        ];
        // Drag + gravity (blocks/tick^2)
        self.vel[0] *= self.drag;
        self.vel[1] = self.vel[1] * self.drag - self.gravity;
        self.vel[2] *= self.drag;
        self.age_ticks += 1;
        samples
    }
}

/// Per-world cannon state store (loaded chambers + active projectiles).
#[derive(Debug, Default)]
pub struct CannonWorld {
    pub mounts: HashMap<(String, [i32; 3]), CannonLoad>,
    pub projectiles: Vec<ActiveProjectile>,
    /// When an arm last loaded each mount, in game time.
    pub arm_loaded: HashMap<(String, [i32; 3]), i64>,
}

/// `CBCCfgCannons.quickfiringBreechLoadingCooldown`'s default.
const ARM_COOLDOWN: i64 = 40;

impl CannonWorld {
    pub fn clear(&mut self) {
        self.mounts.clear();
        self.projectiles.clear();
        self.arm_loaded.clear();
    }

    /// Loads `item` into the quick-firing cannon of the mount `at`, as a mechanical arm does
    /// (`CannonMountPoint.bigCannonInsert`): first a shell, then one cartridge, which leaves the
    /// cannon ready to fire. True when it goes in; nothing changes unless `commit`.
    pub fn arm_load(&mut self, at: (String, [i32; 3]), item: &str, now: i64, commit: bool) -> bool {
        let waiting = self
            .arm_loaded
            .get(&at)
            .is_some_and(|last| (0..ARM_COOLDOWN).contains(&now.saturating_sub(*last)));
        let empty = CannonLoad::default();
        let load = self.mounts.get(&at).unwrap_or(&empty);
        let shell = ShellSpec::from_item_id(item).is_some();
        let fits = load.charges == 0
            && if load.shell_item.is_none() {
                shell
            } else {
                item == "createbigcannons:big_cartridge"
            };
        if waiting || !fits {
            return false;
        }
        if commit {
            let load = self.mounts.entry(at.clone()).or_default();
            if shell {
                load.load_shell(item);
            } else {
                load.load_charge(1);
                load.charge_items.push(item.to_owned());
                load.ram();
            }
            self.arm_loaded.insert(at, now);
        }
        true
    }
}

/// Exact shaft axis for Create's `DirectionalAxisKineticBlock` (`cannon_drill`, `cannon_builder`,
/// `cannon_loader`, and `*_sliding_breech`) from `facing` + `axis_along_first`.
pub fn directional_axis_kinetic_axis(facing: &str, axis_along_first: bool) -> &'static str {
    match facing {
        "up" | "down" => {
            if axis_along_first {
                "x"
            } else {
                "z"
            }
        }
        "north" | "south" => {
            if axis_along_first {
                "x"
            } else {
                "y"
            }
        }
        _ => {
            if axis_along_first {
                "y"
            } else {
                "z"
            }
        }
    }
}

/// The stress each kinetic CBC block applies per RPM: `CBCBlocks`' `CBCCfgStress.setImpact`
/// defaults. The blocks upstream registers no impact for (`cannon_mount`, `yaw_controller`,
/// `cannon_mount_extension`) apply none until a contraption's weight loads the mount.
pub fn kinetic_impact(block_id: &str) -> f32 {
    match block_id {
        "createbigcannons:cast_iron_sliding_breech" => 16.0,
        "createbigcannons:bronze_sliding_breech" => 12.0,
        "createbigcannons:steel_sliding_breech" => 32.0,
        "createbigcannons:steel_screw_breech" => 16.0,
        "createbigcannons:nethersteel_screw_breech" => 40.0,
        "createbigcannons:cannon_loader" => 4.0,
        "createbigcannons:cannon_drill" | "createbigcannons:cannon_builder" => 8.0,
        _ => 0.0,
    }
}

/// `PoleMoverBlockEntity.getMovementSpeed` for a retracted pole mover (`cannon_drill`,
/// `cannon_builder`, `cannon_loader`) at `speed` RPM: blocks per tick, positive when it extends.
/// `convertToLinear` is `speed / 512` clamped to +-0.49; the sign follows the facing
/// (`movementModifier`), so the other way round it only stays retracted.
pub fn pole_extension_speed(speed: f32, facing: &str) -> f32 {
    if !speed.is_finite() {
        return 0.0;
    }
    let linear = (speed / 512.0).clamp(-0.49, 0.49);
    let step = if matches!(facing, "up" | "east" | "south") {
        1.0
    } else {
        -1.0
    };
    let along_z = if matches!(facing, "north" | "south") {
        -1.0
    } else {
        1.0
    };
    linear * -(step * along_z)
}

/// The `open` state a screw breech shows at `progress` (`ScrewBreechBlockEntity.openProgress`).
pub fn screw_breech_open_state(progress: f32) -> &'static str {
    if progress <= 0.0 {
        "closed"
    } else if progress >= 1.0 {
        "open"
    } else {
        "partial"
    }
}

/// `ScrewBreechBlockEntity.tick`: the opening progress (0 closed to 1 open) and the `open` state
/// after a tick at `speed` RPM. `stored` is the saved `Progress`; when the block's `open` state
/// disagrees with it (a wrench set it) the state is what counts.
pub fn screw_breech_step(
    stored: Option<f32>,
    open: &str,
    speed: f32,
    facing: &str,
) -> (f32, &'static str) {
    let mut progress = match stored {
        Some(p) if p.is_finite() && screw_breech_open_state(p) == open => p,
        _ => match open {
            "closed" => 0.0,
            "open" => 1.0,
            _ => 0.5,
        },
    };
    if speed.is_finite() && speed != 0.0 {
        let opening = speed / 512.0;
        let toward = if matches!(facing, "up" | "east" | "south") {
            opening
        } else {
            -opening
        };
        progress = (progress + toward).clamp(0.0, 1.0);
    }
    (progress, screw_breech_open_state(progress))
}

/// Map a sand-packed cast mould block ID + molten metal bucket ID to the cast block ID.
pub fn cast_result(mould_id: &str, bucket_id: &str) -> Option<&'static str> {
    let metal = match bucket_id {
        "createbigcannons:molten_cast_iron_bucket" => "cast_iron",
        "createbigcannons:molten_bronze_bucket" => "bronze",
        "createbigcannons:molten_steel_bucket" => "steel",
        "createbigcannons:molten_nethersteel_bucket" => "nethersteel",
        _ => return None,
    };
    match (mould_id, metal) {
        ("createbigcannons:cannon_end_cast_mould", "cast_iron") => {
            Some("createbigcannons:cast_iron_cannon_end")
        }
        ("createbigcannons:cannon_end_cast_mould", "bronze") => {
            Some("createbigcannons:bronze_cannon_end")
        }
        ("createbigcannons:very_small_cast_mould", "steel") => {
            Some("createbigcannons:unbored_very_small_steel_cannon_layer")
        }
        ("createbigcannons:very_small_cast_mould", "nethersteel") => {
            Some("createbigcannons:unbored_very_small_nethersteel_cannon_layer")
        }
        ("createbigcannons:small_cast_mould", "cast_iron") => {
            Some("createbigcannons:unbored_cast_iron_cannon_barrel")
        }
        ("createbigcannons:small_cast_mould", "bronze") => {
            Some("createbigcannons:unbored_bronze_cannon_barrel")
        }
        ("createbigcannons:small_cast_mould", "steel") => {
            Some("createbigcannons:unbored_small_steel_cannon_layer")
        }
        ("createbigcannons:small_cast_mould", "nethersteel") => {
            Some("createbigcannons:unbored_small_nethersteel_cannon_layer")
        }
        ("createbigcannons:medium_cast_mould", "cast_iron") => {
            Some("createbigcannons:unbored_cast_iron_cannon_chamber")
        }
        ("createbigcannons:medium_cast_mould", "bronze") => {
            Some("createbigcannons:unbored_bronze_cannon_chamber")
        }
        ("createbigcannons:medium_cast_mould", "steel") => {
            Some("createbigcannons:unbored_medium_steel_cannon_layer")
        }
        ("createbigcannons:medium_cast_mould", "nethersteel") => {
            Some("createbigcannons:unbored_medium_nethersteel_cannon_layer")
        }
        ("createbigcannons:large_cast_mould", "steel") => {
            Some("createbigcannons:unbored_large_steel_cannon_layer")
        }
        ("createbigcannons:large_cast_mould", "nethersteel") => {
            Some("createbigcannons:unbored_large_nethersteel_cannon_layer")
        }
        ("createbigcannons:very_large_cast_mould", "steel") => {
            Some("createbigcannons:unbored_very_large_steel_cannon_layer")
        }
        ("createbigcannons:very_large_cast_mould", "nethersteel") => {
            Some("createbigcannons:unbored_very_large_nethersteel_cannon_layer")
        }
        ("createbigcannons:sliding_breech_cast_mould", "cast_iron") => {
            Some("createbigcannons:unbored_cast_iron_sliding_breech")
        }
        ("createbigcannons:sliding_breech_cast_mould", "bronze") => {
            Some("createbigcannons:unbored_bronze_sliding_breech")
        }
        ("createbigcannons:sliding_breech_cast_mould", "steel") => {
            Some("createbigcannons:unbored_steel_sliding_breech")
        }
        ("createbigcannons:screw_breech_cast_mould", "steel") => {
            Some("createbigcannons:unbored_steel_screw_breech")
        }
        ("createbigcannons:screw_breech_cast_mould", "nethersteel") => {
            Some("createbigcannons:unbored_nethersteel_screw_breech")
        }
        ("createbigcannons:autocannon_barrel_cast_mould", "cast_iron") => {
            Some("createbigcannons:unbored_cast_iron_autocannon_barrel")
        }
        ("createbigcannons:autocannon_barrel_cast_mould", "bronze") => {
            Some("createbigcannons:unbored_bronze_autocannon_barrel")
        }
        ("createbigcannons:autocannon_barrel_cast_mould", "steel") => {
            Some("createbigcannons:unbored_steel_autocannon_barrel")
        }
        ("createbigcannons:autocannon_breech_cast_mould", "cast_iron") => {
            Some("createbigcannons:unbored_cast_iron_autocannon_breech")
        }
        ("createbigcannons:autocannon_breech_cast_mould", "bronze") => {
            Some("createbigcannons:unbored_bronze_autocannon_breech")
        }
        ("createbigcannons:autocannon_breech_cast_mould", "steel") => {
            Some("createbigcannons:unbored_steel_autocannon_breech")
        }
        ("createbigcannons:autocannon_recoil_spring_cast_mould", "cast_iron") => {
            Some("createbigcannons:unbored_cast_iron_autocannon_recoil_spring")
        }
        ("createbigcannons:autocannon_recoil_spring_cast_mould", "bronze") => {
            Some("createbigcannons:unbored_bronze_autocannon_recoil_spring")
        }
        ("createbigcannons:autocannon_recoil_spring_cast_mould", "steel") => {
            Some("createbigcannons:unbored_steel_autocannon_recoil_spring")
        }
        _ => None,
    }
}

/// Direction vector for a 6-way facing string.
pub fn facing_vector(facing: &str) -> [f64; 3] {
    match facing {
        "north" => [0.0, 0.0, -1.0],
        "south" => [0.0, 0.0, 1.0],
        "east" => [1.0, 0.0, 0.0],
        "west" => [-1.0, 0.0, 0.0],
        "up" => [0.0, 1.0, 0.0],
        "down" => [0.0, -1.0, 0.0],
        _ => [0.0, 0.0, -1.0],
    }
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cannon_material_tiers_and_loading_rules() {
        assert_eq!(
            CannonMaterial::from_block_id("createbigcannons:nethersteel_cannon_barrel"),
            Some(CannonMaterial::Nethersteel)
        );
        assert_eq!(CannonMaterial::Nethersteel.max_safe_charges(), 8);
        assert_eq!(CannonMaterial::Log.max_safe_charges(), 1);

        let mut load = CannonLoad::default();
        assert!(!load.ready_to_fire());
        assert!(load.load_charge(4));
        assert!(load.load_charge(4));
        assert!(load.load_shell("createbigcannons:he_shell"));
        assert!(!load.load_shell("createbigcannons:solid_shot")); // already loaded
        assert!(!load.ready_to_fire(), "unrammed chamber must not fire");
        assert!(load.ram());
        assert!(!load.ram(), "already rammed");
        assert!(load.ready_to_fire());

        let (charges, shell) = load.unload();
        assert_eq!(charges, 2);
        assert_eq!(shell.as_deref(), Some("createbigcannons:he_shell"));
        assert!(!load.ready_to_fire());
    }

    #[test]
    fn bag_of_grapeshot_is_projectile_not_propellant() {
        assert!(!is_propellant("createbigcannons:bag_of_grapeshot"));
        assert!(is_propellant("createbigcannons:powder_charge"));
        assert!(is_propellant("createbigcannons:big_cartridge"));
        let grape = ShellSpec::from_item_id("createbigcannons:bag_of_grapeshot").unwrap();
        assert_eq!(grape.kind, ShellKind::Grapeshot);
    }

    #[test]
    fn all_seven_fuzes_round_trip_and_persist_ids() {
        let items = [
            "createbigcannons:impact_fuze",
            "createbigcannons:timed_fuze",
            "createbigcannons:proximity_fuze",
            "createbigcannons:delayed_impact_fuze",
            "createbigcannons:inertia_fuze",
            "createbigcannons:delayed_inertia_fuze",
            "createbigcannons:wired_fuze",
        ];
        for id in items {
            let fuze = FuzeKind::from_item_id(id).expect(id);
            assert_eq!(fuze.item_id(), id);
        }
    }

    #[test]
    fn fast_shells_substep_every_cell_without_tunneling() {
        let spec = ShellSpec::from_item_id("createbigcannons:ap_shell").unwrap();
        let mut proj = ActiveProjectile::launch(
            "minecraft:overworld".to_owned(),
            [0.5, 70.5, 0.5],
            [1.0, 0.0, 0.0],
            8,
            12,
            spec,
        );
        // Speed > 5 blocks/tick
        let samples = proj.step_substeps();
        assert!(samples.len() >= 5);
        let xs: Vec<i32> = samples.iter().map(|s| s.cell[0]).collect();
        // Every integer x cell along the path from 1 to 5 must be visited (no skipped 1-block wall)
        for expected_x in 1..=5 {
            assert!(xs.contains(&expected_x), "skipped x={expected_x} in {xs:?}");
        }
    }

    #[test]
    fn an_arm_loads_a_shell_then_a_cartridge() {
        let (shell, cartridge) = ("createbigcannons:he_shell", "createbigcannons:big_cartridge");
        let at = || ("minecraft:overworld".to_owned(), [0, 64, 0]);
        let mut world = CannonWorld::default();
        assert!(!world.arm_load(at(), cartridge, 0, true), "a cartridge goes behind a shell");
        assert!(world.arm_load(at(), shell, 0, false));
        assert!(world.mounts.is_empty(), "a simulated load changes nothing");
        assert!(world.arm_load(at(), shell, 0, true));
        assert!(!world.arm_load(at(), cartridge, 39, true), "the breech is still busy");
        assert!(!world.arm_load(at(), shell, 40, true));
        assert!(!world.arm_load(at(), "createbigcannons:powder_charge", 40, true));
        assert!(world.arm_load(at(), cartridge, 40, true));
        let load = &world.mounts[&at()];
        assert!(load.ready_to_fire());
        assert_eq!(load.charge_items, [cartridge]);
        assert!(!world.arm_load(at(), cartridge, 200, true));
    }

    #[test]
    fn directional_axes_are_accurate() {
        assert_eq!(directional_axis_kinetic_axis("up", true), "x");
        assert_eq!(directional_axis_kinetic_axis("up", false), "z");
        assert_eq!(directional_axis_kinetic_axis("north", true), "x");
        assert_eq!(directional_axis_kinetic_axis("north", false), "y");
        assert_eq!(directional_axis_kinetic_axis("east", true), "y");
        assert_eq!(directional_axis_kinetic_axis("east", false), "z");
    }

    #[test]
    fn kinetic_blocks_apply_the_stress_upstream_configures() {
        for (id, su) in [
            ("cast_iron_sliding_breech", 16.0),
            ("bronze_sliding_breech", 12.0),
            ("steel_sliding_breech", 32.0),
            ("steel_screw_breech", 16.0),
            ("nethersteel_screw_breech", 40.0),
            ("cannon_loader", 4.0),
            ("cannon_drill", 8.0),
            ("cannon_builder", 8.0),
            ("cannon_mount", 0.0),
            ("cannon_mount_extension", 0.0),
            ("yaw_controller", 0.0),
        ] {
            assert_eq!(
                kinetic_impact(&format!("createbigcannons:{id}")),
                su,
                "{id}"
            );
        }
    }

    #[test]
    fn pole_movers_only_extend_one_way_at_speed_over_512() {
        // Facing up: the modifier is +1, so a negative speed extends.
        assert_eq!(pole_extension_speed(-256.0, "up"), 0.49);
        assert_eq!(pole_extension_speed(256.0, "up"), -0.49);
        assert!((pole_extension_speed(-16.0, "up") - 16.0 / 512.0).abs() < 1e-6);
        // North and south are on the Z axis, where the modifier flips.
        assert!(pole_extension_speed(16.0, "north") < 0.0);
        assert!(pole_extension_speed(16.0, "south") > 0.0);
        assert!(pole_extension_speed(16.0, "west") > 0.0);
        assert!(pole_extension_speed(16.0, "east") < 0.0);
        assert_eq!(pole_extension_speed(0.0, "up"), 0.0);
        assert_eq!(pole_extension_speed(f32::NAN, "up"), 0.0);
    }

    #[test]
    fn screw_breeches_open_with_the_speed_and_follow_the_state() {
        // 512 RPM opens a breech facing up in one tick; the other way closes it.
        assert_eq!(
            screw_breech_step(Some(0.0), "closed", 512.0, "up"),
            (1.0, "open")
        );
        assert_eq!(
            screw_breech_step(Some(1.0), "open", -512.0, "up"),
            (0.0, "closed")
        );
        // A negative facing reverses it.
        assert_eq!(
            screw_breech_step(Some(0.0), "closed", -512.0, "north"),
            (1.0, "open")
        );
        let (p, state) = screw_breech_step(Some(0.0), "closed", 16.0, "south");
        assert!((p - 16.0 / 512.0).abs() < 1e-6);
        assert_eq!(state, "partial");
        // Standing still keeps the progress; a wrench-set state wins over a stale progress.
        assert_eq!(
            screw_breech_step(Some(0.3), "partial", 0.0, "up"),
            (0.3, "partial")
        );
        assert_eq!(
            screw_breech_step(Some(0.3), "open", 0.0, "up"),
            (1.0, "open")
        );
        assert_eq!(
            screw_breech_step(None, "closed", 0.0, "up"),
            (0.0, "closed")
        );
    }

    #[test]
    fn casting_recipes_map_to_declared_blocks() {
        assert_eq!(
            cast_result(
                "createbigcannons:small_cast_mould",
                "createbigcannons:molten_cast_iron_bucket"
            ),
            Some("createbigcannons:unbored_cast_iron_cannon_barrel")
        );
        assert_eq!(
            cast_result(
                "createbigcannons:cannon_end_cast_mould",
                "createbigcannons:molten_bronze_bucket"
            ),
            Some("createbigcannons:bronze_cannon_end")
        );
    }
}
