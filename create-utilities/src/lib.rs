//! Create Utilities native mod for Sunrise, compatible with `create-sunrise`.

mod create_kinetics;
mod engine;
mod held;
mod placement;
mod saved;
mod void_chest;

use core::ops::ControlFlow;
#[cfg(not(test))]
use engine::lshaped_second_face;
use engine::{
    ChannelKey, VOID_BATTERY_CAPACITY, VOID_TANK_CAPACITY_MB, VoidNetwork, cycle_lshaped_facing_2,
    rotate_horizontal,
};
use mod_api::{
    self, BlockEntityPart, BlockPart, BlockUpdateFlags, Compound, Direction, ENERGY, EnergyHandler, EntityRef, Flow,
    Hand, Hooks, HostBlockStates, HostSide, HostTransaction, InteractionResult, IsScaffoldingEvent,
    ItemPart, LevelRef, ModEnergyBuffer, ModFluidTanks, RightClickBlockEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Tag, Text, UseItemEvent,
};
use std::cell::RefCell;

const VOID_BATTERY: &str = "createutilities:void_battery";
const VOID_TANK: &str = "createutilities:void_tank";
const VOID_MOTOR: &str = "createutilities:void_motor";
const GEARCUBE: &str = "createutilities:gearcube";
const LSHAPED_GEARBOX: &str = "createutilities:lshaped_gearbox";
const VOID_STEEL_SCAFFOLDING: &str = "createutilities:void_steel_scaffolding";
const GRAVITON_TUBE: &str = "createutilities:graviton_tube";

thread_local! {
    pub(crate) static VOID_NET: RefCell<VoidNetwork> = RefCell::new(VoidNetwork::default());
}

/// The Void Motor's, Gearcube's and L-Shaped Gearbox's half shafts, each turning at its face's
/// speed (`VoidMotorRenderer`, `SimpleKineticRenderer`: `AllPartialModels.SHAFT_HALF` on every face
/// with a shaft end, the ends away from the source turning back).
struct KineticDraw;

#[mod_api::sunrise_part]
impl BlockPart for KineticDraw {}

#[mod_api::sunrise_part]
impl BlockEntityPart for KineticDraw {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        if create_kinetics::draw_half_shafts(
            host,
            &mut *event.draw,
            event.pos,
            &create_kinetics::ALL_DIRECTIONS,
        ) {
            create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
        }
    }

    /// The Void Motor's part reads `OutRpm`, `OutCap` and `SenderImpact`, and Create's goggles ask
    /// it on the client with the data the client was sent: without them there, a receiver shows no
    /// capacity and a sender no impact. This tag goes in place of Create's, so it carries Create's
    /// keys too (attached before `register_part`).
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let nbt = event.entity.nbt();
        let own: Compound = MOTOR_KEYS
            .iter()
            .filter_map(|k| nbt.get(&(*k).into()).map(|v| ((*k).into(), v.clone())))
            .collect();
        let tag = create_kinetics::with_synced_keys(nbt, own);
        (!tag.is_empty()).then_some(tag)
    }
}

/// The Void Motor's own block entity keys, which its kinetic part reads.
const MOTOR_KEYS: [&str; 3] = ["OutRpm", "OutCap", "SenderImpact"];

struct ScaffoldingPart;

#[mod_api::sunrise_part]
impl BlockPart for ScaffoldingPart {
    fn is_scaffolding(&self, _cx: &dyn mod_api::LoopContext, event: &mut IsScaffoldingEvent) {
        event.scaffolding = true;
    }
}

struct GravitonTubeItem;

#[mod_api::sunrise_part]
impl ItemPart for GravitonTubeItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let ppos = player.entity().position(&*host)?;
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let rot = player.entity().rotation(&*host).unwrap_or([0.0, 0.0]);
        let min = [ppos[0] - 8.0, ppos[1] - 8.0, ppos[2] - 8.0];
        let max = [ppos[0] + 8.0, ppos[1] + 8.0, ppos[2] + 8.0];
        let self_id = player.entity().id();
        let mut targets: Vec<(EntityRef, [f64; 3])> = Vec::new();
        let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
            if e.id() != self_id
                && let Some(kind) = e.kind(&*host)
                && let Some(kid) = kind.id(&*host)
                && (kid.as_str() == "minecraft:item" || sneaking)
                && let Some(epos) = e.position(&*host)
            {
                targets.push((e, epos));
            }
            ControlFlow::Continue(())
        });
        if targets.is_empty() {
            return Some(InteractionResult::Pass);
        }
        let yaw = f64::from(rot[0]).to_radians();
        let pitch = f64::from(rot[1]).to_radians();
        let look = [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        for (e, epos) in targets {
            let vel = if sneaking {
                [look[0] * 0.9, look[1] * 0.9 + 0.25, look[2] * 0.9]
            } else {
                let dx = ppos[0] - epos[0];
                let dy = (ppos[1] + 0.75) - epos[1];
                let dz = ppos[2] - epos[2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt().max(0.25);
                [dx / dist * 0.65, dy / dist * 0.65, dz / dist * 0.65]
            };
            let _ = e.set_delta_movement(host, vel);
        }
        level.play_sound(
            host,
            "minecraft:entity.enderman.teleport",
            ppos,
            SoundSource::Players,
            0.35,
            if sneaking { 0.8 } else { 1.35 },
            None,
        );
        Some(InteractionResult::Success)
    }
}

#[derive(Default)]
struct CreateUtilities;

#[mod_api::sunrise_mod]
impl Hooks for CreateUtilities {
    fn level_tick_pre(&self, host: HostSide, event: &mut mod_api::LevelTickPreEvent) {
        if let HostSide::Server(host) = host
            && let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned)
        {
            void_chest::lend(host, event.level, &dim);
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut mod_api::LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let level = event.level;
        void_chest::take_back(host, level);
        void_chest::sync_open_menus(host);

        let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };

        // Synchronize placed Void Batteries in this level with their owner-scoped FE channel.
        let positions: Vec<[i32; 3]> = VOID_NET.with_borrow(|n| {
            n.batteries
                .keys()
                .filter(|(d, _)| d == &dim)
                .map(|(_, p)| *p)
                .collect()
        });
        for pos in positions {
            let Some(cap) = level.capability(host, &ENERGY, pos, None) else {
                continue;
            };
            let local = cap.amount(host) as u64;
            let synced = VOID_NET.with_borrow_mut(|n| n.sync_battery(&dim, pos, local));
            set_battery_buffer(host, &cap, synced);
        }

        // Synchronize placed Void Tanks in this level with their owner-scoped fluid channel (`FLUIDS`).
        let tank_positions: Vec<[i32; 3]> = VOID_NET.with_borrow(|n| {
            n.tanks
                .keys()
                .filter(|(d, _)| d == &dim)
                .map(|(_, p)| *p)
                .collect()
        });
        for pos in tank_positions {
            let Some(be) = host.block_entity(level, pos) else {
                continue;
            };
            let data = be.data(&*host).unwrap_or_default();
            let (local_fluid, local_mb) = read_first_tank(&data);
            let (sync_fluid, sync_mb) = VOID_NET
                .with_borrow_mut(|n| n.sync_tank(&dim, pos, local_fluid.clone(), local_mb));
            if sync_fluid != local_fluid || sync_mb != local_mb {
                let _ = be.merge_data(host, write_first_tank(sync_fluid.as_deref(), sync_mb));
            }
        }

        // Synchronize placed Void Motors in this level with their owner-scoped kinetic channel (PR2).
        let motor_positions: Vec<[i32; 3]> = VOID_NET.with_borrow(|n| {
            n.motors
                .keys()
                .filter(|(d, _)| d == &dim)
                .map(|(_, p)| *p)
                .collect()
        });
        for pos in motor_positions {
            let (input_rpm, theoretical_rpm) = sample_motor_input_rpm(&*host, level, pos);
            let prev_impact = VOID_NET.with_borrow(|n| {
                n.motors
                    .get(&(dim.clone(), pos))
                    .map_or(0.0, |c| c.sender_impact)
            });
            let stress = create_kinetics::stress(level, pos);
            let sender_avail_su = stress
                .map(|s| {
                    let other_applied = (s.impact - prev_impact * theoretical_rpm.abs()).max(0.0);
                    (s.capacity - other_applied).max(0.0)
                })
                .unwrap_or(0.0);
            let receiver_applied_su = stress.map_or(0.0, |s| s.impact.max(0.0));

            let res = VOID_NET.with_borrow_mut(|n| {
                n.sync_motor(
                    &dim,
                    pos,
                    input_rpm,
                    theoretical_rpm,
                    sender_avail_su,
                    receiver_applied_su,
                )
            });
            if res.needs_refresh
                && let Some(be) = host.block_entity(level, pos)
            {
                let _ = be.merge_data(host, motor_nbt(res.out_rpm, res.out_cap, res.sender_impact));
                let _ = create_kinetics::refresh(host, level, pos);
            }
        }
    }

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut mod_api::ServerStartedEvent) {
        void_chest::open(host);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _: &mut mod_api::WorldSavedEvent) {
        void_chest::save(host);
    }

    /// Track placed/broken Void blocks.
    fn block_changed(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::BlockChangedEvent,
    ) {
        let old = level.state_block(event.old);
        let new = level.state_block(event.new);
        if old == new {
            return;
        }
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        VOID_NET.with_borrow_mut(|n| {
            if old.is_some_and(|b| b.starts_with("createutilities:")) {
                n.block_channel.remove(&(dim.clone(), pos));
                n.block_owner.remove(&(dim.clone(), pos));
                n.batteries.remove(&(dim.clone(), pos));
                n.tanks.remove(&(dim.clone(), pos));
                n.remove_motor(&dim, pos);
            }
            // A block placed now starts with an empty local buffer, so the first sync must not
            // read the channel's pool as that block's own last-known contents (it would drain it).
            if new == Some(VOID_BATTERY) {
                n.batteries.insert((dim, pos), 0);
            } else if new == Some(VOID_TANK) {
                n.tanks.insert((dim, pos), (None, 0));
            } else if new == Some(VOID_MOTOR) {
                n.motors.insert((dim.clone(), pos), Default::default());
                n.motor_needs_reset.insert((dim, pos));
            }
        });
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        void_chest::register(r);
        let scaff = r.block_key(VOID_STEEL_SCAFFOLDING);
        r.block_part(scaff, ScaffoldingPart);
        let tube = r.item_key(GRAVITON_TUBE);
        r.item_part(tube, GravitonTubeItem);

        let bat = r.block_key(VOID_BATTERY);
        r.block_energy(
            &bat,
            ModEnergyBuffer {
                capacity: VOID_BATTERY_CAPACITY as i32,
                max_insert: 4_096,
                max_extract: 4_096,
                insert_faces: [true; 6],
                extract_faces: [true; 6],
                ..Default::default()
            },
        );
        let _ = r.block_entity_type("void_battery").blocks(&[VOID_BATTERY]).build();

        let tank_key = r.block_key(VOID_TANK);
        let mut tank_cfg = ModFluidTanks::default();
        tank_cfg.tanks = vec![VOID_TANK_CAPACITY_MB as i32];
        tank_cfg.faces = std::array::from_fn(|_| vec![0]);
        tank_cfg.inputs = vec![0];
        tank_cfg.outputs = vec![0];
        r.block_fluids(&tank_key, tank_cfg);
        let _ = r.block_entity_type("void_tank").blocks(&[VOID_TANK]).build();

        let kin_be = r
            .block_entity_type("kinetic_utility")
            .blocks(&[VOID_MOTOR, GEARCUBE, LSHAPED_GEARBOX])
            .build();
        if let Err(e) = r.block_entity_part(&kin_be, KineticDraw) {
            log::error!("the kinetic blocks' draw was refused: {e:?}");
        }
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, KineticPart, Rotation, register_part};
            let _ = register_part(r, VOID_MOTOR, &kin_be, |q| {
                let face = q
                    .property("facing")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(Direction::North);
                let out_rpm = read_nbt_f32(q.data, "OutRpm");
                let out_cap = read_nbt_f32(q.data, "OutCap");
                let sender_impact = read_nbt_f32(q.data, "SenderImpact");
                let part = KineticPart::half(face);
                if out_rpm.abs() >= 0.5 {
                    Some(part.generating(out_rpm, out_cap.max(0.0)))
                } else if sender_impact > 0.0 {
                    Some(part.with_impact(sender_impact))
                } else {
                    Some(part)
                }
            });
            let _ = register_part(r, GEARCUBE, &kin_be, |_| {
                let mut p = KineticPart::gearbox(Axis::Y);
                p.shafts = [true; 6];
                Some(p)
            });
            let _ = register_part(r, LSHAPED_GEARBOX, &kin_be, |q| {
                let f1 = q
                    .property("facing")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(Direction::North);
                let f2_str = q.property("facing_2").unwrap_or("down");
                let f2 = lshaped_second_face(f1, f2_str);
                let mut p = KineticPart::half(f1).with_rotation(Rotation::Gearbox);
                p.shafts[f2 as usize] = true;
                Some(p)
            });
        }
    }

    fn server_stopped(&self, host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        void_chest::close(host);
        VOID_NET.with_borrow_mut(VoidNetwork::clear);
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
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);

        let is_wrench = held_id.as_deref().is_some_and(is_wrench_id);

        // 0. L-Shaped Gearbox wrench rotation.
        if block_id == LSHAPED_GEARBOX && is_wrench && !sneaking {
            let next_state = {
                let facts = host.block_states();
                let facing = state.property(&facts, "facing").ok().flatten().unwrap_or("north");
                let facing_2 = state.property(&facts, "facing_2").ok().flatten().unwrap_or("down");
                let face_dir = face_direction(click.hit.face);
                let primary_dir = create_kinetics::parse_direction(facing).unwrap_or(Direction::North);
                if face_dir == primary_dir || face_dir == create_kinetics::opposite(primary_dir) {
                    state
                        .with(&facts, "facing_2", cycle_lshaped_facing_2(facing_2))
                        .ok()
                } else {
                    state
                        .with(&facts, "facing", rotate_horizontal(facing))
                        .ok()
                }
            };
            if let Some(next_state) = next_state {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, click.pos, next_state, flags);
                let _ = create_kinetics::refresh(host, level, click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.wood.place",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.15,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            return Flow::Continue;
        }

        if !block_id.starts_with("createutilities:void_") {
            return Flow::Continue;
        }

        // Enforce private ownership if locked by another player.
        if !VOID_NET.with_borrow(|n| n.can_access(&dim, click.pos, click.player)) {
            let _ = player.action_bar(
                host,
                Text::translate("createutilities.sunrise.private_locked", vec![]),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1. Wrench cycles channel (or sneak-wrench toggles private ownership).
        if is_wrench {
            if sneaking {
                if let Some(private) = apply_owner_toggle(host, level, &dim, click.pos, click.player)
                {
                    let key = if private {
                        "createutilities.sunrise.owner_private"
                    } else {
                        "createutilities.sunrise.owner_public"
                    };
                    let _ = player.action_bar(host, Text::translate(key, vec![]));
                }
            } else {
                let next_key = VOID_NET.with_borrow(|n| {
                    let cur = n.channel_of(&dim, click.pos);
                    match cur {
                        ChannelKey::Indexed(i) => {
                            ChannelKey::Indexed((i + 1) % (engine::CHANNELS as u8))
                        }
                        ChannelKey::Frequency(_) => ChannelKey::Indexed(0),
                    }
                });
                apply_channel_switch(host, level, &dim, click.pos, next_key.clone());
                let pitch_step = match next_key {
                    ChannelKey::Indexed(i) => i as f32 * 0.04,
                    ChannelKey::Frequency(_) => 0.0,
                };
                level.play_sound(
                    host,
                    "minecraft:block.end_portal_frame.fill",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.6,
                    1.0 + pitch_step,
                    None,
                );
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        "createutilities.sunrise.channel_set",
                        vec![Text::literal(next_key.display_label())],
                    ),
                );
            }
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 2. Sneak + empty hand opens the 3-slot Frequency configuration GUI on any Void block.
        if sneaking
            && held_id.is_none()
            && matches!(
                block_id.as_str(),
                void_chest::BLOCK | VOID_BATTERY | VOID_TANK | VOID_MOTOR
            )
            && void_chest::open_frequency_gui(host, &dim, click.pos, player)
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 3. Void Chest: open 27-slot GUI screen.
        if block_id == void_chest::BLOCK
            && !sneaking
            && void_chest::open_chest_gui(host, &dim, click.pos, player)
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 4. Void Battery: register + bare-hand charge inspection.
        if block_id == VOID_BATTERY && held_id.is_none() {
            let (label, fe) = VOID_NET.with_borrow_mut(|n| {
                let ch = n.scoped_channel_of(&dim, click.pos);
                let fe = n.battery_energy.get(&ch).copied().unwrap_or(0);
                n.batteries.entry((dim.clone(), click.pos)).or_insert(fe);
                (ch.1.display_label(), fe)
            });
            let _ = player.action_bar(
                host,
                Text::translate(
                    "createutilities.sunrise.battery_status",
                    vec![
                        Text::literal(label),
                        Text::literal(fe.to_string()),
                        Text::literal(VOID_BATTERY_CAPACITY.to_string()),
                    ],
                ),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 5. Void Tank: wireless bucket fill/empty + bare-hand inspection.
        if block_id == VOID_TANK {
            let ch = VOID_NET.with_borrow(|n| n.scoped_channel_of(&dim, click.pos));
            if let Some(ref item) = held_id {
                if item == "minecraft:bucket" {
                    let extracted = VOID_NET.with_borrow_mut(|n| {
                        let slot = n.tank_fluids.get_mut(&ch)?;
                        let res = slot.extract_bucket();
                        if slot.amount_mb == 0 {
                            n.tank_fluids.remove(&ch);
                        }
                        res
                    });
                    if let Some(filled) = extracted
                        && held::use_one(host, player, click.hand)
                        && let Some(stack) = held::stack(&*host, &filled, 1)
                    {
                        let _ = player.give_stack(host, stack);
                        sync_tank_live(host, level, &dim, click.pos);
                        level.play_sound(
                            host,
                            "minecraft:item.bucket.fill",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.7,
                            1.0,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if item.ends_with("_bucket") {
                    let inserted = VOID_NET.with_borrow_mut(|n| {
                        n.tank_fluids
                            .entry(ch.clone())
                            .or_default()
                            .insert_bucket(item)
                    });
                    if inserted {
                        if !held::empty_one(host, player, click.hand, item) {
                            let _ = VOID_NET.with_borrow_mut(|n| {
                                if let Some(slot) = n.tank_fluids.get_mut(&ch) {
                                    let _ = slot.extract_bucket();
                                    if slot.amount_mb == 0 {
                                        n.tank_fluids.remove(&ch);
                                    }
                                }
                            });
                            return Flow::Continue;
                        }
                        sync_tank_live(host, level, &dim, click.pos);
                        level.play_sound(
                            host,
                            "minecraft:item.bucket.empty",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.7,
                            1.0,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            } else {
                let (label, fluid, mb) = VOID_NET.with_borrow(|n| {
                    let f = n.tank_fluids.get(&ch);
                    let fluid = match f {
                        Some(slot) if !slot.bucket_item.is_empty() => {
                            slot.bucket_item.trim_end_matches("_bucket").to_owned()
                        }
                        _ => "Empty".to_owned(),
                    };
                    (ch.1.display_label(), fluid, f.map_or(0, |s| s.amount_mb))
                });
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        "createutilities.sunrise.tank_status",
                        vec![
                            Text::literal(label),
                            Text::literal(fluid),
                            Text::literal(mb.to_string()),
                            Text::literal(VOID_TANK_CAPACITY_MB.to_string()),
                        ],
                    ),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 6. Void Motor: register + bare-hand RPM inspection.
        if block_id == VOID_MOTOR && held_id.is_none() {
            let (label, rpm) = VOID_NET.with_borrow_mut(|n| {
                let ch = n.scoped_channel_of(&dim, click.pos);
                n.motors
                    .entry((dim.clone(), click.pos))
                    .or_default();
                let rpm = n.motor_channels.get(&ch).map_or(0.0, |m| m.rpm);
                (ch.1.display_label(), rpm)
            });
            let _ = player.action_bar(
                host,
                Text::translate(
                    "createutilities.sunrise.motor_status",
                    vec![Text::literal(label), Text::literal(format!("{rpm:.0}"))],
                ),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        Flow::Continue
    }
}

pub(crate) fn apply_channel_switch(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    next_key: ChannelKey,
) {
    let Some(block_id) = level
        .block_state(&*host, pos)
        .and_then(|s| s.block().id(&*host).map(str::to_owned))
    else {
        return;
    };
    if block_id == VOID_BATTERY {
        if let Some(cap) = level.capability(host, &ENERGY, pos, None) {
            let local = cap.amount(host) as u64;
            let new_fe = VOID_NET
                .with_borrow_mut(|n| n.switch_battery_channel(dim, pos, local, next_key));
            set_battery_buffer(host, &cap, new_fe);
        } else {
            VOID_NET.with_borrow_mut(|n| {
                n.block_channel.insert((dim.to_owned(), pos), next_key);
            });
        }
    } else if block_id == VOID_TANK {
        if let Some(be) = host.block_entity(level, pos) {
            let data = be.data(&*host).unwrap_or_default();
            let (lf, lmb) = read_first_tank(&data);
            let (nf, nmb) = VOID_NET
                .with_borrow_mut(|n| n.switch_tank_channel(dim, pos, lf, lmb, next_key));
            let _ = be.merge_data(host, write_first_tank(nf.as_deref(), nmb));
        } else {
            VOID_NET.with_borrow_mut(|n| {
                n.block_channel.insert((dim.to_owned(), pos), next_key);
            });
        }
    } else if block_id == VOID_MOTOR {
        VOID_NET.with_borrow_mut(|n| {
            n.remove_motor(dim, pos);
            n.block_channel.insert((dim.to_owned(), pos), next_key);
            n.motors.insert((dim.to_owned(), pos), Default::default());
        });
        if let Some(be) = host.block_entity(level, pos) {
            let _ = be.merge_data(host, motor_nbt(0.0, 0.0, 0.0));
        }
        let _ = create_kinetics::refresh(host, level, pos);
    } else {
        VOID_NET.with_borrow_mut(|n| {
            n.block_channel.insert((dim.to_owned(), pos), next_key);
        });
    }
}

fn apply_owner_toggle(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    player_uuid: u128,
) -> Option<bool> {
    let block_id = level
        .block_state(&*host, pos)
        .and_then(|s| s.block().id(&*host).map(str::to_owned))?;
    if block_id == VOID_BATTERY {
        if let Some(cap) = level.capability(host, &ENERGY, pos, None) {
            let local = cap.amount(host) as u64;
            let (private, new_fe) = VOID_NET.with_borrow_mut(|n| {
                n.toggle_battery_owner(dim, pos, local, player_uuid)
            })?;
            set_battery_buffer(host, &cap, new_fe);
            return Some(private);
        }
        return VOID_NET.with_borrow_mut(|n| n.toggle_owner(dim, pos, player_uuid));
    }
    if block_id == VOID_TANK {
        if let Some(be) = host.block_entity(level, pos) {
            let data = be.data(&*host).unwrap_or_default();
            let (lf, lmb) = read_first_tank(&data);
            let (private, (nf, nmb)) = VOID_NET.with_borrow_mut(|n| {
                n.toggle_tank_owner(dim, pos, lf, lmb, player_uuid)
            })?;
            let _ = be.merge_data(host, write_first_tank(nf.as_deref(), nmb));
            return Some(private);
        }
        return VOID_NET.with_borrow_mut(|n| n.toggle_owner(dim, pos, player_uuid));
    }
    if block_id == VOID_MOTOR {
        let private = VOID_NET.with_borrow_mut(|n| {
            n.remove_motor(dim, pos);
            let p = n.toggle_owner(dim, pos, player_uuid)?;
            n.motors.insert((dim.to_owned(), pos), Default::default());
            Some(p)
        })?;
        if let Some(be) = host.block_entity(level, pos) {
            let _ = be.merge_data(host, motor_nbt(0.0, 0.0, 0.0));
        }
        let _ = create_kinetics::refresh(host, level, pos);
        return Some(private);
    }
    VOID_NET.with_borrow_mut(|n| n.toggle_owner(dim, pos, player_uuid))
}

fn set_battery_buffer(host: &mut dyn ServerHost, cap: &dyn EnergyHandler, target: u64) {
    let local = cap.amount(host) as u64;
    let clamped = target.min(cap.capacity(host) as u64);
    if clamped > local {
        let diff = (clamped - local).min(u32::MAX as u64) as u32;
        let _ = host.transaction(|host, tx| cap.insert(host, tx, diff));
    } else if local > clamped {
        let diff = (local - clamped).min(u32::MAX as u64) as u32;
        let _ = host.transaction(|host, tx| cap.extract(host, tx, diff));
    }
}

fn sync_tank_live(host: &mut dyn ServerHost, level: LevelRef, dim: &str, pos: [i32; 3]) {
    let (fid, mb) = VOID_NET.with_borrow_mut(|n| {
        let ch = n.scoped_channel_of(dim, pos);
        let synced = n
            .tank_fluids
            .get(&ch)
            .map(|s| (s.fluid_id().map(str::to_owned), s.amount_mb))
            .unwrap_or((None, 0));
        n.tanks.insert((dim.to_owned(), pos), synced.clone());
        synced
    });
    if let Some(be) = host.block_entity(level, pos) {
        let _ = be.merge_data(host, write_first_tank(fid.as_deref(), mb));
    }
}

fn motor_nbt(out_rpm: f32, out_cap: f32, sender_impact: f32) -> Compound {
    let [rpm, cap, impact] = MOTOR_KEYS;
    Compound::from([
        (rpm.into(), Tag::Float(out_rpm.to_bits())),
        (cap.into(), Tag::Float(out_cap.to_bits())),
        (impact.into(), Tag::Float(sender_impact.to_bits())),
    ])
}

#[cfg(not(test))]
fn read_nbt_f32(data: &Compound, key: &str) -> f32 {
    match data.get(&key.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        _ => 0.0,
    }
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

fn face_direction(face: [i32; 3]) -> Direction {
    match face {
        [0, -1, 0] => Direction::Down,
        [0, 1, 0] => Direction::Up,
        [0, 0, -1] => Direction::North,
        [0, 0, 1] => Direction::South,
        [-1, 0, 0] => Direction::West,
        _ => Direction::East,
    }
}

/// Each block's channel, owner, batteries, and owner-scoped FE/fluid channels into `void_chests.nbt`.
fn write_blocks(data: &mut mod_api::Compound) {
    VOID_NET.with_borrow(|n| {
        let mut places: std::collections::BTreeSet<(String, [i32; 3])> =
            n.block_channel.keys().cloned().collect();
        places.extend(n.block_owner.keys().cloned());

        let blocks = places.into_iter().map(|(dim, pos)| {
            let mut c = saved::at(&dim, pos);
            if let Some(owner) = n.block_owner.get(&(dim.clone(), pos)) {
                let id = format!("{owner:032x}");
                saved::put(&mut c, "Owner", Tag::String(id.as_str().into()));
            }
            match n.channel_of(&dim, pos) {
                ChannelKey::Indexed(ch) => saved::put(&mut c, "Channel", Tag::Int(i32::from(ch))),
                ChannelKey::Frequency(f) => {
                    let list = Tag::List(f.iter().map(|s| Tag::String(s.as_str().into())).collect());
                    saved::put(&mut c, "Freq", list);
                }
            }
            c
        });
        saved::put(data, "Blocks", saved::list(blocks));

        let batteries = n.batteries.keys().map(|(dim, pos)| saved::at(dim, *pos));
        saved::put(data, "Batteries", saved::list(batteries));

        let tank_blocks = n.tanks.keys().map(|(dim, pos)| saved::at(dim, *pos));
        saved::put(data, "TankBlocks", saved::list(tank_blocks));

        let motor_blocks = n.motors.keys().map(|(dim, pos)| saved::at(dim, *pos));
        saved::put(data, "MotorBlocks", saved::list(motor_blocks));

        let energy = n.battery_energy.iter().filter_map(|((owner, ch), &fe)| {
            (fe > 0).then(|| {
                let mut c = Compound::from([("Fe".into(), Tag::Long(fe as i64))]);
                if let Some(o) = owner {
                    saved::put(&mut c, "Owner", Tag::String(format!("{o:032x}").as_str().into()));
                }
                match ch {
                    ChannelKey::Indexed(i) => {
                        saved::put(&mut c, "Channel", Tag::Int(i32::from(*i)));
                    }
                    ChannelKey::Frequency(f) => {
                        let list =
                            Tag::List(f.iter().map(|s| Tag::String(s.as_str().into())).collect());
                        saved::put(&mut c, "Freq", list);
                    }
                }
                c
            })
        });
        saved::put(data, "BatteryEnergy", saved::list(energy));

        let tanks = n.tank_fluids.iter().filter_map(|((owner, ch), f)| {
            (f.amount_mb > 0 && !f.bucket_item.is_empty()).then(|| {
                let mut c = Compound::from([
                    ("Bucket".into(), Tag::String(f.bucket_item.as_str().into())),
                    ("Amount".into(), Tag::Int(f.amount_mb as i32)),
                ]);
                if let Some(o) = owner {
                    saved::put(&mut c, "Owner", Tag::String(format!("{o:032x}").as_str().into()));
                }
                match ch {
                    ChannelKey::Indexed(i) => {
                        saved::put(&mut c, "Channel", Tag::Int(i32::from(*i)));
                    }
                    ChannelKey::Frequency(fq) => {
                        let list =
                            Tag::List(fq.iter().map(|s| Tag::String(s.as_str().into())).collect());
                        saved::put(&mut c, "Freq", list);
                    }
                }
                c
            })
        });
        saved::put(data, "TankFluids", saved::list(tanks));
    });
}

fn read_blocks(data: &mod_api::Compound) {
    VOID_NET.with_borrow_mut(|n| {
        for c in saved::entries(data, "Blocks") {
            if let Some(place) = saved::place(c) {
                let (owner, ch) = void_chest::decode_scoped_key(c);
                if ch != ChannelKey::Indexed(0) {
                    n.block_channel.insert(place.clone(), ch);
                }
                if let Some(owner) = owner {
                    n.block_owner.insert(place, owner);
                }
            }
        }
        for c in saved::entries(data, "BatteryEnergy") {
            let scoped = void_chest::decode_scoped_key(c);
            let fe = (saved::long(c, "Fe").max(0) as u64).min(VOID_BATTERY_CAPACITY);
            if fe > 0 {
                n.battery_energy.insert(scoped, fe);
            }
        }
        for c in saved::entries(data, "Batteries") {
            if let Some(place) = saved::place(c) {
                let ch = n.scoped_channel_of(&place.0, place.1);
                let fe = n.battery_energy.get(&ch).copied().unwrap_or(0);
                n.batteries.insert(place, fe);
            }
        }
        for c in saved::entries(data, "TankFluids") {
            if let Some(bucket) = saved::text(c, "Bucket") {
                let scoped = void_chest::decode_scoped_key(c);
                let amt = (saved::int(c, "Amount").max(0) as u32).min(VOID_TANK_CAPACITY_MB);
                if amt > 0 {
                    n.tank_fluids.insert(
                        scoped,
                        engine::FluidSlot {
                            bucket_item: bucket,
                            amount_mb: amt,
                        },
                    );
                }
            }
        }
        for c in saved::entries(data, "TankBlocks") {
            if let Some(place) = saved::place(c) {
                let ch = n.scoped_channel_of(&place.0, place.1);
                let synced = n
                    .tank_fluids
                    .get(&ch)
                    .map(|f| (f.fluid_id().map(str::to_owned), f.amount_mb))
                    .unwrap_or((None, 0));
                n.tanks.insert(place, synced);
            }
        }
        for c in saved::entries(data, "MotorBlocks") {
            if let Some(place) = saved::place(c) {
                n.motors.insert(place.clone(), Default::default());
                n.motor_needs_reset.insert(place);
            }
        }
    });
}

fn read_first_tank(nbt: &Compound) -> (Option<String>, u32) {
    let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
        return (None, 0);
    };
    let Some(Tag::Compound(first)) = list.first() else {
        return (None, 0);
    };
    let amount = match first.get(&"Amount".into()) {
        Some(Tag::Int(a)) if *a > 0 => *a as u32,
        _ => 0,
    };
    let fluid = (amount > 0)
        .then(|| match first.get(&"Fluid".into()) {
            Some(Tag::String(s)) => {
                let id = s.to_string_lossy();
                (id != "minecraft:empty").then_some(id)
            }
            _ => None,
        })
        .flatten();
    (fluid, amount)
}

fn write_first_tank(fluid_id: Option<&str>, amount_mb: u32) -> Compound {
    let mut t = Compound::new();
    t.insert(
        "Fluid".into(),
        Tag::String(fluid_id.unwrap_or("minecraft:empty").into()),
    );
    t.insert("Amount".into(), Tag::Int(amount_mb as i32));
    Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(t)]))])
}

fn sample_motor_input_rpm(
    host: &dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
) -> (f32, f32) {
    let face = level
        .block_state(host, pos)
        .and_then(|st| {
            let facts = host.block_states();
            st.property(&facts, "facing")
                .ok()
                .flatten()
                .and_then(create_kinetics::parse_direction)
        })
        .unwrap_or(Direction::North);
    let offset = match face {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    };
    let nb = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
    let opp = create_kinetics::opposite(face);
    let Some(observed) = create_kinetics::face_speed(host, level, nb, opp) else {
        return (0.0, 0.0);
    };
    let theo = create_kinetics::theoretical_speed(level, nb).unwrap_or(observed);
    // Preserve sign from observed if nonzero, else theoretical magnitude
    let signed_theo = if observed.abs() >= 0.5 {
        theo.abs() * observed.signum()
    } else {
        theo
    };
    (observed, signed_theo)
}

/// `create::api::wrench::is_wrench`: Create's wrench or any wrench registered by another mod.
fn is_wrench_id(id: &str) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench(id);
    #[cfg(test)]
    return id == "create:wrench";
}

#[cfg(test)]
mod registration_tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("createutilities", Box::new(CreateUtilities))]
    }

    /// The game refuses to start over a part attached to one block twice, which
    /// `cargo sunrise-mod check` does not see: a block entity part is its blocks' part too.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
