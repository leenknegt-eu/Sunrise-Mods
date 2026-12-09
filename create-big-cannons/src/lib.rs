//! Create Big Cannons native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers all 12 custom `createbigcannons:*` recipe types, handles multi-block cannon loading
//! (powder charges, shells, all 7 fuzes, ram rod, worm), sub-stepped ballistic projectile
//! simulation with distinct shell detonation effects, kinetic breeches/drills/builders/loaders,
//! molten metal casting into sand moulds, autocannon ammo container `ITEMS` storage, and wrench
//! adjustments.

mod create_kinetics;
mod engine;
mod held;
mod placement;
mod saved;

use engine::{
    ActiveProjectile, CBC_RECIPE_TYPES, CannonMaterial, CannonWorld, FuzeKind, ShellKind,
    ShellSpec, barrel_scan_origin, cast_result, facing_vector, is_propellant, rotate_horizontal,
};
use mod_api::{
    self, BlockChangedEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent, BlockPart,
    BlockUpdateFlags, Compound, DataPackFilesEvent, ExplosionInteraction, ExplosionSettings, Flow,
    Hand, Hooks, HostBlockStates, HostSide, HostTransaction, Identifier, InteractionResult,
    ItemStack, LevelHost, LevelRef, LevelTickPostEvent, ModContainer, ParticleKey, ParticleOptions,
    Registrar, RegistrationContext, ReloadContext, RightClickBlockEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Tag, TagsUpdateCause, TagsUpdatedEvent, Text, UseItemOnEvent,
    UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::sync::OnceLock;

static EXPLOSION_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();
static SMOKE_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();
static CAMPFIRE_SMOKE_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();
static SPLASH_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();

#[derive(Default)]
struct LoadedRecipes {
    melting_count: usize,
}

thread_local! {
    static DROPS: RefCell<Vec<(String, [i32; 3], String)>> = const { RefCell::new(Vec::new()) };
    static WORLD: RefCell<CannonWorld> = RefCell::new(CannonWorld::default());
    static RECIPES: RefCell<LoadedRecipes> = RefCell::new(LoadedRecipes::default());
}

#[derive(Default)]
struct CreateBigCannons;

/// `overrides.json` as `data_pack_files` takes it: each file by its key.
fn overrides() -> Vec<(String, Vec<u8>)> {
    let files: mod_api::serde_json::Map<String, mod_api::serde_json::Value> =
        mod_api::serde_json::from_str(include_str!("overrides.json")).unwrap_or_default();
    files
        .into_iter()
        .map(|(key, file)| (key, file.to_string().into_bytes()))
        .collect()
}

/// How far a cannon loader reaches along its facing, in blocks.
const LOADER_REACH: i32 = 6;

struct CbcMachinePart;

#[mod_api::sunrise_part]
impl BlockPart for CbcMachinePart {}

/// The turning part a CBC kinetic block draws: the kinetic part `register` attaches to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TurningPart {
    /// A shaft through the block along the axis (`KineticPart::shaft`).
    Shaft(create_kinetics::TurnAxis),
    /// A half shaft reaching out of the face (`KineticPart::half`).
    HalfShaft(mod_api::Direction),
}

/// The axis of the cannon mount's pitch shaft: across its horizontal `facing`
/// (`CannonMountBlock.getRotationAxis`).
fn mount_shaft_axis(facing: &str) -> create_kinetics::TurnAxis {
    match facing {
        "north" | "south" => create_kinetics::TurnAxis::X,
        _ => create_kinetics::TurnAxis::Z,
    }
}

/// The turning part `block_id` draws, from its `facing` and (breeches, drills, loaders)
/// `axis_along_first`, matching the kinetic part `register` attaches to it.
fn turning_part(
    block_id: &str,
    facing: Option<&str>,
    axis_along_first: bool,
) -> Option<TurningPart> {
    use create_kinetics::TurnAxis;
    let face = || {
        facing
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North)
    };
    match block_id {
        // `CannonMountBlock.getRotationAxis`: across `facing`.
        "createbigcannons:cannon_mount" => Some(TurningPart::Shaft(mount_shaft_axis(
            facing.unwrap_or("north"),
        ))),
        // `DirectionalKineticBlock` along `facing`.
        "createbigcannons:cannon_mount_extension" => Some(TurningPart::Shaft(TurnAxis::of(face()))),
        // `YawControllerBlock.getRotationAxis`: always vertical.
        "createbigcannons:yaw_controller" => Some(TurningPart::Shaft(TurnAxis::Y)),
        // `DirectionalAxisKineticBlock` (drills, builders, loaders, sliding breeches).
        "createbigcannons:cannon_drill"
        | "createbigcannons:cannon_builder"
        | "createbigcannons:cannon_loader"
        | "createbigcannons:cast_iron_sliding_breech"
        | "createbigcannons:bronze_sliding_breech"
        | "createbigcannons:steel_sliding_breech" => Some(TurningPart::Shaft(TurnAxis::parse(
            engine::directional_axis_kinetic_axis(facing.unwrap_or("north"), axis_along_first),
        )?)),
        // `ScrewBreechBlock`: one shaft end on `facing`.
        "createbigcannons:steel_screw_breech" | "createbigcannons:nethersteel_screw_breech" => {
            Some(TurningPart::HalfShaft(face()))
        }
        _ => None,
    }
}

/// Draws the block's [`TurningPart`] shaft at the block's speed: the same shaft end or
/// through shaft its kinetic part has. True when something was drawn.
fn draw_turning_part(
    host: &dyn mod_api::ClientHost,
    event: &mut mod_api::BlockEntitySubmitEvent<'_>,
) -> bool {
    use create_kinetics::{client_rpm, draw_half_shaft, draw_shaft};
    let facts = host.block_states();
    let facing = event.state.property(&facts, "facing").ok().flatten();
    let axis_along_first = event
        .state
        .property(&facts, "axis_along_first")
        .ok()
        .flatten()
        == Some("true");
    let Some(part) = turning_part(event.block, facing, axis_along_first) else {
        return false;
    };
    let rpm = client_rpm(host, event.pos);
    let draw = &mut *event.draw;
    match part {
        TurningPart::Shaft(axis) => draw_shaft(host, draw, event.pos, axis, rpm),
        TurningPart::HalfShaft(face) => draw_half_shaft(host, draw, event.pos, face, rpm),
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for CbcMachinePart {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        if draw_turning_part(host, event) {
            create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
        }
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, state, mut progress)) = event.subject.with_view(|v| {
            let progress = match v.nbt().get(&"WorkProgress".into()) {
                Some(Tag::Int(p)) => *p,
                _ => 0,
            };
            (v.position(), v.level(), v.state(), progress)
        }) else {
            return;
        };

        let host = event.subject.host();
        let block_id = state
            .block()
            .id(host)
            .map(str::to_owned)
            .unwrap_or_default();
        let facts = host.block_states();
        let facing = state
            .property(&facts, "facing")
            .ok()
            .flatten()
            .unwrap_or("north")
            .to_owned();
        // The block's own signed speed (0 while its network is overstressed).
        let speed = create_kinetics::speed(host, level, pos).unwrap_or(0.0);
        if speed == 0.0 {
            return;
        }

        // `ScrewBreechBlockEntity.tick`: the breech opens and closes with its own rotation.
        if matches!(
            block_id.as_str(),
            "createbigcannons:steel_screw_breech" | "createbigcannons:nethersteel_screw_breech"
        ) {
            let open = {
                let facts = host.block_states();
                state
                    .property(&facts, "open")
                    .ok()
                    .flatten()
                    .unwrap_or("closed")
                    .to_owned()
            };
            let stored = event
                .subject
                .with_view(|v| match v.nbt().get(&"Progress".into()) {
                    Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
                    _ => None,
                })
                .flatten();
            let (next, next_open) = engine::screw_breech_step(stored, &open, speed, &facing);
            if stored != Some(next) {
                event.subject.with_view(|mut v| {
                    v.set_nbt("Progress".into(), Some(Tag::Float(next.to_bits())));
                });
            }
            if next_open != open {
                let host = event.subject.host();
                let next_state = {
                    let facts = host.block_states();
                    state.with(&facts, "open", next_open).ok()
                };
                if let Some(next_state) = next_state {
                    let _ = level.set_block(
                        host,
                        pos,
                        next_state,
                        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                    );
                }
            }
            return;
        }

        // The drill, builder and loader are pole movers: they extend only one way round, at
        // `speed / 512` blocks per tick, and retract the other. `progress` counts thousandths
        // of a block of travel.
        if !matches!(
            block_id.as_str(),
            "createbigcannons:cannon_drill"
                | "createbigcannons:cannon_builder"
                | "createbigcannons:cannon_loader"
        ) {
            return;
        }
        let stored_progress = progress;
        let travel = (engine::pole_extension_speed(speed, &facing) * 1000.0).round() as i32;
        progress = (progress + travel).clamp(0, LOADER_REACH * 1000);
        if progress == 0 && stored_progress == 0 {
            return;
        }
        let step_v = facing_vector(&facing);
        let step_i = [
            step_v[0].round() as i32,
            step_v[1].round() as i32,
            step_v[2].round() as i32,
        ];

        match block_id.as_str() {
            "createbigcannons:cannon_drill" => {
                // Find first `unbored_*` block in front of drill along `facing`.
                let mut target: Option<([i32; 3], String)> = None;
                for dist in 1..=8 {
                    let p = [
                        pos[0] + step_i[0] * dist,
                        pos[1] + step_i[1] * dist,
                        pos[2] + step_i[2] * dist,
                    ];
                    if let Some(st) = level.block_state(&*host, p)
                        && let Some(id) = st.block().id(&*host)
                        && let Some(rest) = id.strip_prefix("createbigcannons:unbored_")
                    {
                        let bored = format!("createbigcannons:{rest}");
                        if host.block_key(&bored).is_some() {
                            target = Some((p, bored));
                            break;
                        }
                    }
                }
                if let Some((tpos, bored_id)) = target {
                    if progress >= 1000 {
                        progress = 0;
                        if let Some(old_st) = level.block_state(&*host, tpos)
                            && let Some(new_key) = host.block_key(&bored_id)
                            && let Some(next) = copy_cannon_props(&*host, old_st, new_key)
                        {
                            let _ = level.set_block(
                                host,
                                tpos,
                                next,
                                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                            );
                            level.play_sound(
                                host,
                                "minecraft:block.grindstone.use",
                                center(tpos),
                                SoundSource::Blocks,
                                0.7,
                                1.1,
                                None,
                            );
                        }
                    }
                } else {
                    progress = 0;
                }
            }
            "createbigcannons:cannon_builder" => {
                // Completes `incomplete_*` cannon blocks along `facing`.
                let mut target: Option<([i32; 3], String)> = None;
                for dist in 1..=8 {
                    let p = [
                        pos[0] + step_i[0] * dist,
                        pos[1] + step_i[1] * dist,
                        pos[2] + step_i[2] * dist,
                    ];
                    if let Some(st) = level.block_state(&*host, p)
                        && let Some(id) = st.block().id(&*host)
                        && let Some(rest) = id.strip_prefix("createbigcannons:incomplete_")
                    {
                        let built = format!("createbigcannons:{rest}");
                        if host.block_key(&built).is_some() {
                            target = Some((p, built));
                            break;
                        }
                    }
                }
                if let Some((tpos, built_id)) = target {
                    if progress >= 1000 {
                        progress = 0;
                        if let Some(old_st) = level.block_state(&*host, tpos)
                            && let Some(new_key) = host.block_key(&built_id)
                            && let Some(next) = copy_cannon_props(&*host, old_st, new_key)
                        {
                            let _ = level.set_block(
                                host,
                                tpos,
                                next,
                                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                            );
                            level.play_sound(
                                host,
                                "minecraft:block.anvil.use",
                                center(tpos),
                                SoundSource::Blocks,
                                0.6,
                                1.2,
                                None,
                            );
                        }
                    }
                } else {
                    progress = 0;
                }
            }
            "createbigcannons:cannon_loader" => {
                // Rams the first unrammed loaded cannon mount/breech along `facing` that the
                // extended loader has reached: `dist - 1` blocks of travel, within its reach.
                let dim = level.dimension().id(&*host).unwrap_or("").to_owned();
                for dist in 1..=LOADER_REACH {
                    if progress == 0 || progress < (dist - 1) * 1000 {
                        break;
                    }
                    let p = [
                        pos[0] + step_i[0] * dist,
                        pos[1] + step_i[1] * dist,
                        pos[2] + step_i[2] * dist,
                    ];
                    let rammed = WORLD.with_borrow_mut(|w| {
                        w.mounts.get_mut(&(dim.clone(), p)).is_some_and(|l| l.ram())
                    });
                    if rammed {
                        level.play_sound(
                            host,
                            "minecraft:block.piston.extend",
                            center(p),
                            SoundSource::Blocks,
                            0.7,
                            1.0,
                            None,
                        );
                        break;
                    }
                }
            }
            _ => {}
        }
        if progress != stored_progress {
            event
                .subject
                .with_view(|mut v| v.set_nbt("WorkProgress".into(), Some(Tag::Int(progress))));
        }
    }
}

struct AmmoContainerPart;

#[mod_api::sunrise_part]
impl BlockPart for AmmoContainerPart {
    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let stack = click.stack?;
        let item_id = stack.item().id(&*host)?.to_owned();
        if !item_id.contains("autocannon") && !item_id.contains("machine_gun") {
            return None;
        }
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        let be = host.block_entity(level, click.pos)?;
        let living = host.living(player.entity())?;
        let creative = player.is_creative(&*host) == Some(true);

        let inserted = host
            .transaction(|host, tx| -> Result<(), ()> {
                for slot in 0..9u32 {
                    let cur = be.item_slot(&*host, slot).map_err(|_| ())?;
                    let limit = host.max_stack_size(stack.item()).unwrap_or(64);
                    if let Some(existing) = cur {
                        if mod_api::ItemResource::of(&existing).matches(stack)
                            && existing.count() < limit
                        {
                            let add = stack.count().min(limit - existing.count());
                            let mut next = existing.clone();
                            next.set_count(existing.count() + add).map_err(|_| ())?;
                            if be.set_item_slot(host, tx, slot, Some(next)) == Ok(true) {
                                if !creative {
                                    let _ = living.set_hand_item(
                                        host,
                                        click.hand,
                                        stack.clone().shrink(add),
                                    );
                                }
                                return Ok(());
                            }
                        }
                    } else if be.set_item_slot(host, tx, slot, Some(stack.clone())) == Ok(true) {
                        if !creative {
                            let _ = living.set_hand_item(host, click.hand, None);
                        }
                        return Ok(());
                    }
                }
                Err(())
            })
            .is_ok();
        if inserted {
            update_ammo_container_state(host, level, click.pos, be);
            Some(InteractionResult::Success)
        } else {
            None
        }
    }

    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        let be = host.block_entity(level, click.pos)?;
        let mut took_any = false;
        for slot in (0..9u32).rev() {
            let taken = host
                .transaction(|host, tx| -> Result<(), ()> {
                    let stack = be.item_slot(&*host, slot).map_err(|_| ())?.ok_or(())?;
                    if be.set_item_slot(host, tx, slot, None) != Ok(true) {
                        return Err(());
                    }
                    match player.give_stack(host, stack) {
                        Ok(None) => Ok(()),
                        _ => Err(()),
                    }
                })
                .is_ok();
            if taken {
                took_any = true;
                break;
            }
        }
        if took_any {
            update_ammo_container_state(host, level, click.pos, be);
            Some(InteractionResult::Success)
        } else {
            None
        }
    }
}

fn update_ammo_container_state(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    be: BlockEntityRef,
) {
    let has_items = (0..9u32).any(|i| be.item_slot(&*host, i).ok().flatten().is_some());
    let val = if has_items { "filled" } else { "empty" };
    if let Some(st) = level.block_state(&*host, pos) {
        let next = {
            let facts = host.block_states();
            st.with(&facts, "state", val).ok()
        };
        if let Some(next) = next {
            let _ = level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS);
        }
    }
}

#[mod_api::sunrise_mod]
impl Hooks for CreateBigCannons {
    /// A block gone takes its state with it; what it held drops in the level's next tick.
    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let old = level.state_block(event.old);
        if !old.is_some_and(|b| b.starts_with("createbigcannons:"))
            || old == level.state_block(event.new)
        {
            return;
        }
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if let Some(mut load) = WORLD.with_borrow_mut(|w| w.mounts.remove(&(dim.to_owned(), pos))) {
            let items = load
                .charge_items
                .drain(..)
                .chain(load.shell_item.take())
                .chain(load.fuze.map(|f| f.item_id().to_owned()));
            DROPS.with_borrow_mut(|d| d.extend(items.map(|i| (dim.to_owned(), pos, i))));
        }
    }

    /// The jar's advancements in other mods' namespaces, left out. A mod's `data/` may not hold
    /// them (`tools/upgrade-jar-data`).
    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        event.files.extend(overrides());
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if !matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            return;
        }
        let melting_count = cx.recipes_of_type("createbigcannons:melting").len();
        RECIPES.with_borrow_mut(|r| r.melting_count = melting_count);
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        saved::register(r, "createbigcannons:machines");
        for id in CBC_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        let _ = EXPLOSION_PARTICLE.set(r.particle_key("minecraft:explosion"));
        let _ = SMOKE_PARTICLE.set(r.particle_key("minecraft:large_smoke"));
        let _ = CAMPFIRE_SMOKE_PARTICLE.set(r.particle_key("minecraft:campfire_cosy_smoke"));
        let _ = SPLASH_PARTICLE.set(r.particle_key("minecraft:splash"));

        // Autocannon ammo container (`ITEMS` capability).
        let ammo_containers = [
            "createbigcannons:autocannon_ammo_container",
            "createbigcannons:creative_autocannon_ammo_container",
        ];
        for id in ammo_containers {
            let key = r.block_key(id);
            let slots: Vec<usize> = (0..9).collect();
            r.block_container(
                &key,
                ModContainer {
                    slots: 9,
                    faces: std::array::from_fn(|_| slots.clone()),
                    inputs: slots.clone(),
                    outputs: slots,
                    insert_rules: Vec::new(),
                    menu: None,
                },
            );
            r.block_part(key, AmmoContainerPart);
        }
        let ammo_be = r
            .block_entity_type("autocannon_ammo_container")
            .blocks(&ammo_containers)
            .build();
        let _ = &ammo_be;

        // Kinetic CBC machines & breeches (excluding `fixed_cannon_mount`, which is static).
        let cbc_kin_blocks = [
            "createbigcannons:cannon_mount",
            "createbigcannons:cannon_mount_extension",
            "createbigcannons:cannon_drill",
            "createbigcannons:cannon_builder",
            "createbigcannons:cannon_loader",
            "createbigcannons:yaw_controller",
            "createbigcannons:cast_iron_sliding_breech",
            "createbigcannons:bronze_sliding_breech",
            "createbigcannons:steel_sliding_breech",
            "createbigcannons:steel_screw_breech",
            "createbigcannons:nethersteel_screw_breech",
        ];
        let kin_be = r
            .block_entity_type("cbc_kinetic")
            .blocks(&cbc_kin_blocks)
            .build();
        let _ = r.block_entity_part(&kin_be, CbcMachinePart);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, KineticPart, PartQuery, register_part};

            /// `DirectionalAxisKineticBlock`: the shaft axis from `facing` and
            /// `axis_along_first`, on both ends.
            fn directional_axis_part(q: &PartQuery<'_>, impact: f32) -> Option<KineticPart> {
                let facing = q.property("facing").unwrap_or("north");
                let along_first = q.property("axis_along_first") == Some("true");
                let axis = create_kinetics::parse_axis(engine::directional_axis_kinetic_axis(
                    facing,
                    along_first,
                ))
                .unwrap_or(Axis::Y);
                Some(KineticPart::shaft(axis).with_impact(impact))
            }

            // The mount's pitch interface: its shaft ends along the axis across `facing`
            // (`CannonMountBlock.hasShaftTowards`). Its yaw interface, the shaft end on
            // `vertical_direction`, is a second kinetic block entity in the same block: no part
            // can say that.
            let _ = register_part(r, "createbigcannons:cannon_mount", &kin_be, |q| {
                let facing = q.property("facing").unwrap_or("north");
                let axis = create_kinetics::horizontal_perpendicular_axis(facing);
                Some(
                    KineticPart::shaft(axis)
                        .with_impact(engine::kinetic_impact("createbigcannons:cannon_mount")),
                )
            });
            // `CannonMountExtensionBlock`: a shaft along `facing`.
            let _ = register_part(r, "createbigcannons:cannon_mount_extension", &kin_be, |q| {
                let face = q
                    .property("facing")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(mod_api::Direction::North);
                Some(KineticPart::shaft(create_kinetics::axis_of_direction(face)))
            });
            // `YawControllerBlock`: a vertical shaft.
            let _ = register_part(r, "createbigcannons:yaw_controller", &kin_be, |_| {
                Some(KineticPart::shaft(Axis::Y))
            });
            fn drill_part(q: &PartQuery<'_>) -> Option<KineticPart> {
                directional_axis_part(q, engine::kinetic_impact("createbigcannons:cannon_drill"))
            }
            fn builder_part(q: &PartQuery<'_>) -> Option<KineticPart> {
                directional_axis_part(q, engine::kinetic_impact("createbigcannons:cannon_builder"))
            }
            fn loader_part(q: &PartQuery<'_>) -> Option<KineticPart> {
                directional_axis_part(q, engine::kinetic_impact("createbigcannons:cannon_loader"))
            }
            let _ = register_part(r, "createbigcannons:cannon_drill", &kin_be, drill_part);
            let _ = register_part(r, "createbigcannons:cannon_builder", &kin_be, builder_part);
            let _ = register_part(r, "createbigcannons:cannon_loader", &kin_be, loader_part);
            fn cast_iron_sliding(q: &PartQuery<'_>) -> Option<KineticPart> {
                directional_axis_part(
                    q,
                    engine::kinetic_impact("createbigcannons:cast_iron_sliding_breech"),
                )
            }
            fn bronze_sliding(q: &PartQuery<'_>) -> Option<KineticPart> {
                directional_axis_part(
                    q,
                    engine::kinetic_impact("createbigcannons:bronze_sliding_breech"),
                )
            }
            fn steel_sliding(q: &PartQuery<'_>) -> Option<KineticPart> {
                directional_axis_part(
                    q,
                    engine::kinetic_impact("createbigcannons:steel_sliding_breech"),
                )
            }
            let _ = register_part(
                r,
                "createbigcannons:cast_iron_sliding_breech",
                &kin_be,
                cast_iron_sliding,
            );
            let _ = register_part(
                r,
                "createbigcannons:bronze_sliding_breech",
                &kin_be,
                bronze_sliding,
            );
            let _ = register_part(
                r,
                "createbigcannons:steel_sliding_breech",
                &kin_be,
                steel_sliding,
            );
            // `ScrewBreechBlock` is a `DirectionalKineticBlock` with its one shaft end on its
            // `facing` (`hasShaftTowards`), turning on that axis.
            fn screw_breech_shaft(q: &PartQuery<'_>) -> mod_api::Direction {
                q.property("facing")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(mod_api::Direction::North)
            }
            let _ =
                register_part(r, "createbigcannons:steel_screw_breech", &kin_be, |q| {
                    Some(KineticPart::half(screw_breech_shaft(q)).with_impact(
                        engine::kinetic_impact("createbigcannons:steel_screw_breech"),
                    ))
                });
            let _ = register_part(
                r,
                "createbigcannons:nethersteel_screw_breech",
                &kin_be,
                |q| {
                    Some(KineticPart::half(screw_breech_shaft(q)).with_impact(
                        engine::kinetic_impact("createbigcannons:nethersteel_screw_breech"),
                    ))
                },
            );
        }
    }

    fn level_load(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::LevelLoadEvent<'_>,
    ) {
        saved::open(host, event.dimension, read_state);
    }

    fn world_saved(
        &self,
        host: &mut dyn ServerHost,
        _event: &mut mod_api::WorldSavedEvent,
    ) {
        saved::save(host, write_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        DROPS.with_borrow_mut(Vec::clear);
        WORLD.with_borrow_mut(CannonWorld::clear);
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let Some(level) = host.level(&dim) else {
            return;
        };
        let gone =
            DROPS.with_borrow_mut(|d| d.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
        for (_, pos, id) in gone {
            held::drop_at(host, level, pos, &id, 1);
        }

        // Redstone firing: any rammed mount/breech receiving a redstone signal fires automatically.
        let ready_mounts: Vec<[i32; 3]> = WORLD.with_borrow(|w| {
            w.mounts
                .iter()
                .filter(|((d, _), load)| d == &dim && load.ready_to_fire())
                .map(|((_, pos), _)| *pos)
                .collect()
        });
        for mpos in ready_mounts {
            if level.has_neighbor_signal(&*host, mpos) {
                let _ = fire_cannon(host, level, &dim, mpos);
            }
        }

        let mut remaining = Vec::new();
        let active: Vec<ActiveProjectile> = WORLD.with_borrow_mut(|w| {
            let mut here = Vec::new();
            let mut other = Vec::new();
            for p in w.projectiles.drain(..) {
                if p.dim == dim {
                    here.push(p);
                } else {
                    other.push(p);
                }
            }
            w.projectiles = other;
            here
        });

        for mut proj in active {
            if is_chunk_unloaded(&*host, level, proj.pos) {
                remaining.push(proj);
                continue;
            }
            let prev = proj.clone();
            let samples = proj.step_substeps();

            // Sub-stepped solid-block hit check prevents fast shells from tunneling through walls.
            let mut hit_sample = None;
            let mut entered_unloaded = false;
            for sample in samples {
                if is_chunk_unloaded(&*host, level, sample.pos) {
                    entered_unloaded = true;
                    break;
                }
                let is_solid = level
                    .block_state(&*host, sample.cell)
                    .and_then(|s| s.block().id(&*host).map(str::to_owned))
                    .is_some_and(|name| {
                        !matches!(
                            name.as_str(),
                            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                        )
                    });
                if is_solid {
                    hit_sample = Some(sample);
                    break;
                }
            }
            if entered_unloaded {
                remaining.push(prev);
                continue;
            }
            if let Some(&smoke) = SMOKE_PARTICLE.get() {
                let opts = ParticleOptions::simple(smoke);
                level.send_particles(host, &opts, None, proj.pos, [0.1, 0.1, 0.1], 0.01, 2);
            }
            if let Some(sample) = hit_sample {
                proj.pos = sample.pos;
            }

            let hit_solid = hit_sample.is_some();
            let timed_detonate = matches!(proj.fuze, Some(FuzeKind::Timed | FuzeKind::Wired))
                && proj.age_ticks >= 25;
            let prox_detonate = if proj.fuze == Some(FuzeKind::Proximity) && proj.age_ticks >= 4 {
                let min = [proj.pos[0] - 3.5, proj.pos[1] - 3.5, proj.pos[2] - 3.5];
                let max = [proj.pos[0] + 3.5, proj.pos[1] + 3.5, proj.pos[2] + 3.5];
                let mut near = false;
                let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
                    if host.living(e).is_some() {
                        near = true;
                        std::ops::ControlFlow::Break(())
                    } else {
                        std::ops::ControlFlow::Continue(())
                    }
                });
                near
            } else {
                false
            };
            if hit_solid
                && matches!(
                    proj.fuze,
                    Some(FuzeKind::DelayedImpact | FuzeKind::DelayedInertia)
                )
                && proj.delay_countdown.is_none()
            {
                proj.delay_countdown = Some(6);
            }
            let delayed_done = if let Some(ref mut c) = proj.delay_countdown {
                *c = c.saturating_sub(1);
                *c == 0
            } else {
                false
            };
            let should_explode = (hit_solid
                && !matches!(
                    proj.fuze,
                    Some(FuzeKind::DelayedImpact | FuzeKind::DelayedInertia)
                ))
                || timed_detonate
                || prox_detonate
                || delayed_done
                || proj.age_ticks >= 200
                || proj.pos[1] < -64.0;
            if should_explode {
                detonate_shell(host, level, &proj, hit_sample.map(|s| s.cell));
            } else {
                remaining.push(proj);
            }
        }

        if !remaining.is_empty() {
            WORLD.with_borrow_mut(|w| w.projectiles.extend(remaining));
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Flow::Continue;
        };
        let block_id = state
            .block()
            .id(&*host)
            .map(str::to_owned)
            .unwrap_or_default();
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));

        // 1. Block Armor Inspection Tool works on any block.
        if held_id.as_deref() == Some("createbigcannons:block_armor_inspection_tool") {
            let msg = if let Some(m) = CannonMaterial::from_block_id(&block_id) {
                Text::translate(
                    "createbigcannons.sunrise.armor_inspect.cannon",
                    vec![
                        Text::literal(block_id),
                        Text::literal(format!("{m:?}")),
                        Text::literal(m.max_safe_charges().to_string()),
                    ],
                )
            } else {
                Text::translate(
                    "createbigcannons.sunrise.armor_inspect.standard",
                    vec![Text::literal(block_id)],
                )
            };
            let _ = player.tell(host, msg);
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        if !block_id.starts_with("createbigcannons:") {
            return Flow::Continue;
        }

        // 1b. Sand packing & molten casting on Cast Moulds.
        if block_id.ends_with("_cast_mould")
            && let Some(ref item_id) = held_id
        {
            if item_id == "createbigcannons:casting_sand" {
                let next = {
                    let facts = host.block_states();
                    (state.property(&facts, "sand").ok().flatten() == Some("false"))
                        .then(|| state.with(&facts, "sand", "true").ok())
                        .flatten()
                };
                if let Some(next) = next
                    && held::use_one(host, player, click.hand)
                {
                    let _ = level.set_block(
                        host,
                        click.pos,
                        next,
                        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                    );
                    level.play_sound(
                        host,
                        "minecraft:block.sand.place",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.8,
                        1.0,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if let Some(target_id) = cast_result(&block_id, item_id) {
                let has_sand = {
                    let facts = host.block_states();
                    state.property(&facts, "sand").ok().flatten() == Some("true")
                };
                if has_sand
                    && let Some(new_key) = host.block_key(target_id)
                    && let Some(new_state) = {
                        let facts = host.block_states();
                        facts.states_of(new_key).and_then(|r| r.iter().next())
                    }
                    && held::empty_one(host, player, click.hand, item_id)
                {
                    let _ = level.set_block(
                        host,
                        click.pos,
                        new_state,
                        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                    );
                    level.play_sound(
                        host,
                        "minecraft:block.lava.extinguish",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.8,
                        0.9,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 1c. Filling placed Big Cartridge with propellant powder.
        if block_id == "createbigcannons:big_cartridge"
            && matches!(
                held_id.as_deref(),
                Some("createbigcannons:nitropowder" | "minecraft:gunpowder")
            )
        {
            let next = {
                let facts = host.block_states();
                (state.property(&facts, "filled").ok().flatten() == Some("false"))
                    .then(|| state.with(&facts, "filled", "true").ok())
                    .flatten()
            };
            if let Some(next) = next
                && held::use_one(host, player, click.hand)
            {
                let _ = level.set_block(
                    host,
                    click.pos,
                    next,
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                );
                level.play_sound(
                    host,
                    "minecraft:block.sand.place",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.2,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 2. Ramming from barrel/muzzle end with ram_rod.
        if held_id.as_deref() == Some("createbigcannons:ram_rod")
            && (block_id.contains("barrel")
                || block_id.contains("chamber")
                || block_id.contains("end"))
            && let Some(mount_pos) = find_mount_along_barrel(host, level, &dim, click.pos)
        {
            let ok = WORLD.with_borrow_mut(|w| {
                w.mounts
                    .get_mut(&(dim.clone(), mount_pos))
                    .is_some_and(|l| l.ram())
            });
            if ok {
                level.play_sound(
                    host,
                    "minecraft:block.piston.extend",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.0,
                    None,
                );
                let _ = player.tell(
                    host,
                    Text::translate("createbigcannons.sunrise.cannon.rammed", vec![]),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 3. Loading, ramming, unloading, and firing on Cannon Mounts or Breeches.
        let is_mount_or_breech = matches!(
            block_id.as_str(),
            "createbigcannons:cannon_mount" | "createbigcannons:fixed_cannon_mount"
        ) || block_id.contains("breech");

        if is_mount_or_breech {
            let key = (dim.clone(), click.pos);
            let max_charges = 8u32;

            if let Some(ref item_id) = held_id {
                if let Some(fuze) = FuzeKind::from_item_id(item_id) {
                    let armed = WORLD.with_borrow_mut(|w| {
                        let entry = w.mounts.get_mut(&key)?;
                        if entry.shell_item.is_some() && entry.fuze.is_none() {
                            entry.fuze = Some(fuze);
                            Some(fuze)
                        } else {
                            None
                        }
                    });
                    if let Some(fuze) = armed {
                        if !held::use_one(host, player, click.hand) {
                            WORLD.with_borrow_mut(|w| {
                                if let Some(e) = w.mounts.get_mut(&key) {
                                    e.fuze = None;
                                }
                            });
                            return Flow::Continue;
                        }
                        let _ = player.action_bar(
                            host,
                            Text::translate(
                                "createbigcannons.sunrise.cannon.armed",
                                vec![Text::translate(fuze.translation_key(), vec![])],
                            ),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if is_propellant(item_id) {
                    let loaded = WORLD.with_borrow_mut(|w| {
                        let entry = w.mounts.entry(key.clone()).or_default();
                        if entry.load_charge(max_charges) {
                            entry.charge_items.push(item_id.clone());
                            Some(entry.charges)
                        } else {
                            None
                        }
                    });
                    if let Some(charges) = loaded {
                        if !held::use_one(host, player, click.hand) {
                            WORLD.with_borrow_mut(|w| {
                                if let Some(load) = w.mounts.get_mut(&key) {
                                    load.charges -= 1;
                                    load.charge_items.pop();
                                }
                            });
                            return Flow::Continue;
                        }
                        level.play_sound(
                            host,
                            "minecraft:block.wool.place",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.8,
                            0.9,
                            None,
                        );
                        let _ = player.tell(
                            host,
                            Text::translate(
                                "createbigcannons.sunrise.cannon.loaded_charge",
                                vec![
                                    Text::literal(charges.to_string()),
                                    Text::literal(max_charges.to_string()),
                                ],
                            ),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if ShellSpec::from_item_id(item_id).is_some() {
                    let loaded = WORLD.with_borrow_mut(|w| {
                        w.mounts.entry(key.clone()).or_default().load_shell(item_id)
                    });
                    if loaded {
                        if !held::use_one(host, player, click.hand) {
                            WORLD.with_borrow_mut(|w| {
                                if let Some(load) = w.mounts.get_mut(&key) {
                                    load.shell_item = None;
                                }
                            });
                            return Flow::Continue;
                        }
                        level.play_sound(
                            host,
                            "minecraft:block.anvil.place",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.6,
                            1.1,
                            None,
                        );
                        let _ = player.tell(
                            host,
                            Text::translate(
                                "createbigcannons.sunrise.cannon.loaded_shell",
                                vec![Text::literal(item_id.clone())],
                            ),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if item_id == "createbigcannons:ram_rod" {
                    let ok =
                        WORLD.with_borrow_mut(|w| w.mounts.entry(key.clone()).or_default().ram());
                    if ok {
                        level.play_sound(
                            host,
                            "minecraft:block.piston.extend",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.7,
                            1.0,
                            None,
                        );
                        let _ = player.tell(
                            host,
                            Text::translate("createbigcannons.sunrise.cannon.rammed", vec![]),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if item_id == "createbigcannons:worm" {
                    let (items, shell, fuze) = WORLD.with_borrow_mut(|w| {
                        let load = w.mounts.entry(key.clone()).or_default();
                        let fuze = load.fuze;
                        let items = std::mem::take(&mut load.charge_items);
                        (items, load.unload().1, fuze)
                    });
                    if !items.is_empty() || shell.is_some() || fuze.is_some() {
                        for item in items {
                            if let Some(s) = make_stack(host, &item, 1) {
                                let _ = player.give_stack(host, s);
                            }
                        }
                        if let Some(ref sh) = shell
                            && let Some(s) = make_stack(host, sh, 1)
                        {
                            let _ = player.give_stack(host, s);
                        }
                        if let Some(fz) = fuze
                            && let Some(s) = make_stack(host, fz.item_id(), 1)
                        {
                            let _ = player.give_stack(host, s);
                        }
                        let _ = player.tell(
                            host,
                            Text::translate("createbigcannons.sunrise.cannon.unloaded", vec![]),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            } else {
                // Bare-hand click on a rammed mount/breech fires the cannon; unrammed warns player.
                let needs_ram = WORLD.with_borrow(|w| {
                    w.mounts
                        .get(&key)
                        .is_some_and(|l| l.charges > 0 && l.shell_item.is_some() && !l.rammed)
                });
                if needs_ram {
                    let _ = player.action_bar(
                        host,
                        Text::translate("createbigcannons.sunrise.cannon.needs_ram", vec![]),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                if let Some(msg) = fire_cannon(host, level, &dim, click.pos) {
                    let _ = player.action_bar(host, msg);
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 4. Wrench rotation & breech opening on CBC blocks.
        if held_id.as_deref() == Some("create:wrench") {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let next_state = {
                let facts = host.block_states();
                if let Ok(Some(open)) = state.property(&facts, "open") {
                    let next = if open == "closed" { "open" } else { "closed" };
                    state.with(&facts, "open", next).ok()
                } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                    if matches!(facing, "north" | "south" | "east" | "west") {
                        state.with(&facts, "facing", rotate_horizontal(facing)).ok()
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.1,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

fn find_mount_along_barrel(
    host: &dyn ServerHost,
    level: LevelRef,
    dim: &str,
    barrel_pos: [i32; 3],
) -> Option<[i32; 3]> {
    let state = level.block_state(host, barrel_pos)?;
    let dir = {
        let facts = host.block_states();
        state
            .property(&facts, "facing")
            .ok()
            .flatten()
            .unwrap_or("north")
            .to_owned()
    };
    let sv = facing_vector(&dir);
    let step = [
        sv[0].round() as i32,
        sv[1].round() as i32,
        sv[2].round() as i32,
    ];
    WORLD.with_borrow(|w| {
        for sign in [-1, 1] {
            for dist in 0..=16 {
                let p = [
                    barrel_pos[0] + step[0] * dist * sign,
                    barrel_pos[1] + step[1] * dist * sign,
                    barrel_pos[2] + step[2] * dist * sign,
                ];
                if w.mounts.contains_key(&(dim.to_owned(), p)) {
                    return Some(p);
                }
                for dy in [-2, -1, 1, 2] {
                    let mp = [p[0], p[1] + dy, p[2]];
                    if w.mounts.contains_key(&(dim.to_owned(), mp)) {
                        return Some(mp);
                    }
                }
            }
        }
        None
    })
}

fn detonate_shell(
    host: &mut dyn ServerHost,
    level: LevelRef,
    proj: &ActiveProjectile,
    hit_cell: Option<[i32; 3]>,
) {
    match proj.spec.kind {
        ShellKind::Smoke => {
            if let Some(&smoke) = CAMPFIRE_SMOKE_PARTICLE.get().or_else(|| SMOKE_PARTICLE.get()) {
                let opts = ParticleOptions::simple(smoke);
                for dx in [-1.5, 0.0, 1.5] {
                    for dz in [-1.5, 0.0, 1.5] {
                        let p = [proj.pos[0] + dx, proj.pos[1] + 0.5, proj.pos[2] + dz];
                        level.send_particles(host, &opts, None, p, [0.9, 0.7, 0.9], 0.02, 16);
                    }
                }
            }
            level.play_sound(
                host,
                "minecraft:entity.generic.extinguish_fire",
                proj.pos,
                SoundSource::Blocks,
                1.5,
                0.8,
                None,
            );
        }
        ShellKind::Shrapnel | ShellKind::Grapeshot => {
            let radius = if proj.spec.kind == ShellKind::Grapeshot {
                5.0
            } else {
                7.0
            };
            let dmg = if proj.spec.kind == ShellKind::Grapeshot {
                10.0
            } else {
                14.0
            };
            let min = [
                proj.pos[0] - radius,
                proj.pos[1] - radius,
                proj.pos[2] - radius,
            ];
            let max = [
                proj.pos[0] + radius,
                proj.pos[1] + radius,
                proj.pos[2] + radius,
            ];
            let mut targets = Vec::new();
            let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
                if host.living(e).is_some() {
                    targets.push(e);
                }
                std::ops::ControlFlow::Continue(())
            });
            for e in targets {
                let _ = e.hurt(host, "minecraft:arrow", dmg, None, None);
            }
            if let Some(&exp) = EXPLOSION_PARTICLE.get() {
                let opts = ParticleOptions::simple(exp);
                level.send_particles(host, &opts, None, proj.pos, [1.5, 1.0, 1.5], 0.08, 10);
            }
            level.play_sound(
                host,
                "minecraft:entity.generic.explode",
                proj.pos,
                SoundSource::Blocks,
                1.6,
                1.2,
                None,
            );
        }
        ShellKind::Fluid => {
            if let Some(&splash) = SPLASH_PARTICLE.get().or_else(|| SMOKE_PARTICLE.get()) {
                let opts = ParticleOptions::simple(splash);
                level.send_particles(host, &opts, None, proj.pos, [2.0, 1.0, 2.0], 0.1, 32);
            }
            let cx = proj.pos[0].floor() as i32;
            let cy = proj.pos[1].floor() as i32;
            let cz = proj.pos[2].floor() as i32;
            if let Some(air) = host.block_key("minecraft:air") {
                let air_st = {
                    let facts = host.block_states();
                    facts.states_of(air).and_then(|r| r.iter().next())
                };
                if let Some(air_st) = air_st {
                    for dx in -2..=2 {
                        for dy in -1..=2 {
                            for dz in -2..=2 {
                                let p = [cx + dx, cy + dy, cz + dz];
                                if matches!(
                                    level
                                        .block_state(&*host, p)
                                        .and_then(|s| s.block().id(&*host)),
                                    Some("minecraft:fire" | "minecraft:soul_fire")
                                ) {
                                    let _ = level.set_block(
                                        host,
                                        p,
                                        air_st,
                                        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            level.play_sound(
                host,
                "minecraft:entity.splash_potion.break",
                proj.pos,
                SoundSource::Blocks,
                1.4,
                1.0,
                None,
            );
        }
        ShellKind::Ap => {
            // AP penetration: punch through up to 2 non-bedrock/non-obsidian blocks along travel direction.
            if let Some(start_cell) = hit_cell {
                let speed = (proj.vel[0] * proj.vel[0]
                    + proj.vel[1] * proj.vel[1]
                    + proj.vel[2] * proj.vel[2])
                    .sqrt()
                    .max(1e-4);
                let dir = [
                    (proj.vel[0] / speed).round() as i32,
                    (proj.vel[1] / speed).round() as i32,
                    (proj.vel[2] / speed).round() as i32,
                ];
                if let Some(air) = host.block_key("minecraft:air")
                    && let Some(air_st) = {
                        let facts = host.block_states();
                        facts.states_of(air).and_then(|r| r.iter().next())
                    }
                {
                    for step in 0..2 {
                        let p = [
                            start_cell[0] + dir[0] * step,
                            start_cell[1] + dir[1] * step,
                            start_cell[2] + dir[2] * step,
                        ];
                        let id = level
                            .block_state(&*host, p)
                            .and_then(|s| s.block().id(&*host).map(str::to_owned));
                        if let Some(id) = id
                            && !matches!(
                                id.as_str(),
                                "minecraft:air"
                                    | "minecraft:cave_air"
                                    | "minecraft:void_air"
                                    | "minecraft:bedrock"
                                    | "minecraft:obsidian"
                                    | "minecraft:crying_obsidian"
                            )
                        {
                            let _ = level.set_block(
                                host,
                                p,
                                air_st,
                                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                            );
                        }
                    }
                }
            }
            let _ = level.explode(
                host,
                None,
                proj.pos,
                proj.spec.explosion_power,
                false,
                ExplosionInteraction::Tnt,
                ExplosionSettings::default(),
            );
        }
        ShellKind::He | ShellKind::Mortar | ShellKind::Solid => {
            let interaction = if proj.spec.breaks_blocks {
                ExplosionInteraction::Tnt
            } else {
                ExplosionInteraction::None
            };
            let _ = level.explode(
                host,
                None,
                proj.pos,
                proj.spec.explosion_power,
                false,
                interaction,
                ExplosionSettings::default(),
            );
            if let Some(&exp) = EXPLOSION_PARTICLE.get() {
                let opts = ParticleOptions::simple(exp);
                level.send_particles(host, &opts, None, proj.pos, [0.5, 0.5, 0.5], 0.05, 6);
            }
        }
    }
}

fn is_chunk_unloaded(host: &dyn ServerHost, level: LevelRef, pos: [f64; 3]) -> bool {
    let chunk_pos = [
        (pos[0].floor() as i32).div_euclid(16),
        (pos[2].floor() as i32).div_euclid(16),
    ];
    level
        .chunk_ref(host, chunk_pos)
        .is_some_and(|c| !c.loaded(host))
}

fn nbt_double(c: &Compound, key: &str) -> Option<f64> {
    let val = match c.get(&key.into()) {
        Some(Tag::Double(bits)) => f64::from_bits(*bits),
        Some(Tag::Float(bits)) => f64::from(f32::from_bits(*bits)),
        _ => return None,
    };
    val.is_finite().then_some(val)
}

fn nbt_float(c: &Compound, key: &str) -> Option<f32> {
    let val = match c.get(&key.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        Some(Tag::Double(bits)) => f64::from_bits(*bits) as f32,
        _ => return None,
    };
    val.is_finite().then_some(val)
}

fn nbt_flag(c: &Compound, key: &str) -> Option<bool> {
    match c.get(&key.into()) {
        Some(Tag::Byte(v)) => Some(*v != 0),
        Some(Tag::Int(v)) => Some(*v != 0),
        _ => None,
    }
}

fn nbt_vec3_f64(c: &Compound, key: &str) -> Option<[f64; 3]> {
    let Tag::List(items) = c.get(&key.into())? else {
        return None;
    };
    if items.len() != 3 {
        return None;
    }
    let mut out = [0.0_f64; 3];
    for (slot, tag) in out.iter_mut().zip(items.iter()) {
        let val = match tag {
            Tag::Double(bits) => f64::from_bits(*bits),
            Tag::Float(bits) => f64::from(f32::from_bits(*bits)),
            _ => return None,
        };
        if !val.is_finite() {
            return None;
        }
        *slot = val;
    }
    Some(out)
}

fn put_vec3_f64(c: &mut Compound, key: &str, v: [f64; 3]) {
    saved::put(
        c,
        key,
        Tag::List(vec![
            Tag::Double(v[0].to_bits()),
            Tag::Double(v[1].to_bits()),
            Tag::Double(v[2].to_bits()),
        ]),
    );
}

fn encode_projectile(proj: &ActiveProjectile) -> Compound {
    let mut c = Compound::new();
    saved::put(&mut c, "Dim", Tag::String(proj.dim.as_str().into()));
    put_vec3_f64(&mut c, "Pos", proj.pos);
    put_vec3_f64(&mut c, "Vel", proj.vel);
    saved::put(&mut c, "Kind", Tag::String(proj.spec.kind.as_str().into()));
    saved::put(&mut c, "Power", Tag::Float(proj.spec.explosion_power.to_bits()));
    saved::put(&mut c, "Mass", Tag::Float(proj.spec.mass.to_bits()));
    saved::put(
        &mut c,
        "BreaksBlocks",
        Tag::Byte(i8::from(proj.spec.breaks_blocks)),
    );
    if let Some(fuze) = proj.fuze {
        saved::put(&mut c, "Fuze", Tag::String(fuze.item_id().into()));
    }
    if let Some(delay) = proj.delay_countdown {
        saved::put(
            &mut c,
            "DelayCountdown",
            Tag::Int(delay.min(i32::MAX as u32) as i32),
        );
    }
    saved::put(
        &mut c,
        "AgeTicks",
        Tag::Int(proj.age_ticks.min(i32::MAX as u32) as i32),
    );
    saved::put(&mut c, "Gravity", Tag::Double(proj.gravity.to_bits()));
    saved::put(&mut c, "Drag", Tag::Double(proj.drag.to_bits()));
    if let Some(origin) = proj.origin {
        saved::put(&mut c, "Origin", Tag::IntArray(origin.to_vec()));
    }
    c
}

fn decode_projectile(c: &Compound) -> Option<ActiveProjectile> {
    let dim = saved::text(c, "Dim").filter(|s| !s.is_empty())?;
    let pos = nbt_vec3_f64(c, "Pos")?;
    let vel = nbt_vec3_f64(c, "Vel")?;

    let fallback_spec = saved::text(c, "Kind")
        .and_then(|s| ShellKind::from_str(&s))
        .map(ShellKind::default_spec)
        .or_else(|| saved::text(c, "Shell").and_then(|id| ShellSpec::from_item_id(&id)))?;

    let explosion_power = nbt_float(c, "Power")
        .filter(|&p| p >= 0.0)
        .unwrap_or(fallback_spec.explosion_power);
    let mass = nbt_float(c, "Mass")
        .filter(|&m| m > 0.0)
        .unwrap_or(fallback_spec.mass);
    let breaks_blocks = nbt_flag(c, "BreaksBlocks").unwrap_or(fallback_spec.breaks_blocks);

    let fuze = saved::text(c, "Fuze").and_then(|s| FuzeKind::from_item_id(&s));
    let delay_countdown = match c.get(&"DelayCountdown".into()) {
        Some(Tag::Int(v)) if *v >= 0 => Some(*v as u32),
        _ => None,
    };
    let age_ticks = match c.get(&"AgeTicks".into()) {
        Some(Tag::Int(v)) if *v >= 0 => *v as u32,
        _ => 0,
    };
    let gravity = nbt_double(c, "Gravity").unwrap_or(engine::DEFAULT_GRAVITY);
    let drag = nbt_double(c, "Drag")
        .filter(|&d| (0.0..=1.0).contains(&d))
        .unwrap_or(engine::DEFAULT_DRAG);
    let origin = saved::position(c, "Origin");

    Some(ActiveProjectile {
        dim,
        pos,
        vel,
        spec: ShellSpec {
            kind: fallback_spec.kind,
            explosion_power,
            mass,
            breaks_blocks,
        },
        fuze,
        delay_countdown,
        age_ticks,
        gravity,
        drag,
        origin,
    })
}

fn encode_state(w: &CannonWorld) -> Compound {
    let string = |s: &String| Tag::String(s.as_str().into());
    let mounts = saved::list(w.mounts.iter().map(|((dim, pos), l)| {
        let mut c = saved::at(dim, *pos);
        let charges = l.charge_items.iter().map(string).collect();
        saved::put(&mut c, "Charges", Tag::List(charges));
        if let Some(shell) = &l.shell_item {
            saved::put(&mut c, "Shell", string(shell));
        }
        if let Some(fuze) = l.fuze {
            saved::put(&mut c, "Fuze", Tag::String(fuze.item_id().into()));
        }
        saved::put(&mut c, "Rammed", Tag::Int(i32::from(l.rammed)));
        c
    }));
    let mut data = Compound::from([("Mounts".into(), mounts)]);
    if !w.projectiles.is_empty() {
        let projectiles = saved::list(w.projectiles.iter().map(encode_projectile));
        saved::put(&mut data, "Projectiles", projectiles);
    }
    data
}

fn decode_state(data: &Compound, w: &mut CannonWorld) {
    w.clear();
    for c in saved::entries(data, "Mounts") {
        let Some(place) = saved::place(c) else {
            continue;
        };
        let charge_items: Vec<String> = match c.get(&"Charges".into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|t| match t {
                    Tag::String(s) => Some(s.to_string_lossy()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let load = engine::CannonLoad {
            charges: charge_items.len() as u32,
            charge_items,
            shell_item: saved::text(c, "Shell"),
            fuze: saved::text(c, "Fuze").and_then(|s| FuzeKind::from_item_id(&s)),
            rammed: saved::int(c, "Rammed") != 0,
        };
        w.mounts.insert(place, load);
    }
    for c in saved::entries(data, "Projectiles") {
        if let Some(proj) = decode_projectile(c) {
            w.projectiles.push(proj);
        }
    }
}

/// Loaded mounts/breeches and active in-flight shells.
fn write_state() -> Compound {
    WORLD.with_borrow(encode_state)
}

fn read_state(data: &Compound) {
    WORLD.with_borrow_mut(|w| decode_state(data, w));
}

fn copy_cannon_props(
    host: &dyn ServerHost,
    old_st: mod_api::BlockState,
    new_key: mod_api::BlockKey,
) -> Option<mod_api::BlockState> {
    let facts = host.block_states();
    let mut s = facts.states_of(new_key)?.iter().next()?;
    for prop in ["facing", "axis_along_first"] {
        if let Ok(Some(val)) = old_st.property(&facts, prop)
            && let Ok(u) = s.with(&facts, prop, val)
        {
            s = u;
        }
    }
    Some(s)
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

fn is_cannon_piece(bid: &str) -> bool {
    bid.starts_with("createbigcannons:")
        && (bid.contains("barrel")
            || bid.contains("chamber")
            || bid.contains("end")
            || bid.contains("breech"))
}

/// Scan connected cannon barrel blocks along the facing direction, check material strength for
/// overcharge bursting, and fire the shell from the real muzzle position.
fn fire_cannon(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
) -> Option<Text> {
    let key = (dim.to_owned(), pos);
    let (charges, shell_id, fuze) = WORLD.with_borrow_mut(|w| {
        let entry = w.mounts.get_mut(&key)?;
        if !entry.ready_to_fire() {
            return None;
        }
        let fuze = entry.fuze;
        entry.charge_items.clear();
        let (charges, shell) = entry.unload();
        Some((charges, shell?, fuze))
    })?;
    let spec = ShellSpec::from_item_id(&shell_id)?;
    let state = level.block_state(&*host, pos)?;
    let block_id = state.block().id(&*host).unwrap_or("").to_owned();
    let (dir_str, vertical_dir) = {
        let facts = host.block_states();
        let d = state
            .property(&facts, "facing")
            .ok()
            .flatten()
            .unwrap_or("north")
            .to_owned();
        let vd = state
            .property(&facts, "vertical_direction")
            .ok()
            .flatten()
            .map(str::to_owned);
        (d, vd)
    };
    let step_vec = facing_vector(&dir_str);
    let step_i = [
        step_vec[0].round() as i32,
        step_vec[1].round() as i32,
        step_vec[2].round() as i32,
    ];

    let mut scan_origin = barrel_scan_origin(&block_id, pos, vertical_dir.as_deref());
    // Fallback to y +/- 1 if user built cannon directly on top of mount without extension.
    if block_id == "createbigcannons:cannon_mount" {
        let has_at_2 = level
            .block_state(&*host, scan_origin)
            .and_then(|s| s.block().id(&*host))
            .is_some_and(is_cannon_piece);
        if !has_at_2 {
            let dy = if vertical_dir.as_deref() == Some("down") {
                -1
            } else {
                1
            };
            let alt = [pos[0], pos[1] + dy, pos[2]];
            if level
                .block_state(&*host, alt)
                .and_then(|s| s.block().id(&*host))
                .is_some_and(is_cannon_piece)
            {
                scan_origin = alt;
            }
        }
    }

    let mut weakest_mat = CannonMaterial::from_block_id(&block_id);
    let mut weakest_pos = pos;
    let mut barrel_len = 0u32;
    let mut muzzle_block = scan_origin;

    // Check breech/chamber behind `scan_origin` for material strength too.
    for back in 1..=4 {
        let check = [
            scan_origin[0] - step_i[0] * back,
            scan_origin[1] - step_i[1] * back,
            scan_origin[2] - step_i[2] * back,
        ];
        if let Some(bid) = level
            .block_state(&*host, check)
            .and_then(|s| s.block().id(&*host).map(str::to_owned))
            && is_cannon_piece(&bid)
        {
            barrel_len += 1;
            if let Some(mat) = CannonMaterial::from_block_id(&bid)
                && weakest_mat.is_none_or(|cur| mat < cur)
            {
                weakest_mat = Some(mat);
                weakest_pos = check;
            }
        } else {
            break;
        }
    }
    for i in 0..=16 {
        let check = [
            scan_origin[0] + step_i[0] * i,
            scan_origin[1] + step_i[1] * i,
            scan_origin[2] + step_i[2] * i,
        ];
        let Some(bid) = level
            .block_state(&*host, check)
            .and_then(|s| s.block().id(&*host).map(str::to_owned))
        else {
            break;
        };
        if is_cannon_piece(&bid) {
            barrel_len += 1;
            muzzle_block = check;
            if let Some(mat) = CannonMaterial::from_block_id(&bid)
                && weakest_mat.is_none_or(|cur| mat < cur)
            {
                weakest_mat = Some(mat);
                weakest_pos = check;
            }
        } else if i > 0 {
            break;
        }
    }

    // Overcharge barrel bursting (`AbstractBigCannonBlockEntity`: charges > max_safe_charges).
    if let Some(mat) = weakest_mat
        && charges > mat.max_safe_charges()
    {
        let burst = center(weakest_pos);
        let _ = level.explode(
            host,
            None,
            burst,
            3.5,
            true,
            ExplosionInteraction::Tnt,
            ExplosionSettings::default(),
        );
        return Some(Text::translate(
            "createbigcannons.sunrise.cannon.burst",
            vec![
                Text::literal(format!("{mat:?}")),
                Text::literal(mat.max_safe_charges().to_string()),
                Text::literal(charges.to_string()),
            ],
        ));
    }

    let mut dir = step_vec;
    if dir[1].abs() < 0.01 {
        dir[1] = 0.25;
    }
    let muzzle = [
        f64::from(muzzle_block[0]) + 0.5 + dir[0] * 1.2,
        f64::from(muzzle_block[1]) + 0.5 + dir[1] * 1.2,
        f64::from(muzzle_block[2]) + 0.5 + dir[2] * 1.2,
    ];
    let proj = ActiveProjectile::launch_fuzed(
        dim.to_owned(),
        muzzle,
        dir,
        charges,
        barrel_len.max(1),
        spec,
        fuze,
    )
    .with_origin(pos);
    WORLD.with_borrow_mut(|w| w.projectiles.push(proj));
    level.play_sound(
        host,
        "minecraft:entity.generic.explode",
        muzzle,
        SoundSource::Blocks,
        2.0,
        0.7,
        None,
    );
    if let Some(&exp) = EXPLOSION_PARTICLE.get() {
        let opts = ParticleOptions::simple(exp);
        level.send_particles(host, &opts, None, muzzle, [0.3, 0.3, 0.3], 0.05, 5);
    }
    Some(Text::translate(
        "createbigcannons.sunrise.cannon.fired",
        vec![
            Text::literal(shell_id),
            Text::literal(charges.to_string()),
            Text::literal(barrel_len.to_string()),
        ],
    ))
}

fn make_stack(host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    let ident = Identifier::parse(id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}

#[cfg(test)]
mod turning_part_tests {
    use super::{TurningPart, mount_shaft_axis, turning_part};
    use crate::create_kinetics::TurnAxis;
    use mod_api::Direction;

    #[test]
    fn the_cannon_mount_turns_across_its_facing() {
        assert_eq!(mount_shaft_axis("north"), TurnAxis::X);
        assert_eq!(mount_shaft_axis("south"), TurnAxis::X);
        assert_eq!(mount_shaft_axis("east"), TurnAxis::Z);
        assert_eq!(mount_shaft_axis("west"), TurnAxis::Z);
        assert_eq!(mount_shaft_axis("up"), TurnAxis::Z);
        assert_eq!(
            turning_part("createbigcannons:cannon_mount", Some("north"), false),
            Some(TurningPart::Shaft(TurnAxis::X))
        );
    }

    #[test]
    fn the_extension_and_yaw_controller_turn_on_their_shafts() {
        assert_eq!(
            turning_part("createbigcannons:cannon_mount_extension", Some("up"), false),
            Some(TurningPart::Shaft(TurnAxis::Y))
        );
        assert_eq!(
            turning_part(
                "createbigcannons:cannon_mount_extension",
                Some("east"),
                false
            ),
            Some(TurningPart::Shaft(TurnAxis::X))
        );
        assert_eq!(
            turning_part(
                "createbigcannons:cannon_mount_extension",
                Some("north"),
                false
            ),
            Some(TurningPart::Shaft(TurnAxis::Z))
        );
        assert_eq!(
            turning_part("createbigcannons:yaw_controller", None, false),
            Some(TurningPart::Shaft(TurnAxis::Y))
        );
    }

    #[test]
    fn drills_builders_loaders_and_sliding_breeches_follow_axis_along_first() {
        for id in [
            "createbigcannons:cannon_drill",
            "createbigcannons:cannon_builder",
            "createbigcannons:cannon_loader",
            "createbigcannons:cast_iron_sliding_breech",
            "createbigcannons:bronze_sliding_breech",
            "createbigcannons:steel_sliding_breech",
        ] {
            assert_eq!(
                turning_part(id, Some("north"), true),
                Some(TurningPart::Shaft(TurnAxis::X)),
                "{id} north along first"
            );
            assert_eq!(
                turning_part(id, Some("north"), false),
                Some(TurningPart::Shaft(TurnAxis::Y)),
                "{id} north across"
            );
            assert_eq!(
                turning_part(id, Some("up"), true),
                Some(TurningPart::Shaft(TurnAxis::X)),
                "{id} up along first"
            );
            assert_eq!(
                turning_part(id, Some("up"), false),
                Some(TurningPart::Shaft(TurnAxis::Z)),
                "{id} up across"
            );
            assert_eq!(
                turning_part(id, Some("east"), true),
                Some(TurningPart::Shaft(TurnAxis::Y)),
                "{id} east along first"
            );
            assert_eq!(
                turning_part(id, Some("east"), false),
                Some(TurningPart::Shaft(TurnAxis::Z)),
                "{id} east across"
            );
        }
    }

    #[test]
    fn screw_breeches_have_a_half_shaft_on_their_facing() {
        for id in [
            "createbigcannons:steel_screw_breech",
            "createbigcannons:nethersteel_screw_breech",
        ] {
            assert_eq!(
                turning_part(id, Some("east"), false),
                Some(TurningPart::HalfShaft(Direction::East)),
                "{id} east"
            );
            assert_eq!(
                turning_part(id, Some("down"), false),
                Some(TurningPart::HalfShaft(Direction::Down)),
                "{id} down"
            );
            assert_eq!(
                turning_part(id, None, false),
                Some(TurningPart::HalfShaft(Direction::North)),
                "{id} without a facing"
            );
        }
    }

    #[test]
    fn blocks_without_a_turning_part_draw_nothing() {
        assert_eq!(
            turning_part("createbigcannons:fixed_cannon_mount", None, false),
            None
        );
        assert_eq!(
            turning_part("createbigcannons:cannon_end", Some("north"), false),
            None
        );
        assert_eq!(turning_part("minecraft:air", None, false), None);
    }
}

#[cfg(test)]
mod overrides_tests {
    #[test]
    fn the_overrides_parse_and_are_keyed_for_the_hook() {
        let files = super::overrides();
        assert!(!files.is_empty());
        assert!(
            files
                .iter()
                .all(|(key, _)| key.contains('/') && key.contains(':'))
        );
    }
}

#[cfg(test)]
mod persistence_tests {
    use super::*;

    fn nbt_round_trip(data: Compound) -> Compound {
        let bytes = Tag::Compound(data).to_network_bytes().unwrap();
        let (Tag::Compound(decoded), _) = Tag::from_network_bytes(&bytes, Some(1 << 28)).unwrap()
        else {
            panic!("expected Tag::Compound");
        };
        decoded
    }

    #[test]
    fn every_shell_type_fuze_and_dimension_round_trips_through_nbt() {
        let shell_items = [
            "createbigcannons:solid_shot",
            "createbigcannons:ap_shot",
            "createbigcannons:he_shell",
            "createbigcannons:ap_shell",
            "createbigcannons:shrapnel_shell",
            "createbigcannons:bag_of_grapeshot",
            "createbigcannons:mortar_stone",
            "createbigcannons:smoke_shell",
            "createbigcannons:fluid_shell",
        ];
        let fuzes = [
            None,
            Some(FuzeKind::Impact),
            Some(FuzeKind::Timed),
            Some(FuzeKind::Proximity),
            Some(FuzeKind::DelayedImpact),
            Some(FuzeKind::Inertia),
            Some(FuzeKind::DelayedInertia),
            Some(FuzeKind::Wired),
        ];
        let dims = [
            "minecraft:overworld",
            "minecraft:the_nether",
            "minecraft:the_end",
        ];

        let mut world = CannonWorld::default();
        world.mounts.insert(
            ("minecraft:overworld".to_owned(), [10, 64, -20]),
            engine::CannonLoad {
                charges: 2,
                charge_items: vec![
                    "createbigcannons:powder_charge".to_owned(),
                    "createbigcannons:big_cartridge".to_owned(),
                ],
                shell_item: Some("createbigcannons:he_shell".to_owned()),
                fuze: Some(FuzeKind::DelayedImpact),
                rammed: true,
            },
        );

        for (i, item_id) in shell_items.iter().enumerate() {
            let spec = ShellSpec::from_item_id(item_id).unwrap();
            let fuze = fuzes[i % fuzes.len()];
            let dim = dims[i % dims.len()].to_owned();
            let mut proj = ActiveProjectile::launch_fuzed(
                dim,
                [100.25 + i as f64, 72.5, -40.75 - i as f64],
                [0.6, 0.25, -0.75],
                (i as u32 % 4) + 1,
                6,
                spec,
                fuze,
            );
            proj.age_ticks = (i as u32) * 3 + 1;
            proj.delay_countdown = match fuze {
                Some(FuzeKind::DelayedImpact | FuzeKind::DelayedInertia) => Some(4),
                _ => None,
            };
            proj.gravity = 0.045 + (i as f64) * 0.002;
            proj.drag = 0.985;
            proj.origin = if i % 2 == 0 {
                Some([i as i32 * 5, 64, -(i as i32) * 3])
            } else {
                None
            };
            world.projectiles.push(proj);
        }

        let dir = std::env::temp_dir().join(format!(
            "cbc_shells_rt_{}_{}",
            module_path!().replace("::", "_"),
            std::process::id()
        ));
        let path = dir.join("createbigcannons").join("machines.nbt");
        saved::write_file(&path, encode_state(&world)).unwrap();
        let disk_data = saved::read_file(&path).unwrap().unwrap();
        std::fs::remove_dir_all(dir).unwrap();

        let mut restored = CannonWorld::default();
        decode_state(&disk_data, &mut restored);

        assert_eq!(restored.mounts, world.mounts);
        assert_eq!(restored.projectiles, world.projectiles);
    }

    #[test]
    fn clearing_shells_after_detonation_clears_saved_nbt() {
        let spec = ShellSpec::from_item_id("createbigcannons:he_shell").unwrap();
        let proj = ActiveProjectile::launch_fuzed(
            "minecraft:overworld".to_owned(),
            [12.5, 80.0, -5.5],
            [1.0, 0.1, 0.0],
            3,
            8,
            spec,
            Some(FuzeKind::Timed),
        )
        .with_origin([4, 78, -6]);

        WORLD.with_borrow_mut(|w| {
            w.clear();
            w.projectiles.push(proj);
        });
        let saved_with_shell = nbt_round_trip(write_state());
        assert_eq!(saved::entries(&saved_with_shell, "Projectiles").len(), 1);

        // Simulate shell detonation/despawn clearing the active projectile list.
        WORLD.with_borrow_mut(|w| w.projectiles.clear());
        let saved_after_clear = nbt_round_trip(write_state());
        assert!(saved_after_clear.get(&"Projectiles".into()).is_none());

        // Reloading from the cleared save must not resurrect stale shells.
        WORLD.with_borrow_mut(|w| {
            w.projectiles.push(ActiveProjectile::launch(
                "minecraft:the_nether".to_owned(),
                [0.0, 64.0, 0.0],
                [0.0, 0.0, 1.0],
                1,
                1,
                spec,
            ));
        });
        read_state(&saved_after_clear);
        WORLD.with_borrow(|w| assert!(w.projectiles.is_empty()));
    }

    #[test]
    fn corrupted_and_missing_projectile_fields_do_not_panic() {
        let mut missing_dim = Compound::new();
        put_vec3_f64(&mut missing_dim, "Pos", [1.0, 64.0, 2.0]);
        put_vec3_f64(&mut missing_dim, "Vel", [0.5, 0.0, 0.0]);
        saved::put(&mut missing_dim, "Kind", Tag::String("he".into()));

        let mut empty_dim = missing_dim.clone();
        saved::put(&mut empty_dim, "Dim", Tag::String("".into()));

        let mut nan_pos = Compound::new();
        saved::put(&mut nan_pos, "Dim", Tag::String("minecraft:overworld".into()));
        put_vec3_f64(&mut nan_pos, "Pos", [f64::NAN, 64.0, 0.0]);
        put_vec3_f64(&mut nan_pos, "Vel", [0.5, 0.0, 0.0]);
        saved::put(&mut nan_pos, "Kind", Tag::String("solid".into()));

        let mut inf_vel = Compound::new();
        saved::put(&mut inf_vel, "Dim", Tag::String("minecraft:overworld".into()));
        put_vec3_f64(&mut inf_vel, "Pos", [0.0, 64.0, 0.0]);
        put_vec3_f64(&mut inf_vel, "Vel", [f64::INFINITY, 0.0, 0.0]);
        saved::put(&mut inf_vel, "Kind", Tag::String("solid".into()));

        let mut unknown_kind = Compound::new();
        saved::put(
            &mut unknown_kind,
            "Dim",
            Tag::String("minecraft:overworld".into()),
        );
        put_vec3_f64(&mut unknown_kind, "Pos", [0.0, 64.0, 0.0]);
        put_vec3_f64(&mut unknown_kind, "Vel", [1.0, 0.0, 0.0]);
        saved::put(&mut unknown_kind, "Kind", Tag::String("bogus_shell".into()));

        // Valid fallback via Shell item id, with missing/corrupted optional metadata.
        let mut fallback_valid = Compound::new();
        saved::put(
            &mut fallback_valid,
            "Dim",
            Tag::String("minecraft:the_nether".into()),
        );
        put_vec3_f64(&mut fallback_valid, "Pos", [5.0, 70.0, -3.0]);
        put_vec3_f64(&mut fallback_valid, "Vel", [0.0, 0.2, 1.5]);
        saved::put(
            &mut fallback_valid,
            "Shell",
            Tag::String("createbigcannons:ap_shot".into()),
        );
        saved::put(&mut fallback_valid, "Power", Tag::Float(f32::NAN.to_bits()));
        saved::put(&mut fallback_valid, "Mass", Tag::Float((-2.0_f32).to_bits()));
        saved::put(&mut fallback_valid, "Gravity", Tag::Double(f64::NAN.to_bits()));
        saved::put(&mut fallback_valid, "Drag", Tag::Double(5.0_f64.to_bits()));
        saved::put(&mut fallback_valid, "AgeTicks", Tag::Int(-10));
        saved::put(&mut fallback_valid, "DelayCountdown", Tag::Int(-1));
        saved::put(
            &mut fallback_valid,
            "Fuze",
            Tag::String("createbigcannons:nonexistent_fuze".into()),
        );
        saved::put(&mut fallback_valid, "Origin", Tag::IntArray(vec![1, 2]));

        let data = Compound::from([(
            "Projectiles".into(),
            Tag::List(vec![
                Tag::Int(42),
                Tag::Compound(missing_dim),
                Tag::Compound(empty_dim),
                Tag::Compound(nan_pos),
                Tag::Compound(inf_vel),
                Tag::Compound(unknown_kind),
                Tag::Compound(fallback_valid),
            ]),
        )]);

        let round_tripped = nbt_round_trip(data);
        let mut world = CannonWorld::default();
        decode_state(&round_tripped, &mut world);

        assert_eq!(world.projectiles.len(), 1);
        let p = &world.projectiles[0];
        let expected_ap_shot = ShellSpec::from_item_id("createbigcannons:ap_shot").unwrap();
        assert_eq!(p.dim, "minecraft:the_nether");
        assert_eq!(p.pos, [5.0, 70.0, -3.0]);
        assert_eq!(p.vel, [0.0, 0.2, 1.5]);
        assert_eq!(p.spec, expected_ap_shot);
        assert_eq!(p.gravity, engine::DEFAULT_GRAVITY);
        assert_eq!(p.drag, engine::DEFAULT_DRAG);
        assert_eq!(p.age_ticks, 0);
        assert_eq!(p.delay_countdown, None);
        assert_eq!(p.fuze, None);
        assert_eq!(p.origin, None);
    }
}
