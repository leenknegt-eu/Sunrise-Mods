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

/// Munition properties for loaded cannon shells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellSpec {
    pub explosion_power: f32,
    pub mass: f32,
    pub breaks_blocks: bool,
}

impl ShellSpec {
    pub fn from_item_id(item_id: &str) -> Option<Self> {
        match item_id {
            "createbigcannons:solid_shot" => Some(Self {
                explosion_power: 2.0,
                mass: 1.0,
                breaks_blocks: true,
            }),
            "createbigcannons:ap_shot" => Some(Self {
                explosion_power: 2.5,
                mass: 1.2,
                breaks_blocks: true,
            }),
            "createbigcannons:he_shell" => Some(Self {
                explosion_power: 5.5,
                mass: 1.1,
                breaks_blocks: true,
            }),
            "createbigcannons:ap_shell" => Some(Self {
                explosion_power: 4.0,
                mass: 1.3,
                breaks_blocks: true,
            }),
            "createbigcannons:shrapnel_shell" => Some(Self {
                explosion_power: 3.5,
                mass: 0.9,
                breaks_blocks: false,
            }),
            "createbigcannons:mortar_stone" | "createbigcannons:drop_mortar_shell" => Some(Self {
                explosion_power: 3.0,
                mass: 1.4,
                breaks_blocks: true,
            }),
            "createbigcannons:smoke_shell" | "createbigcannons:fluid_shell" => Some(Self {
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
        "createbigcannons:powder_charge"
            | "createbigcannons:big_cartridge"
            | "createbigcannons:bag_of_grapeshot"
    )
}

/// Fuze attached to a loaded shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuzeKind {
    Impact,
    Timed,
    Proximity,
    DelayedImpact,
}

impl FuzeKind {
    pub fn from_item_id(id: &str) -> Option<Self> {
        match id {
            "createbigcannons:impact_fuze" => Some(Self::Impact),
            "createbigcannons:timed_fuze" => Some(Self::Timed),
            "createbigcannons:proximity_fuze" => Some(Self::Proximity),
            "createbigcannons:delayed_impact_fuze" => Some(Self::DelayedImpact),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Impact => "Impact Fuze",
            Self::Timed => "Timed Fuze",
            Self::Proximity => "Proximity Fuze",
            Self::DelayedImpact => "Delayed Impact Fuze",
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
        if self.charges == 0 && self.shell_item.is_none() {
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

    pub fn ready_to_fire(&self) -> bool {
        self.charges > 0 && self.shell_item.is_some()
    }
}

/// A live in-flight ballistic shell.
#[derive(Debug, Clone)]
pub struct ActiveProjectile {
    pub dim: String,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub spec: ShellSpec,
    pub fuze: Option<FuzeKind>,
    pub delay_countdown: Option<u32>,
    pub age_ticks: u32,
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
        }
    }

    /// Advance one tick with gravity and quadratic air drag. Returns the block cell reached.
    pub fn step(&mut self) -> [i32; 3] {
        self.pos[0] += self.vel[0];
        self.pos[1] += self.vel[1];
        self.pos[2] += self.vel[2];
        // Drag + gravity (blocks/tick^2)
        self.vel[0] *= 0.99;
        self.vel[1] = self.vel[1] * 0.99 - 0.05;
        self.vel[2] *= 0.99;
        self.age_ticks += 1;
        [
            self.pos[0].floor() as i32,
            self.pos[1].floor() as i32,
            self.pos[2].floor() as i32,
        ]
    }
}

/// Per-world cannon state store (loaded chambers + active projectiles).
#[derive(Debug, Default)]
pub struct CannonWorld {
    pub mounts: HashMap<(String, [i32; 3]), CannonLoad>,
    pub projectiles: Vec<ActiveProjectile>,
}

impl CannonWorld {
    pub fn clear(&mut self) {
        self.mounts.clear();
        self.projectiles.clear();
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
        assert!(load.ram());
        assert!(load.ready_to_fire());

        let (charges, shell) = load.unload();
        assert_eq!(charges, 2);
        assert_eq!(shell.as_deref(), Some("createbigcannons:he_shell"));
        assert!(!load.ready_to_fire());
    }

    #[test]
    fn ballistic_projectile_advances_under_gravity_and_drag() {
        let spec = ShellSpec::from_item_id("createbigcannons:he_shell").unwrap();
        let mut proj = ActiveProjectile::launch(
            "minecraft:overworld".to_owned(),
            [0.5, 70.5, 0.5],
            [1.0, 0.2, 0.0],
            4,
            4,
            spec,
        );
        let start_x = proj.pos[0];
        let start_vy = proj.vel[1];
        for _ in 0..10 {
            proj.step();
        }
        assert!(proj.pos[0] > start_x + 10.0);
        assert!(proj.vel[1] < start_vy);
        assert_eq!(proj.age_ticks, 10);
    }
}
