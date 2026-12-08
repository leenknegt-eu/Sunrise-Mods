//! Machine & item implementations for Create: Dreams & Desires.

use crate::create_kinetics;
use crate::engine::{
    ASPHALT_BLOCKS, heat_satisfies, next_speed_ratio, smart_hopper_facing, splitmix64,
    stirling_heat_pos,
};
#[cfg(not(test))]
use crate::engine::multimeter_axis;
use mod_api::fluid_util;
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockEntityTickEvent, BlockPart, BlockSpeedFactorEvent,
    BlockState, BlockUpdateFlags, CanPlaceItemEvent, Compound, Direction, EntityRef, FLUIDS,
    FluidKey, FluidResource, FluidStack, Hand, HostBlockStates, HostSide, HostTransaction, ITEMS,
    Identifier, InteractionResult, ItemKey, ItemPart, ItemResource, ItemStack, LevelRef, LevelSide,
    MobCategory, ModContainer, ModFluidTanks, PlacementSource, PlayerRef, Registrar,
    ReloadContext, ResourceHandler, ServerHost, SoundSource, StateForPlacementEvent, Tag, TagKey,
    Text, UseItemEvent, UseItemOnEvent, UseOnEvent, UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::ops::ControlFlow;
use std::sync::{LazyLock, RwLock};

pub const SMART_HOPPER: &str = "dndesires:smart_hopper";
pub const HYDRAULIC_PRESS: &str = "dndesires:hydraulic_press";
pub const GOLD_MIXER: &str = "dndesires:gold_mixer";
pub const FLUID_HATCH: &str = "dndesires:fluid_hatch";
pub const FLUID_GAUGE: &str = "dndesires:fluid_gauge";
pub const INDUSTRIAL_FAN: &str = "dndesires:industrial_fan";
pub const ROLL_TABLE: &str = "dndesires:roll_table";
pub const SPUD_SENTRY: &str = "dndesires:spud_sentry";

const PRESS_INPUT_SLOTS: std::ops::RangeInclusive<u32> = 0..=3;
const PRESS_OUTPUT_SLOTS: std::ops::RangeInclusive<u32> = 4..=12;
const DURATION: i32 = 80;
const TIMER: &str = "Timer";
const TANK_CAP: i32 = 4_000;

#[derive(Clone)]
struct FluidIngredient {
    fluid_id: Option<String>,
    fluid_tag: Option<String>,
    amount: u32,
}

#[derive(Clone)]
struct RecipeOutputItem {
    stack: ItemStack,
    chance: f64,
}

#[derive(Clone)]
struct RecipeOutputFluid {
    fluid_id: String,
    amount: u32,
}

#[derive(Clone)]
struct ProcessingRecipe {
    item_inputs: Vec<HashSet<ItemKey>>,
    fluid_inputs: Vec<FluidIngredient>,
    item_outputs: Vec<RecipeOutputItem>,
    fluid_outputs: Vec<RecipeOutputFluid>,
    heat_requirement: String,
}

static VALID_PRESS_ITEMS: LazyLock<RwLock<HashSet<ItemKey>>> =
    LazyLock::new(|| RwLock::new(HashSet::new()));
static AMMO_KEYS: RwLock<Vec<ItemKey>> = RwLock::new(Vec::new());

thread_local! {
    static PRESS_RECIPES: RefCell<Vec<ProcessingRecipe>> = const { RefCell::new(Vec::new()) };
    static MIXING_RECIPES: RefCell<Vec<ProcessingRecipe>> = const { RefCell::new(Vec::new()) };
}

pub const KINETIC_BLOCKS: [&str; 11] = [
    "dndesires:cog_crank",
    "dndesires:large_cog_crank",
    "dndesires:creative_gear_motor",
    INDUSTRIAL_FAN,
    "dndesires:inverse_gearshift",
    "dndesires:omni_gearbox",
    "dndesires:omni_speed_controller",
    "dndesires:powered_flywheel",
    "dndesires:stirling_engine",
    "dndesires:multimeter",
    GOLD_MIXER,
];

/// The partial models [`draw_kinetic`] draws that no blockstate names.
pub const PARTIAL_MODELS: [&str; 13] = [
    "dndesires:block/cog_crank/handle",
    "dndesires:block/industrial_fan/cog",
    "dndesires:block/industrial_fan/propeller",
    "dndesires:block/powered_flywheel/flywheel",
    "dndesires:block/gold_mixer/pole",
    "dndesires:block/gold_mixer/head",
    "dndesires:block/hydraulic_press/head",
    "dndesires:block/omni_gearbox/panels/bottom",
    "dndesires:block/omni_gearbox/panels/top",
    "dndesires:block/omni_gearbox/panels/north",
    "dndesires:block/omni_gearbox/panels/south",
    "dndesires:block/omni_gearbox/panels/west",
    "dndesires:block/omni_gearbox/panels/east",
];

/// The omni gearbox's `<face>_shaft` property and its closed panel, by face.
fn omni_face(d: Direction) -> (&'static str, &'static str) {
    match d {
        Direction::Down => ("bottom_shaft", PARTIAL_MODELS[7]),
        Direction::Up => ("top_shaft", PARTIAL_MODELS[8]),
        Direction::North => ("north_shaft", PARTIAL_MODELS[9]),
        Direction::South => ("south_shaft", PARTIAL_MODELS[10]),
        Direction::West => ("west_shaft", PARTIAL_MODELS[11]),
        Direction::East => ("east_shaft", PARTIAL_MODELS[12]),
    }
}

/// The industrial fan's propeller speed: five times the fan's, at least 80 RPM either way
/// (`IndustrialFanRenderer`).
pub fn propeller_rpm(rpm: f32) -> f32 {
    let fast = rpm * 5.0;
    if fast > 0.0 {
        fast.clamp(80.0, 64.0 * 20.0)
    } else if fast < 0.0 {
        fast.clamp(-64.0 * 20.0, -80.0)
    } else {
        0.0
    }
}

/// The kinetic blocks' turning parts, as upstream's renderers draw them (`DesiresBETypes`). The
/// Stirling engine's piston and linkage follow its flywheel's angle and aren't drawn.
fn draw_kinetic(
    host: &dyn mod_api::ClientHost,
    event: &mut mod_api::BlockEntitySubmitEvent<'_>,
) -> bool {
    use create_kinetics::{ALL_DIRECTIONS, TurnAxis, client_rpm, draw_model, draw_model_turning};
    let pos = event.pos;
    let rpm = client_rpm(host, pos);
    let state = event.state;
    let draw = &mut *event.draw;
    let facing = || create_kinetics::state_facing(host, state).unwrap_or(Direction::North);
    let axis = || create_kinetics::state_axis(host, state).unwrap_or(TurnAxis::Y);
    match event.block {
        // `CogCrankRenderer`: its own cog (the chunk doesn't draw it) and its handle.
        "dndesires:cog_crank" | "dndesires:large_cog_crank" => {
            let large = event.block == "dndesires:large_cog_crank";
            let axis = axis();
            let cog = create_kinetics::draw_own_turning(host, draw, pos, state, axis, large, rpm);
            let handle = draw_model_turning(
                draw,
                pos,
                PARTIAL_MODELS[0],
                Some(axis.positive()),
                axis,
                large,
                rpm,
            );
            cog | handle
        }
        // `GearMotorRenderer`: Create's pump cog, facing the motor's way.
        "dndesires:creative_gear_motor" => {
            let f = facing();
            create_kinetics::draw_create_partial(
                host,
                draw,
                pos,
                "part_pump_cog",
                f,
                TurnAxis::of(f),
                false,
                rpm,
            )
        }
        // `IndustrialFanRenderer`: the cog at the fan's speed, the propeller five times faster.
        INDUSTRIAL_FAN => {
            let f = facing();
            let back = create_kinetics::opposite(f);
            let axis = TurnAxis::of(f);
            let cog = draw_model_turning(draw, pos, PARTIAL_MODELS[1], Some(back), axis, false, rpm);
            let prop_rpm = propeller_rpm(rpm);
            let prop =
                draw_model_turning(draw, pos, PARTIAL_MODELS[2], Some(back), axis, false, prop_rpm);
            cog | prop
        }
        // `OmniGearboxRenderer`: a half shaft on each open face, a panel on each closed one.
        "dndesires:omni_gearbox" => {
            let mut drew = create_kinetics::draw_half_shafts(host, draw, pos, &ALL_DIRECTIONS);
            for d in ALL_DIRECTIONS {
                let (prop, panel) = omni_face(d);
                if create_kinetics::state_property(host, state, prop).as_deref() != Some("true") {
                    drew |= draw_model(draw, panel, pos);
                }
            }
            drew
        }
        // `PoweredFlywheelRenderer`: the flywheel, the chunk drawing nothing (a shaft block).
        "dndesires:powered_flywheel" => {
            let back = create_kinetics::opposite(facing());
            draw_model_turning(draw, pos, PARTIAL_MODELS[3], Some(back), axis(), false, rpm)
        }
        // `GoldenMixerRenderer`: Create's large shaftless cog under it, the pole and head at rest
        // height, the head turning (twice the cog's rate: `* 6 / 10`).
        GOLD_MIXER => {
            let cog = create_kinetics::draw_shaftless_cog(host, draw, pos, TurnAxis::Y, true, rpm);
            let pole = draw_model(draw, PARTIAL_MODELS[4], pos);
            let head =
                draw_model_turning(draw, pos, PARTIAL_MODELS[5], None, TurnAxis::Y, false, rpm * 2.0);
            cog | pole | head
        }
        // `HydraulicPressRenderer`: the shaft and the head at rest.
        HYDRAULIC_PRESS => {
            let shaft = create_kinetics::draw_shaft_through(host, draw, pos);
            draw.push();
            create_kinetics::rotate_to_face(draw, facing());
            let head = draw_model(draw, PARTIAL_MODELS[6], pos);
            draw.pop();
            shaft | head
        }
        // `MultiMeterRenderer` (a `ShaftRenderer`): the shaft; its heads and dial aren't drawn.
        "dndesires:multimeter" => create_kinetics::draw_shaft_through(host, draw, pos),
        // `SplitShaftRenderer`: a half shaft each side, at each side's speed.
        "dndesires:inverse_gearshift" | "dndesires:omni_speed_controller" => {
            create_kinetics::draw_half_shafts(host, draw, pos, &ALL_DIRECTIONS)
        }
        _ => false,
    }
}

pub fn register(r: &mut dyn Registrar) {
    // 1. Smart Hopper: 5 slots.
    let hop_key = r.block_key(SMART_HOPPER);
    let hslots: Vec<usize> = (0..5).collect();
    r.block_container(
        &hop_key,
        ModContainer {
            slots: 5,
            faces: std::array::from_fn(|_| hslots.clone()),
            inputs: hslots.clone(),
            outputs: hslots,
            insert_rules: Vec::new(),
            menu: None,
        },
    );
    r.block_part(hop_key, SmartHopperPart);
    let hop_be = r
        .block_entity_type("smart_hopper")
        .blocks(&[SMART_HOPPER])
        .build();
    let _ = r.block_entity_part(&hop_be, SmartHopperPart);

    // 2. Hydraulic Press: 4 input + 9 output slots + 2 fluid input tanks.
    let press_key = r.block_key(HYDRAULIC_PRESS);
    let pslots: Vec<usize> = (0..=12).collect();
    r.block_container(
        &press_key,
        ModContainer {
            slots: 13,
            faces: std::array::from_fn(|_| pslots.clone()),
            inputs: (0..=3).collect(),
            outputs: (4..=12).collect(),
            insert_rules: Vec::new(),
            menu: None,
        },
    );
    let mut press_ft = ModFluidTanks::default();
    press_ft.tanks = vec![TANK_CAP, TANK_CAP];
    press_ft.faces = std::array::from_fn(|_| vec![0, 1]);
    press_ft.inputs = vec![0, 1];
    press_ft.outputs = vec![];
    r.block_fluids(&press_key, press_ft);
    r.block_part(press_key, HydraulicPressPart);
    let press_be = r
        .block_entity_type("hydraulic_press")
        .blocks(&[HYDRAULIC_PRESS])
        .build();
    let _ = r.block_entity_part(&press_be, HydraulicPressPart);

    // 3. Fluid Hatch & Fluid Gauge.
    let fh_key = r.block_key(FLUID_HATCH);
    let mut fh_cfg = ModFluidTanks::default();
    fh_cfg.tanks = vec![TANK_CAP];
    fh_cfg.faces = std::array::from_fn(|_| vec![0]);
    fh_cfg.inputs = vec![0];
    fh_cfg.outputs = vec![0];
    r.block_fluids(&fh_key, fh_cfg);
    r.block_part(fh_key, FluidHatchPart);
    let fh_be = r
        .block_entity_type("fluid_hatch")
        .blocks(&[FLUID_HATCH])
        .build();
    let _ = r.block_entity_part(&fh_be, FluidHatchPart);

    let fg_key = r.block_key(FLUID_GAUGE);
    r.block_part(fg_key, FluidGaugePart);

    // 4. Roll Table (1-slot depot/worktable).
    let rt_key = r.block_key(ROLL_TABLE);
    r.block_container(
        &rt_key,
        ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| vec![0]),
            inputs: vec![0],
            outputs: vec![0],
            insert_rules: Vec::new(),
            menu: None,
        },
    );
    r.block_part(rt_key, RollTablePart);
    let _ = r
        .block_entity_type("roll_table")
        .blocks(&[ROLL_TABLE])
        .build();

    // 5. Spud Sentry (1-slot potato ammo turret).
    if let Ok(mut ammo) = AMMO_KEYS.write() {
        *ammo = vec![
            r.item_key("minecraft:potato"),
            r.item_key("minecraft:baked_potato"),
            r.item_key("minecraft:poisonous_potato"),
            r.item_key("minecraft:carrot"),
        ];
    }
    let ss_key = r.block_key(SPUD_SENTRY);
    r.block_container(
        &ss_key,
        ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| vec![0]),
            inputs: vec![0],
            outputs: vec![],
            insert_rules: Vec::new(),
            menu: None,
        },
    );
    r.block_part(ss_key, SpudSentryPart);
    let ss_be = r
        .block_entity_type("spud_sentry")
        .blocks(&[SPUD_SENTRY])
        .build();
    let _ = r.block_entity_part(&ss_be, SpudSentryPart);

    // 6. Asphalt speed boost.
    for id in ASPHALT_BLOCKS {
        let ak = r.block_key(id);
        r.block_part(ak, AsphaltPart);
    }

    // 7. Handheld breaker tools.
    for id in [
        "dndesires:handheld_drill",
        "dndesires:handheld_saw",
        "dndesires:gatling_breaker",
    ] {
        let ik = r.item_key(id);
        r.item_part(ik, HandheldToolPart);
    }

    // 8. PR2 Kinetic blocks.
    let kin_be = r
        .block_entity_type("dndesires_kinetic")
        .blocks(&KINETIC_BLOCKS)
        .build();
    let _ = r.block_entity_part(&kin_be, KineticMachinePart);

    #[cfg(not(test))]
    register_kinetic_parts(r, &press_be, &kin_be);
}

#[cfg(not(test))]
fn register_kinetic_parts(
    r: &mut dyn Registrar,
    press_be: &mod_api::BlockEntityTypeKey,
    kin_be: &mod_api::BlockEntityTypeKey,
) {
    use create::api::kinetics::{Axis, Cog, KineticPart, Rotation, register_part};

    let _ = register_part(r, HYDRAULIC_PRESS, press_be, |q| {
        let facing = q.property("facing").unwrap_or("north");
        let axis = create_kinetics::horizontal_perpendicular_axis(facing);
        Some(KineticPart::shaft(axis).with_impact(8.0))
    });

    let _ = register_part(r, "dndesires:cog_crank", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        let active = matches!(q.data.get(&"CrankTicks".into()), Some(Tag::Int(n)) if *n > 0);
        let part = KineticPart::shaft(axis).with_cog(Cog::Small);
        Some(if active { part.generating(32.0, 8.0) } else { part })
    });

    let _ = register_part(r, "dndesires:large_cog_crank", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        let active = matches!(q.data.get(&"CrankTicks".into()), Some(Tag::Int(n)) if *n > 0);
        let part = KineticPart::shaft(axis).with_cog(Cog::Large);
        Some(if active { part.generating(32.0, 8.0) } else { part })
    });

    let _ = register_part(r, "dndesires:creative_gear_motor", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(Direction::North);
        let rpm = match q.data.get(&"TargetRpm".into()) {
            Some(Tag::Int(n)) => *n as f32,
            _ => 16.0,
        };
        Some(KineticPart::half(face).generating(rpm, 16_384.0))
    });

    let _ = register_part(r, INDUSTRIAL_FAN, kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(Direction::North);
        Some(KineticPart::half(create_kinetics::opposite(face)).with_impact(2.0))
    });

    let _ = register_part(r, "dndesires:inverse_gearshift", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        Some(KineticPart::shaft(axis).with_rotation(Rotation::Split(-1.0)))
    });

    let _ = register_part(r, "dndesires:omni_gearbox", kin_be, |q| {
        let mut p = KineticPart::gearbox(Axis::Y);
        p.shafts = [
            q.property("bottom_shaft") == Some("true"),
            q.property("top_shaft") == Some("true"),
            q.property("north_shaft") == Some("true"),
            q.property("south_shaft") == Some("true"),
            q.property("west_shaft") == Some("true"),
            q.property("east_shaft") == Some("true"),
        ];
        Some(p)
    });

    let _ = register_part(r, "dndesires:omni_speed_controller", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        let ratio = match q.data.get(&"SpeedRatio".into()) {
            Some(Tag::Float(bits)) => {
                let v = f32::from_bits(*bits);
                if v.is_finite() && v.abs() >= 0.1 { v } else { 1.0 }
            }
            _ => 1.0,
        };
        Some(
            KineticPart::shaft(axis)
                .with_cog(Cog::Large)
                .with_rotation(Rotation::Split(ratio)),
        )
    });

    let _ = register_part(r, "dndesires:powered_flywheel", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        Some(KineticPart::shaft(axis).with_impact(0.0))
    });

    let _ = register_part(r, "dndesires:stirling_engine", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(Direction::North);
        let on = matches!(q.data.get(&"StirlingOn".into()), Some(Tag::Byte(b)) if *b != 0);
        let part = KineticPart::half(face);
        Some(if on { part.generating(16.0, 32.0) } else { part })
    });

    let _ = register_part(r, "dndesires:multimeter", kin_be, |q| {
        let facing = q.property("facing").unwrap_or("north");
        let along_first = q.property("axis_along_first") == Some("true");
        let axis_str = multimeter_axis(facing, along_first);
        let axis = create_kinetics::parse_axis(axis_str).unwrap_or(Axis::X);
        Some(KineticPart::shaft(axis))
    });

    let _ = register_part(r, GOLD_MIXER, kin_be, |_| {
        let mut p = KineticPart::shaft(Axis::Y).with_cog(Cog::Small).with_impact(4.0);
        // Cog-only: no shafts on Up or Down.
        p.shafts = [false; 6];
        Some(p)
    });
}

fn parse_processing_recipes(cx: &dyn ReloadContext, types: &[&str]) -> Vec<ProcessingRecipe> {
    let mut out = Vec::new();
    for &ty in types {
        for r in cx.recipes_of_type(ty).iter() {
            let mut item_inputs = Vec::new();
            let mut fluid_inputs = Vec::new();
            if let Some(arr) = r.json.get("ingredients").and_then(|v| v.as_array()) {
                for ing in arr {
                    if ing.is_object()
                        && (ing.get("fluid").is_some() || ing.get("tag").is_some())
                        && ing.get("amount").is_some()
                    {
                        let amt = ing.get("amount").and_then(|v| v.as_u64()).unwrap_or(250) as u32;
                        fluid_inputs.push(FluidIngredient {
                            fluid_id: ing.get("fluid").and_then(|v| v.as_str()).map(str::to_owned),
                            fluid_tag: ing.get("tag").and_then(|v| v.as_str()).map(str::to_owned),
                            amount: amt.max(1),
                        });
                    } else if let Ok(Some(resolved)) = cx.recipe_ingredient(&ing.to_string()) {
                        let set: HashSet<ItemKey> = resolved
                            .items
                            .iter()
                            .filter_map(|id| cx.item_key(&Identifier::parse(id).ok()?))
                            .collect();
                        if !set.is_empty() {
                            item_inputs.push(set);
                        }
                    }
                }
            }
            let mut item_outputs = Vec::new();
            let mut fluid_outputs = Vec::new();
            if let Some(arr) = r.json.get("results").and_then(|v| v.as_array()) {
                for res in arr {
                    if let Some(amt) = res.get("amount").and_then(|v| v.as_u64())
                        && let Some(fid) = res.get("id").and_then(|v| v.as_str())
                    {
                        fluid_outputs.push(RecipeOutputFluid {
                            fluid_id: fid.to_owned(),
                            amount: amt as u32,
                        });
                    } else if let Ok(Some(stack)) = cx.recipe_result(&res.to_string()) {
                        let chance = res.get("chance").and_then(|v| v.as_f64()).unwrap_or(1.0);
                        item_outputs.push(RecipeOutputItem { stack, chance });
                    }
                }
            }
            if item_inputs.is_empty() && fluid_inputs.is_empty() {
                continue;
            }
            if item_outputs.is_empty() && fluid_outputs.is_empty() {
                continue;
            }
            let heat_requirement = r
                .json
                .get("heat_requirement")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            out.push(ProcessingRecipe {
                item_inputs,
                fluid_inputs,
                item_outputs,
                fluid_outputs,
                heat_requirement,
            });
        }
    }
    out
}

pub fn load(cx: &dyn ReloadContext) {
    let press = parse_processing_recipes(cx, &["dndesires:hydraulic_compacting", "create:pressing"]);
    let mixing = parse_processing_recipes(cx, &["create:mixing"]);
    let mut press_keys = HashSet::new();
    for r in &press {
        for ing in &r.item_inputs {
            press_keys.extend(ing.iter().copied());
        }
    }
    if let Ok(mut w) = VALID_PRESS_ITEMS.write() {
        *w = press_keys;
    }
    PRESS_RECIPES.with_borrow_mut(|l| *l = press);
    MIXING_RECIPES.with_borrow_mut(|l| *l = mixing);
}

fn check_heat_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], required: &str) -> bool {
    if required.is_empty() || required == "none" {
        return true;
    }
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    let Some(id) = state.block().id(host) else {
        return false;
    };
    let facts = host.block_states();
    let blaze = state.property(&facts, "blaze").ok().flatten();
    heat_satisfies(id, blaze, required)
}

fn check_heat_below(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], required: &str) -> bool {
    if required.is_empty() || required == "none" {
        return true;
    }
    check_heat_at(host, level, [pos[0], pos[1] - 1, pos[2]], required)
        || check_heat_at(host, level, [pos[0], pos[1] - 2, pos[2]], required)
        || check_heat_at(host, level, [pos[0], pos[1] - 3, pos[2]], required)
}

fn fluid_matches_ing(host: &dyn ServerHost, fk: FluidKey, ing: &FluidIngredient) -> bool {
    if let Some(ref fid) = ing.fluid_id {
        return fk.id(host) == Some(fid.as_str());
    }
    if let Some(ref tag) = ing.fluid_tag {
        let clean = tag.trim_start_matches('#');
        if let Ok(ident) = Identifier::parse(clean) {
            let tags = host.tags();
            let tk: TagKey<FluidKey> = match tags.key(&ident) {
                Some(k) => k.typed(),
                None => return false,
            };
            return fk.is_in_tag(tags, tk).unwrap_or(false);
        }
    }
    false
}

fn find_matching_recipe(
    host: &mut dyn ServerHost,
    recipes: &[ProcessingRecipe],
    items_cap: &mod_api::Capability<dyn ResourceHandler<ItemResource>>,
    fluids_cap: Option<&mod_api::Capability<dyn ResourceHandler<FluidResource>>>,
    level: LevelRef,
    heat_check_pos: [i32; 3],
    check_below: bool,
) -> Option<ProcessingRecipe> {
    let n_slots = items_cap.size(host);
    let mut avail_items: Vec<(ItemKey, u32)> = Vec::new();
    for s in 0..n_slots {
        let amt = items_cap.amount(host, s);
        if amt > 0
            && let Some(res) = items_cap.resource(host, s)
        {
            avail_items.push((res.item(), amt));
        }
    }
    let mut avail_fluids: Vec<(FluidKey, u32)> = Vec::new();
    if let Some(fc) = fluids_cap {
        for t in 0..fc.size(host) {
            let amt = fc.amount(host, t);
            if amt > 0
                && let Some(res) = fc.resource(host, t)
                && let Some(fk) = res.fluid().key()
            {
                avail_fluids.push((fk, amt));
            }
        }
    }

    for rec in recipes {
        if check_below {
            if !check_heat_below(&*host, level, heat_check_pos, &rec.heat_requirement) {
                continue;
            }
        } else if !check_heat_at(&*host, level, heat_check_pos, &rec.heat_requirement) {
            continue;
        }
        // Match item counts greedily.
        let mut item_counts = avail_items.clone();
        let mut items_ok = true;
        for ing in &rec.item_inputs {
            if let Some((_, count)) = item_counts
                .iter_mut()
                .find(|(k, c)| *c > 0 && ing.contains(k))
            {
                *count -= 1;
            } else {
                items_ok = false;
                break;
            }
        }
        if !items_ok {
            continue;
        }
        // Match fluid inputs.
        let mut fluid_counts = avail_fluids.clone();
        let mut fluids_ok = true;
        for fing in &rec.fluid_inputs {
            if let Some((_, amt)) = fluid_counts
                .iter_mut()
                .find(|(fk, a)| *a >= fing.amount && fluid_matches_ing(&*host, *fk, fing))
            {
                *amt -= fing.amount;
            } else {
                fluids_ok = false;
                break;
            }
        }
        if fluids_ok {
            return Some(rec.clone());
        }
    }
    None
}

fn execute_processing_recipe(
    host: &mut dyn ServerHost,
    items_cap: &mod_api::Capability<dyn ResourceHandler<ItemResource>>,
    fluids_cap: Option<&mod_api::Capability<dyn ResourceHandler<FluidResource>>>,
    rec: &ProcessingRecipe,
    roll_seed: u64,
    only_item_outputs: bool,
) -> bool {
    // Snapshot resources to consume before opening transaction.
    let n_slots = items_cap.size(host);
    let mut slot_resources: Vec<(ItemResource, u32)> = Vec::new();
    for s in 0..n_slots {
        let amt = items_cap.amount(host, s);
        if amt > 0
            && let Some(res) = items_cap.resource(host, s)
        {
            slot_resources.push((res, amt));
        }
    }
    let mut fluid_resources: Vec<(FluidKey, FluidResource, u32)> = Vec::new();
    if let Some(fc) = fluids_cap {
        for t in 0..fc.size(host) {
            let amt = fc.amount(host, t);
            if amt > 0
                && let Some(res) = fc.resource(host, t)
                && let Some(fk) = res.fluid().key()
            {
                fluid_resources.push((fk, res, amt));
            }
        }
    }

    let mut to_consume_items: Vec<ItemResource> = Vec::new();
    for ing in &rec.item_inputs {
        if let Some((res, amt)) = slot_resources
            .iter_mut()
            .find(|(r, c)| *c > 0 && ing.contains(&r.item()))
        {
            *amt -= 1;
            to_consume_items.push(res.clone());
        } else {
            return false;
        }
    }
    let mut to_consume_fluids: Vec<(FluidResource, u32)> = Vec::new();
    for fing in &rec.fluid_inputs {
        if let Some((_, res, amt)) = fluid_resources
            .iter_mut()
            .find(|(fk, _, a)| *a >= fing.amount && fluid_matches_ing(&*host, *fk, fing))
        {
            *amt -= fing.amount;
            to_consume_fluids.push((res.clone(), fing.amount));
        } else {
            return false;
        }
    }

    let mut rolled_items: Vec<ItemStack> = Vec::new();
    for (idx, out) in rec.item_outputs.iter().enumerate() {
        if out.chance >= 1.0 {
            rolled_items.push(out.stack.clone());
        } else if out.chance > 0.0 {
            let h = splitmix64(roll_seed.wrapping_add(idx as u64));
            let unit = (h & 0xFFFF_FFFF) as f64 / f64::from(u32::MAX);
            if unit <= out.chance {
                rolled_items.push(out.stack.clone());
            }
        }
    }

    let mut fluid_out_res: Vec<(FluidResource, u32)> = Vec::new();
    if !only_item_outputs {
        for fout in &rec.fluid_outputs {
            if let Some(fk) = host.fluid_key(&fout.fluid_id) {
                fluid_out_res.push((FluidResource::of(&FluidStack::new(fk, 1)), fout.amount));
            }
        }
    }

    host.transaction(|host, tx| -> Result<(), ()> {
        for res in &to_consume_items {
            if items_cap.extract(host, tx, res, 1).map_err(drop)? != 1 {
                return Err(());
            }
        }
        if let Some(fc) = fluids_cap {
            for (fres, amt) in &to_consume_fluids {
                if fc.extract(host, tx, fres, *amt).map_err(drop)? != *amt {
                    return Err(());
                }
            }
        }
        for out in &rolled_items {
            let res = ItemResource::of(out);
            let want = out.count();
            if items_cap.insert(host, tx, &res, want).map_err(drop)? != want {
                return Err(());
            }
        }
        if let Some(fc) = fluids_cap {
            for (fres, amt) in &fluid_out_res {
                if fc.insert(host, tx, fres, *amt).map_err(drop)? != *amt {
                    return Err(());
                }
            }
        }
        Ok(())
    })
    .is_ok()
}

struct KineticMachinePart;

#[mod_api::sunrise_part]
impl BlockPart for KineticMachinePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for KineticMachinePart {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        if draw_kinetic(host, event) {
            create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
        }
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, crank_ticks, stirling_on, timer)) = event.subject.with_view(|v| {
            let ct = match v.nbt().get(&"CrankTicks".into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            let st = matches!(v.nbt().get(&"StirlingOn".into()), Some(Tag::Byte(b)) if *b != 0);
            let tm = match v.nbt().get(&TIMER.into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (v.position(), v.level(), ct, st, tm)
        }) else {
            return;
        };
        let block_id = {
            let host = event.subject.host();
            let Some(block_id) = level
                .block_state(&*host, pos)
                .and_then(|s| s.block().id(&*host).map(str::to_owned))
            else {
                return;
            };
            block_id
        };

        if matches!(
            block_id.as_str(),
            "dndesires:cog_crank" | "dndesires:large_cog_crank"
        ) && crank_ticks > 0
        {
            let next = crank_ticks - 1;
            event
                .subject
                .with_view(|mut v| v.set_nbt("CrankTicks".into(), Some(Tag::Int(next))));
            if next == 0 {
                let host = event.subject.host();
                let _ = create_kinetics::refresh(host, level, pos);
            }
            return;
        }

        if block_id == "dndesires:stirling_engine" {
            let heated = {
                let host = event.subject.host();
                let facts = host.block_states();
                if let Some(state) = level.block_state(&*host, pos) {
                    let face = state.property(&facts, "face").ok().flatten().unwrap_or("wall");
                    let facing = state
                        .property(&facts, "facing")
                        .ok()
                        .flatten()
                        .unwrap_or("north");
                    let heat_pos = stirling_heat_pos(pos, face, facing);
                    check_heat_at(&*host, level, heat_pos, "heated")
                } else {
                    false
                }
            };
            if heated != stirling_on {
                event.subject.with_view(|mut v| {
                    v.set_nbt(
                        "StirlingOn".into(),
                        Some(Tag::Byte(if heated { 1 } else { 0 })),
                    );
                });
                let host = event.subject.host();
                let _ = create_kinetics::refresh(host, level, pos);
            }
            return;
        }

        if block_id == INDUSTRIAL_FAN {
            let host = event.subject.host();
            let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, pos);
            if rpm < 1.0 {
                return;
            }
            let facing = level
                .block_state(&*host, pos)
                .and_then(|s| {
                    let facts = host.block_states();
                    s.property(&facts, "facing").ok().flatten().map(str::to_owned)
                })
                .unwrap_or_else(|| "north".to_owned());
            let dir_vec = match facing.as_str() {
                "down" => [0, -1, 0],
                "up" => [0, 1, 0],
                "north" => [0, 0, -1],
                "south" => [0, 0, 1],
                "west" => [-1, 0, 0],
                _ => [1, 0, 0],
            };
            let max_reach = (rpm / 16.0).clamp(2.0, 12.0).floor() as i32;
            let mut clear_reach = 0;
            for step in 1..=max_reach {
                let bp = [
                    pos[0] + dir_vec[0] * step,
                    pos[1] + dir_vec[1] * step,
                    pos[2] + dir_vec[2] * step,
                ];
                let blocked = level
                    .block_state(&*host, bp)
                    .and_then(|s| s.block().id(&*host))
                    .is_some_and(|id| id != "minecraft:air" && id != "minecraft:water");
                if blocked {
                    break;
                }
                clear_reach = step;
            }
            if clear_reach <= 0 {
                return;
            }
            let p1 = [
                f64::from(pos[0] + dir_vec[0]),
                f64::from(pos[1] + dir_vec[1]),
                f64::from(pos[2] + dir_vec[2]),
            ];
            let p2 = [
                f64::from(pos[0] + dir_vec[0] * clear_reach) + 1.0,
                f64::from(pos[1] + dir_vec[1] * clear_reach) + 1.0,
                f64::from(pos[2] + dir_vec[2] * clear_reach) + 1.0,
            ];
            let min = [p1[0].min(p2[0]), p1[1].min(p2[1]), p1[2].min(p2[2])];
            let max = [p1[0].max(p2[0]), p1[1].max(p2[1]), p1[2].max(p2[2])];
            let mut entities: Vec<EntityRef> = Vec::new();
            let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
                entities.push(e);
                ControlFlow::Continue(())
            });
            let push = (f64::from(rpm) / 256.0).clamp(0.08, 0.45);
            for e in entities {
                if let Some(mut v) = e.delta_movement(&*host) {
                    v[0] += f64::from(dir_vec[0]) * push;
                    v[1] += f64::from(dir_vec[1]) * push;
                    v[2] += f64::from(dir_vec[2]) * push;
                    let _ = e.set_delta_movement(host, v);
                    let _ = e.sync_velocity(host);
                }
            }
            return;
        }

        if block_id == GOLD_MIXER {
            let host = event.subject.host();
            let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, pos);
            if rpm < 1.0 {
                return;
            }
            let basin_pos = [pos[0], pos[1] - 2, pos[2]];
            let has_basin = level
                .block_state(&*host, basin_pos)
                .and_then(|s| s.block().id(&*host))
                == Some("create:basin");
            if !has_basin {
                return;
            }
            let Some(items_cap) = level.capability(host, &ITEMS, basin_pos, None) else {
                return;
            };
            let fluids_cap = level.capability(host, &FLUIDS, basin_pos, None);
            let heat_pos = [basin_pos[0], basin_pos[1] - 1, basin_pos[2]];
            let matched = MIXING_RECIPES.with_borrow(|recipes| {
                find_matching_recipe(
                    host,
                    recipes,
                    &items_cap,
                    fluids_cap.as_ref(),
                    level,
                    heat_pos,
                    false,
                )
            });
            let Some(rec) = matched else {
                if timer != 0 {
                    event
                        .subject
                        .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(0))));
                }
                return;
            };
            let step = ((rpm / 16.0) as i32).clamp(1, 32);
            let next = timer + step;
            if next >= 60 {
                let gt = level.game_time(&*host).unwrap_or(0) as u64;
                if execute_processing_recipe(
                    host,
                    &items_cap,
                    fluids_cap.as_ref(),
                    &rec,
                    gt ^ (pos[0] as u64),
                    false,
                ) {
                    event
                        .subject
                        .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(0))));
                }
            } else {
                event
                    .subject
                    .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(next))));
            }
        }
    }
}

pub fn crank_click(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(be) = host.block_entity(level, pos) else {
        return false;
    };
    let _ = be.merge_data(host, Compound::from([("CrankTicks".into(), Tag::Int(10))]));
    create_kinetics::refresh(host, level, pos)
}

pub fn cycle_creative_motor(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    sneaking: bool,
) -> Option<i32> {
    let be = host.block_entity(level, pos)?;
    let cur = be
        .data(&*host)
        .and_then(|d| match d.get(&"TargetRpm".into()) {
            Some(Tag::Int(n)) => Some(*n),
            _ => None,
        })
        .unwrap_or(16);
    let next = (cur + if sneaking { -16 } else { 16 }).clamp(-256, 256);
    let _ = be.merge_data(host, Compound::from([("TargetRpm".into(), Tag::Int(next))]));
    let _ = create_kinetics::refresh(host, level, pos);
    Some(next)
}

pub fn cycle_omni_speed_controller(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    sneaking: bool,
) -> Option<f32> {
    let be = host.block_entity(level, pos)?;
    let cur = be
        .data(&*host)
        .and_then(|d| match d.get(&"SpeedRatio".into()) {
            Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
            _ => None,
        })
        .unwrap_or(1.0);
    let next = next_speed_ratio(cur, sneaking);
    let _ = be.merge_data(
        host,
        Compound::from([("SpeedRatio".into(), Tag::Float(next.to_bits()))]),
    );
    let _ = create_kinetics::refresh(host, level, pos);
    Some(next)
}

struct SmartHopperPart;

#[mod_api::sunrise_part]
impl BlockPart for SmartHopperPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let face = match event.context.source {
            PlacementSource::Player { .. } => smart_hopper_facing(event.context.face),
            _ => return None,
        };
        Some(Some(
            level
                .state_with_property(event.state, "facing", face)
                .unwrap_or(event.state),
        ))
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for SmartHopperPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((state, pos, level, tick)) = event.subject.with_view(|v| {
            let t = match v.nbt().get(&TIMER.into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (v.state(), v.position(), v.level(), t)
        }) else {
            return;
        };
        let host = event.subject.host();
        let powered = level.has_neighbor_signal(&*host, pos);
        {
            let facts = host.block_states();
            let was_powered = state.property(&facts, "powered").ok().flatten() == Some("true");
            if powered != was_powered
                && let Ok(next_state) = state.with(&facts, "powered", if powered { "true" } else { "false" })
            {
                let _ = level.set_block(
                    host,
                    pos,
                    next_state,
                    BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE,
                );
            }
        }
        if powered {
            return;
        }
        if tick > 0 {
            event
                .subject
                .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(tick - 1))));
            return;
        }
        // Pull up to 16 items from container above into self.
        let above = [pos[0], pos[1] + 1, pos[2]];
        if let (Some(src), Some(dst)) = (
            level.capability(host, &ITEMS, above, Some(Direction::Down)),
            level.capability(host, &ITEMS, pos, Some(Direction::Up)),
        ) {
            transfer_items(host, &src, &dst, 16);
        }
        // Push up to 16 items from self into container in facing direction.
        let facing = {
            let facts = host.block_states();
            state
                .property(&facts, "facing")
                .ok()
                .flatten()
                .map(str::to_owned)
                .unwrap_or_else(|| "down".to_owned())
        };
        let (offset, dst_side) = match facing.as_str() {
            "north" => ([0, 0, -1], Direction::South),
            "south" => ([0, 0, 1], Direction::North),
            "west" => ([-1, 0, 0], Direction::East),
            "east" => ([1, 0, 0], Direction::West),
            _ => ([0, -1, 0], Direction::Up),
        };
        let target = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        if let (Some(src), Some(dst)) = (
            level.capability(host, &ITEMS, pos, None),
            level.capability(host, &ITEMS, target, Some(dst_side)),
        ) {
            transfer_items(host, &src, &dst, 16);
        }
        event
            .subject
            .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(4))));
    }
}

fn transfer_items(
    host: &mut dyn ServerHost,
    src: &mod_api::Capability<dyn ResourceHandler<ItemResource>>,
    dst: &mod_api::Capability<dyn ResourceHandler<ItemResource>>,
    max: u32,
) {
    let slots = src.size(host);
    for slot in 0..slots {
        let amt = src.amount(host, slot);
        if amt == 0 {
            continue;
        }
        let Some(res) = src.resource(host, slot) else {
            continue;
        };
        let want = amt.min(max);
        let mut partial = None;
        let moved = host.transaction(|host, tx| -> Result<u32, ()> {
            let taken = src.extract(host, tx, &res, want).map_err(drop)?;
            if taken == 0 {
                return Err(());
            }
            let put = dst.insert(host, tx, &res, taken).map_err(drop)?;
            if put == taken {
                Ok(put)
            } else {
                if put > 0 {
                    partial = Some(put);
                }
                Err(())
            }
        });
        if moved.is_ok() {
            return;
        }
        if let Some(exact) = partial {
            let second = host.transaction(|host, tx| -> Result<u32, ()> {
                let taken = src.extract(host, tx, &res, exact).map_err(drop)?;
                if taken == 0 {
                    return Err(());
                }
                let put = dst.insert(host, tx, &res, taken).map_err(drop)?;
                if put == taken { Ok(put) } else { Err(()) }
            });
            if second.is_ok() {
                return;
            }
        }
    }
}

struct HydraulicPressPart;

#[mod_api::sunrise_part]
impl BlockPart for HydraulicPressPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        if fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, None)
        {
            return Some(InteractionResult::Success);
        }
        let stack = click.stack?;
        let valid = VALID_PRESS_ITEMS
            .read()
            .map(|s| s.contains(&stack.item()))
            .unwrap_or(false);
        if !valid {
            return None;
        }
        let be = host.block_entity(level, click.pos)?;
        put_in_slots(host, be, player, click.hand, stack, PRESS_INPUT_SLOTS)
            .then_some(InteractionResult::Success)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            let level = host.level(event.click.dimension.key().id())?;
            let be = host.block_entity(level, event.click.pos)?;
            let player = host.player(event.click.player)?;
            if !take_out(host, be, player, PRESS_OUTPUT_SLOTS) {
                take_out(host, be, player, PRESS_INPUT_SLOTS);
            }
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for HydraulicPressPart {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        if draw_kinetic(host, event) {
            create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
        }
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let valid = VALID_PRESS_ITEMS
            .read()
            .map(|s| s.contains(&event.stack.item()))
            .unwrap_or(false);
        Some(event.slot < 4 && valid)
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, timer)) = event.subject.with_view(|v| {
            let t = match v.nbt().get(&TIMER.into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (v.position(), v.level(), t)
        }) else {
            return;
        };
        let host = event.subject.host();
        let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, pos);
        if rpm < 1.0 {
            return;
        }
        let Some(items_cap) = level.capability(host, &ITEMS, pos, None) else {
            return;
        };
        let fluids_cap = level.capability(host, &FLUIDS, pos, None);
        let matched = PRESS_RECIPES.with_borrow(|recipes| {
            find_matching_recipe(
                host,
                recipes,
                &items_cap,
                fluids_cap.as_ref(),
                level,
                pos,
                true,
            )
        });
        let Some(rec) = matched else {
            if timer != 0 {
                event
                    .subject
                    .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(0))));
            }
            return;
        };
        let step = ((rpm / 16.0) as i32).clamp(1, 64);
        let next = if timer <= 0 { DURATION } else { timer - step };
        if next <= 0 {
            let gt = level.game_time(&*host).unwrap_or(0) as u64;
            if execute_processing_recipe(
                host,
                &items_cap,
                fluids_cap.as_ref(),
                &rec,
                gt ^ (pos[0] as u64) ^ ((pos[2] as u64) << 16),
                true,
            ) {
                event
                    .subject
                    .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(0))));
            }
        } else {
            event
                .subject
                .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(next))));
        }
    }
}

struct FluidHatchPart;

#[mod_api::sunrise_part]
impl BlockPart for FluidHatchPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, None)
            .then_some(InteractionResult::Success)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        if let Some(tanks) = level.capability(host, &FLUIDS, click.pos, None) {
            let amt = tanks.amount_int(host, 0);
            let msg = if amt > 0
                && let Some(res) = tanks.resource(host, 0)
                && let Some(fk) = res.fluid().key()
                && let Some(fid) = fk.id(&*host)
            {
                Text::translate(
                    "dndesires.sunrise.fluid_hatch",
                    vec![
                        Text::literal(fid.to_owned()),
                        Text::literal(amt.to_string()),
                        Text::literal(TANK_CAP.to_string()),
                    ],
                )
            } else {
                Text::translate(
                    "dndesires.sunrise.fluid_hatch_empty",
                    vec![Text::literal(TANK_CAP.to_string())],
                )
            };
            let _ = player.action_bar(host, msg);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for FluidHatchPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((state, pos, level)) =
            event.subject.with_view(|v| (v.state(), v.position(), v.level()))
        else {
            return;
        };
        let host = event.subject.host();
        let Some(src) = level.capability(host, &FLUIDS, pos, None) else {
            return;
        };
        let amt = src.amount(host, 0);
        if amt == 0 {
            return;
        }
        let Some(res) = src.resource(host, 0) else {
            return;
        };
        let facing = {
            let facts = host.block_states();
            state
                .property(&facts, "facing")
                .ok()
                .flatten()
                .unwrap_or("north")
                .to_owned()
        };
        let back_off = match facing.as_str() {
            "north" => [0, 0, 1],
            "south" => [0, 0, -1],
            "west" => [1, 0, 0],
            _ => [-1, 0, 0],
        };
        for off in [back_off, [-back_off[0], 0, -back_off[2]]] {
            let target = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
            if let Some(dst) = level.capability(host, &FLUIDS, target, None) {
                let want = amt.min(250);
                let mut partial = None;
                let moved = host.transaction(|host, tx| -> Result<u32, ()> {
                    let taken = src.extract(host, tx, &res, want).map_err(drop)?;
                    if taken == 0 {
                        return Err(());
                    }
                    let put = dst.insert(host, tx, &res, taken).map_err(drop)?;
                    if put == taken {
                        Ok(put)
                    } else {
                        if put > 0 {
                            partial = Some(put);
                        }
                        Err(())
                    }
                });
                if moved.is_ok() {
                    return;
                }
                if let Some(exact) = partial {
                    let _ = host.transaction(|host, tx| -> Result<u32, ()> {
                        let taken = src.extract(host, tx, &res, exact).map_err(drop)?;
                        let put = dst.insert(host, tx, &res, taken).map_err(drop)?;
                        if put == taken { Ok(put) } else { Err(()) }
                    });
                    return;
                }
            }
        }
    }
}

struct FluidGaugePart;

#[mod_api::sunrise_part]
impl BlockPart for FluidGaugePart {
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        let state = level.block_state(&*host, click.pos)?;
        let facing = {
            let facts = host.block_states();
            state
                .property(&facts, "facing")
                .ok()
                .flatten()
                .unwrap_or("north")
                .to_owned()
        };
        let back_off = match facing.as_str() {
            "north" => [0, 0, 1],
            "south" => [0, 0, -1],
            "west" => [1, 0, 0],
            _ => [-1, 0, 0],
        };
        for off in [back_off, [-back_off[0], 0, -back_off[2]]] {
            let target = [click.pos[0] + off[0], click.pos[1] + off[1], click.pos[2] + off[2]];
            if let Some(tanks) = level.capability(host, &FLUIDS, target, None)
                && tanks.size(host) > 0
            {
                let amt = tanks.amount_int(host, 0);
                let cap = tanks.capacity_int(host, 0, None).max(1);
                let msg = if amt > 0
                    && let Some(res) = tanks.resource(host, 0)
                    && let Some(fk) = res.fluid().key()
                    && let Some(fid) = fk.id(&*host)
                {
                    let pct = ((f64::from(amt) / f64::from(cap)) * 100.0).round() as i32;
                    Text::translate(
                        "dndesires.sunrise.fluid_gauge",
                        vec![
                            Text::literal(fid.to_owned()),
                            Text::literal(amt.to_string()),
                            Text::literal(cap.to_string()),
                            Text::literal(pct.to_string()),
                        ],
                    )
                } else {
                    Text::translate(
                        "dndesires.sunrise.fluid_gauge_empty",
                        vec![Text::literal(cap.to_string())],
                    )
                };
                let _ = player.action_bar(host, msg);
                return Some(InteractionResult::Success);
            }
        }
        let _ = player.action_bar(
            host,
            Text::translate("dndesires.sunrise.fluid_gauge_none", vec![]),
        );
        Some(InteractionResult::Success)
    }
}

struct RollTablePart;

#[mod_api::sunrise_part]
impl BlockPart for RollTablePart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let stack = click.stack?;
        let level = host.level(click.dimension.key().id())?;
        let be = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        put_in_slots(host, be, player, click.hand, stack, 0..=0)
            .then_some(InteractionResult::Success)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            let level = host.level(event.click.dimension.key().id())?;
            let be = host.block_entity(level, event.click.pos)?;
            let player = host.player(event.click.player)?;
            take_out(host, be, player, 0..=0);
        }
        Some(InteractionResult::Success)
    }
}

struct SpudSentryPart;

fn is_ammo_key(key: ItemKey) -> bool {
    AMMO_KEYS
        .read()
        .map(|keys| keys.contains(&key))
        .unwrap_or(false)
}

#[mod_api::sunrise_part]
impl BlockPart for SpudSentryPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let stack = click.stack?;
        if !is_ammo_key(stack.item()) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let be = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        put_in_slots(host, be, player, click.hand, stack, 0..=0)
            .then_some(InteractionResult::Success)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let be = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        if player.entity().is_shift_key_down(&*host) == Some(true) {
            take_out(host, be, player, 0..=0);
            return Some(InteractionResult::Success);
        }
        let ammo = be.item_slot(&*host, 0).ok().flatten().map_or(0, |s| s.count());
        let _ = player.action_bar(
            host,
            Text::translate(
                "dndesires.sunrise.spud_sentry_ammo",
                vec![Text::literal(ammo.to_string())],
            ),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for SpudSentryPart {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.slot == 0 && is_ammo_key(event.stack.item()))
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((be, pos, level, timer)) = event.subject.with_view(|v| {
            let t = match v.nbt().get(&TIMER.into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (v.handle(), v.position(), v.level(), t)
        }) else {
            return;
        };
        if timer > 0 {
            event
                .subject
                .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(timer - 1))));
            return;
        }
        let host = event.subject.host();
        if level.has_neighbor_signal(&*host, pos) {
            return;
        }
        let Some(ammo) = be.item_slot(&*host, 0).ok().flatten() else {
            return;
        };
        let dmg = match ammo.item().id(&*host) {
            Some("minecraft:baked_potato") => 8.0_f32,
            Some("minecraft:poisonous_potato") => 4.0_f32,
            _ => 6.0_f32,
        };
        let min = [
            f64::from(pos[0]) - 12.0,
            f64::from(pos[1]) - 6.0,
            f64::from(pos[2]) - 12.0,
        ];
        let max = [
            f64::from(pos[0]) + 13.0,
            f64::from(pos[1]) + 7.0,
            f64::from(pos[2]) + 13.0,
        ];
        let mut target: Option<EntityRef> = None;
        let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
            if e.classification(&*host) == Some(MobCategory::Monster) {
                target = Some(e);
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        });
        let Some(target) = target else {
            event
                .subject
                .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(10))));
            return;
        };
        let consumed = host
            .transaction(|host, tx| -> Result<(), ()> {
                if be.set_item_slot(host, tx, 0, ammo.shrink(1)) != Ok(true) {
                    return Err(());
                }
                Ok(())
            })
            .is_ok();
        if consumed {
            let _ = target.hurt(host, "minecraft:mob_attack", dmg, None, None);
            level.play_sound(
                host,
                "minecraft:entity.generic.explode",
                [
                    f64::from(pos[0]) + 0.5,
                    f64::from(pos[1]) + 0.5,
                    f64::from(pos[2]) + 0.5,
                ],
                SoundSource::Blocks,
                0.35,
                1.6,
                None,
            );
            event
                .subject
                .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(20))));
        }
    }
}

struct AsphaltPart;

#[mod_api::sunrise_part]
impl BlockPart for AsphaltPart {
    fn block_speed_factor(&self, _cx: &dyn mod_api::LoopContext, event: &mut BlockSpeedFactorEvent) {
        event.factor = 1.4;
    }
}

struct HandheldToolPart;

#[mod_api::sunrise_part]
impl ItemPart for HandheldToolPart {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let id = event.stack.item().id(&*host)?.to_owned();
        if id != "dndesires:handheld_drill" && id != "dndesires:handheld_saw" {
            return None;
        }
        let player = host.player(event.player)?;
        let level = player.entity().level(&*host)?;
        let mut to_break: Vec<[i32; 3]> = Vec::new();
        if id == "dndesires:handheld_drill" {
            // 3x3 plane perpendicular to clicked face.
            let f = event.face;
            for a in -1..=1 {
                for b in -1..=1 {
                    let off = if f[0] != 0 {
                        [0, a, b]
                    } else if f[1] != 0 {
                        [a, 0, b]
                    } else {
                        [a, b, 0]
                    };
                    to_break.push([
                        event.pos[0] + off[0],
                        event.pos[1] + off[1],
                        event.pos[2] + off[2],
                    ]);
                }
            }
        } else {
            // Handheld Saw: BFS connected #minecraft:logs up to 48 blocks.
            let log_tag = Identifier::parse("minecraft:logs").ok()?;
            let tk: TagKey<mod_api::BlockKey> = host.tags().key(&log_tag)?.typed();
            let mut visited: HashSet<[i32; 3]> = HashSet::new();
            let mut queue: VecDeque<[i32; 3]> = VecDeque::new();
            queue.push_back(event.pos);
            visited.insert(event.pos);
            while let Some(cur) = queue.pop_front() {
                let Some(st) = level.block_state(&*host, cur) else {
                    continue;
                };
                if st.block().is_in_tag(host.tags(), tk) != Some(true) {
                    continue;
                }
                to_break.push(cur);
                if to_break.len() >= 48 {
                    break;
                }
                for dx in -1..=1 {
                    for dy in 0..=1 {
                        for dz in -1..=1 {
                            if dx == 0 && dy == 0 && dz == 0 {
                                continue;
                            }
                            let nb = [cur[0] + dx, cur[1] + dy, cur[2] + dz];
                            if visited.insert(nb) {
                                queue.push_back(nb);
                            }
                        }
                    }
                }
            }
        }

        let mut broken = 0u32;
        for target in to_break {
            let Some(st) = level.block_state(&*host, target) else {
                continue;
            };
            if st.block().id(&*host) == Some("minecraft:air") {
                continue;
            }
            // Hardness / unbreakable check: destroy_progress == 0.0 for bedrock, command blocks, etc.
            let prog = player.destroy_progress(host, level, target, st).unwrap_or(0.0);
            if prog <= 0.0 {
                continue;
            }
            if player.destroy_block(host, target, false) {
                broken += 1;
            }
        }
        if broken > 0 {
            damage_held_tool(host, player, event.hand, broken);
            return Some(InteractionResult::Success);
        }
        None
    }

    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        if event.stack.item().id(&*host) != Some("dndesires:gatling_breaker") {
            return None;
        }
        let player = host.player(event.player)?;
        let level = player.entity().level(&*host)?;
        let hit = player.entity().pick(&*host, 8.0, false)?;
        if hit.miss {
            return None;
        }
        let pos = hit.block;
        let st = level.block_state(&*host, pos)?;
        let prog = player.destroy_progress(host, level, pos, st).unwrap_or(0.0);
        if prog <= 0.0 {
            return Some(InteractionResult::Fail);
        }
        if player.destroy_block(host, pos, false) {
            damage_held_tool(host, player, event.hand, 1);
            level.play_sound(
                host,
                "minecraft:entity.arrow.shoot",
                [
                    f64::from(pos[0]) + 0.5,
                    f64::from(pos[1]) + 0.5,
                    f64::from(pos[2]) + 0.5,
                ],
                SoundSource::Players,
                0.4,
                1.5,
                None,
            );
            return Some(InteractionResult::Success);
        }
        None
    }
}

fn damage_held_tool(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, amount: u32) {
    if player.is_creative(&*host) == Some(true) || amount == 0 {
        return;
    }
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let Some(mut stack) = living
        .with_hand_item(&*host, hand, |s| s.project())
        .flatten()
    else {
        return;
    };
    let max_dmg = host.max_damage(stack.item()).unwrap_or(1561);
    let next = stack.damage().saturating_add(amount);
    if next >= max_dmg {
        let _ = living.set_hand_item(host, hand, None);
    } else {
        stack.set_damage(next);
        let _ = living.set_hand_item(host, hand, Some(stack));
    }
}

fn put_in_slots(
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
    slots: std::ops::RangeInclusive<u32>,
) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let creative = player.is_creative(&*host) == Some(true);
    let lim = host.max_stack_size(stack.item()).unwrap_or(64);
    for slot in slots {
        let ok = host.transaction(|host, tx| -> Result<(), ()> {
            let held = be.item_slot(&*host, slot).map_err(drop)?;
            if held
                .as_ref()
                .is_some_and(|h| !ItemResource::of(h).matches(stack))
            {
                return Err(());
            }
            let has = held.map_or(0, |h| h.count());
            let add = stack.count().min(lim.saturating_sub(has));
            if add == 0 {
                return Err(());
            }
            let mut now = stack.clone();
            now.set_count(has + add).map_err(drop)?;
            if be.set_item_slot(host, tx, slot, Some(now)) != Ok(true) {
                return Err(());
            }
            if !creative && living.set_hand_item(host, hand, stack.clone().shrink(add)) != Ok(true) {
                return Err(());
            }
            Ok(())
        });
        if ok.is_ok() {
            return true;
        }
    }
    false
}

fn take_out(
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    player: PlayerRef,
    slots: std::ops::RangeInclusive<u32>,
) -> bool {
    let mut any = false;
    for i in slots {
        let taken = host.transaction(|host, tx| -> Result<(), ()> {
            let stack = be.item_slot(&*host, i).map_err(drop)?.ok_or(())?;
            if be.set_item_slot(host, tx, i, None) != Ok(true) {
                return Err(());
            }
            match player.give_stack(host, stack) {
                Ok(None) => Ok(()),
                _ => Err(()),
            }
        });
        any |= taken.is_ok();
    }
    any
}

#[cfg(test)]
mod draw_tests {
    use super::*;

    #[test]
    fn the_propeller_turns_five_times_as_fast_and_never_crawls() {
        assert_eq!(propeller_rpm(0.0), 0.0);
        assert_eq!(propeller_rpm(4.0), 80.0);
        assert_eq!(propeller_rpm(-4.0), -80.0);
        assert_eq!(propeller_rpm(32.0), 160.0);
        assert_eq!(propeller_rpm(256.0), 1280.0);
    }

    #[test]
    fn each_face_of_the_omni_gearbox_has_its_own_panel() {
        let mut panels: Vec<_> = create_kinetics::ALL_DIRECTIONS
            .iter()
            .map(|&d| omni_face(d).1)
            .collect();
        panels.sort();
        panels.dedup();
        assert_eq!(panels.len(), 6);
    }
}
