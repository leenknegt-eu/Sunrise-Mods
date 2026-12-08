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

struct CbcMachinePart;

#[mod_api::sunrise_part]
impl BlockPart for CbcMachinePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for CbcMachinePart {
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
        let rpm = create_kinetics::speed(host, level, pos)
            .unwrap_or(0.0)
            .abs();
        if rpm < 1.0 {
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
                    progress += (rpm / 8.0).ceil().max(1.0) as i32;
                    if progress >= 100 {
                        progress = 0;
                        if let Some(old_st) = level.block_state(&*host, tpos)
                            && let Some(new_key) = host.block_key(&bored_id)
                        {
                            let next = {
                                let facts = host.block_states();
                                facts.states_of(new_key).and_then(|r| {
                                    let mut s = r.iter().next()?;
                                    if let Ok(Some(f)) = old_st.property(&facts, "facing")
                                        && let Ok(u) = s.with(&facts, "facing", f)
                                    {
                                        s = u;
                                    }
                                    Some(s)
                                })
                            };
                            if let Some(next) = next {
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
                    }
                    event
                        .subject
                        .with_view(|mut v| v.set_nbt("WorkProgress".into(), Some(Tag::Int(progress))));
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
                    progress += (rpm / 8.0).ceil().max(1.0) as i32;
                    if progress >= 80 {
                        progress = 0;
                        if let Some(old_st) = level.block_state(&*host, tpos)
                            && let Some(new_key) = host.block_key(&built_id)
                        {
                            let next = {
                                let facts = host.block_states();
                                facts.states_of(new_key).and_then(|r| {
                                    let mut s = r.iter().next()?;
                                    if let Ok(Some(f)) = old_st.property(&facts, "facing")
                                        && let Ok(u) = s.with(&facts, "facing", f)
                                    {
                                        s = u;
                                    }
                                    Some(s)
                                })
                            };
                            if let Some(next) = next {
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
                    }
                    event
                        .subject
                        .with_view(|mut v| v.set_nbt("WorkProgress".into(), Some(Tag::Int(progress))));
                }
            }
            "createbigcannons:cannon_loader" => {
                // Rams any unrammed loaded cannon mount/breech within 6 blocks along `facing`.
                let dim = level.dimension().id(&*host).unwrap_or("").to_owned();
                for dist in 1..=6 {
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

            let _ = register_part(r, "createbigcannons:cannon_mount", &kin_be, |q| {
                let facing = q.property("facing").unwrap_or("north");
                let axis = create_kinetics::horizontal_perpendicular_axis(facing);
                Some(KineticPart::shaft(axis).with_impact(8.0))
            });
            for id in [
                "createbigcannons:cannon_drill",
                "createbigcannons:cannon_builder",
                "createbigcannons:cannon_loader",
            ] {
                let _ = register_part(r, id, &kin_be, |q| directional_axis_part(q, 8.0));
            }
            for id in [
                "createbigcannons:cast_iron_sliding_breech",
                "createbigcannons:bronze_sliding_breech",
                "createbigcannons:steel_sliding_breech",
            ] {
                let _ = register_part(r, id, &kin_be, |q| directional_axis_part(q, 4.0));
            }
            for id in [
                "createbigcannons:steel_screw_breech",
                "createbigcannons:nethersteel_screw_breech",
            ] {
                let _ = register_part(r, id, &kin_be, |q| {
                    let face = q
                        .property("facing")
                        .and_then(create_kinetics::parse_direction)
                        .unwrap_or(mod_api::Direction::North);
                    Some(
                        KineticPart::half(create_kinetics::opposite(face)).with_impact(4.0),
                    )
                });
            }
            let _ = register_part(r, "createbigcannons:yaw_controller", &kin_be, |_| {
                Some(KineticPart::half(mod_api::Direction::Down).with_impact(8.0))
            });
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
            let samples = proj.step_substeps();
            if let Some(&smoke) = SMOKE_PARTICLE.get() {
                let opts = ParticleOptions::simple(smoke);
                level.send_particles(host, &opts, None, proj.pos, [0.1, 0.1, 0.1], 0.01, 2);
            }

            // Sub-stepped solid-block hit check prevents fast shells from tunneling through walls.
            let mut hit_sample = None;
            for sample in samples {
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

/// What is loaded; a shell in flight is not saved.
fn write_state() -> Compound {
    let string = |s: &String| Tag::String(s.as_str().into());
    let mounts = WORLD.with_borrow(|w| {
        saved::list(w.mounts.iter().map(|((dim, pos), l)| {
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
        }))
    });
    Compound::from([("Mounts".into(), mounts)])
}

fn read_state(data: &Compound) {
    WORLD.with_borrow_mut(|w| {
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
    });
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
    );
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
