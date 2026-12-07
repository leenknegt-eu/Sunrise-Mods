//! Create Utilities native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 features:
//! - Void Chest: 27 slots per channel shared across all levels, exposed via Sunrise `ITEMS`
//!   (compatible with hoppers and Create funnels/chutes/arms), persisted with the world.
//! - Void Battery: 200,000 FE per channel shared across all levels, exposed via Sunrise `ENERGY`
//!   (compatible with Crafts & Additions, New Age, and any other Sunrise energy mod!).
//! - Void Tank: 32,000 mB per channel shared across all levels, fillable/emptiable by hand with buckets.
//! - Wrench cycles channels (0..=15); sneak-wrench toggles private player ownership on any Void block.

mod create_kinetics;
mod engine;
mod held;
mod placement;
mod saved;
mod void_chest;

use engine::{CHANNELS, VOID_BATTERY_CAPACITY, VOID_TANK_CAPACITY_MB, VoidNetwork};
use mod_api::{
    self, Compound, ENERGY, EnergyHandler, Flow, Hand, Hooks, HostBlockStates, HostSide,
    HostTransaction, InteractionResult, ModEnergyBuffer, ModFluidTanks, RightClickBlockEvent,
    ServerHost, ServerStoppedEvent, SoundSource, Tag, Text,
};
use std::cell::RefCell;

const VOID_BATTERY: &str = "createutilities:void_battery";
const VOID_TANK: &str = "createutilities:void_tank";
const VOID_MOTOR: &str = "createutilities:void_motor";
const GEARCUBE: &str = "createutilities:gearcube";
const LSHAPED_GEARBOX: &str = "createutilities:lshaped_gearbox";

thread_local! {
    pub(crate) static VOID_NET: RefCell<VoidNetwork> = RefCell::new(VoidNetwork::default());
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

        // Synchronize placed Void Batteries in this level with their shared wireless FE channel.
        let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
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
            let target = synced.min(cap.capacity(host) as u64);
            if target > local {
                let diff = (target - local).min(u32::MAX as u64) as u32;
                let _ = host.transaction(|host, tx| cap.insert(host, tx, diff));
            } else if local > target {
                let diff = (local - target).min(u32::MAX as u64) as u32;
                let _ = host.transaction(|host, tx| cap.extract(host, tx, diff));
            }
        }

        // Synchronize placed Void Tanks in this level with their shared wireless fluid channel (`FLUIDS`).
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

        // Synchronize placed Void Motors in this level with their shared wireless kinetic channel (PR2).
        let motor_positions: Vec<[i32; 3]> = VOID_NET.with_borrow(|n| {
            n.motors
                .keys()
                .filter(|(d, _)| d == &dim)
                .map(|(_, p)| *p)
                .collect()
        });
        for pos in motor_positions {
            let input_rpm = sample_motor_input_rpm(&*host, level, pos);
            if let Some(new_out) = VOID_NET.with_borrow_mut(|n| n.sync_motor(&dim, pos, input_rpm))
                && let Some(be) = host.block_entity(level, pos)
            {
                let _ = be.merge_data(
                    host,
                    Compound::from([("OutRpm".into(), Tag::Float(new_out.to_bits()))]),
                );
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
            if new == Some(VOID_BATTERY) {
                let ch = usize::from(n.channel_of(&dim, pos));
                n.batteries.insert((dim, pos), n.battery_energy[ch]);
            } else if new == Some(VOID_TANK) {
                let ch = usize::from(n.channel_of(&dim, pos));
                let f = &n.tank_fluids[ch];
                n.tanks.insert((dim, pos), (f.fluid_id().map(str::to_owned), f.amount_mb));
            } else if new == Some(VOID_MOTOR) {
                n.motors.insert((dim, pos), 0.0);
            }
        });
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        void_chest::register(r);
        let bat = r.block_key(VOID_BATTERY);
        r.block_energy(
            &bat,
            ModEnergyBuffer {
                capacity: VOID_BATTERY_CAPACITY as i32,
                max_insert: 4_096,
                max_extract: 4_096,
                insert_faces: [true; 6],
                extract_faces: [true; 6],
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
        let _ = &kin_be;
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, KineticPart, Rotation, register_part};
            let _ = register_part(r, VOID_MOTOR, &kin_be, |q| {
                let face = q
                    .property("facing")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(mod_api::Direction::North);
                let out_rpm = match q.data.get(&"OutRpm".into()) {
                    Some(Tag::Float(bits)) => f32::from_bits(*bits),
                    _ => 0.0,
                };
                let part = KineticPart::half(face);
                if out_rpm.abs() >= 0.5 {
                    Some(part.generating(out_rpm, 32.0))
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
                    .unwrap_or(mod_api::Direction::North);
                let f2 = q
                    .property("facing_2")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(mod_api::Direction::East);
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
        if !block_id.starts_with("createutilities:void_") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);

        // Enforce private ownership if locked by another player.
        if !VOID_NET.with_borrow(|n| n.can_access(&dim, click.pos, click.player)) {
            let _ = player.action_bar(host, Text::literal("This Void block is private to its owner"));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1. Wrench cycles channel (or sneak-wrench toggles private ownership).
        if held_id.as_deref() == Some("create:wrench") {
            if sneaking {
                if let Some(private) =
                    VOID_NET.with_borrow_mut(|n| n.toggle_owner(&dim, click.pos, click.player))
                {
                    let msg = if private {
                        "Void Block: Private (locked to you)"
                    } else {
                        "Void Block: Public"
                    };
                    let _ = player.action_bar(host, Text::literal(msg));
                }
            } else {
                let ch = VOID_NET.with_borrow_mut(|n| {
                    let ch = n.cycle_channel(&dim, click.pos);
                    if block_id == VOID_BATTERY {
                        n.batteries
                            .insert((dim.clone(), click.pos), n.battery_energy[usize::from(ch)]);
                    } else if block_id == VOID_TANK {
                        let f = &n.tank_fluids[usize::from(ch)];
                        n.tanks.insert(
                            (dim.clone(), click.pos),
                            (f.fluid_id().map(str::to_owned), f.amount_mb),
                        );
                    } else if block_id == VOID_MOTOR {
                        n.remove_motor(&dim, click.pos);
                        n.motors.insert((dim.clone(), click.pos), 0.0);
                    }
                    ch
                });
                level.play_sound(
                    host,
                    "minecraft:block.end_portal_frame.fill",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.6,
                    1.0 + (ch as f32) * 0.04,
                    None,
                );
                let _ = player.action_bar(host, Text::literal(format!("Void Channel set to #{ch}")));
            }
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 2. Void Chest: item insert/extract by hand.
        if block_id == void_chest::BLOCK {
            let channel = VOID_NET.with_borrow(|n| usize::from(n.channel_of(&dim, click.pos)));
            if void_chest::click(host, level, &dim, channel, player, click.hand) {
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 3. Void Battery: register + bare-hand charge inspection.
        if block_id == VOID_BATTERY && held_id.is_none() {
            let (ch, fe) = VOID_NET.with_borrow_mut(|n| {
                let ch = n.channel_of(&dim, click.pos);
                let fe = n.battery_energy[usize::from(ch)];
                n.batteries.entry((dim.clone(), click.pos)).or_insert(fe);
                (ch, fe)
            });
            let _ = player.action_bar(
                host,
                Text::literal(format!(
                    "Void Battery #{ch}: {fe} / {VOID_BATTERY_CAPACITY} FE"
                )),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 4. Void Tank: wireless bucket fill/empty + bare-hand inspection.
        if block_id == VOID_TANK {
            let ch = VOID_NET.with_borrow(|n| usize::from(n.channel_of(&dim, click.pos)));
            if let Some(ref item) = held_id {
                if item == "minecraft:bucket" {
                    let extracted =
                        VOID_NET.with_borrow_mut(|n| n.tank_fluids[ch].extract_bucket());
                    if let Some(filled) = extracted
                        && held::use_one(host, player, click.hand)
                        && let Some(stack) = held::stack(&*host, &filled, 1)
                    {
                        let _ = player.give_stack(host, stack);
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
                    let inserted =
                        VOID_NET.with_borrow_mut(|n| n.tank_fluids[ch].insert_bucket(item));
                    if inserted {
                        if !held::empty_one(host, player, click.hand, item) {
                            let _ = VOID_NET.with_borrow_mut(|n| n.tank_fluids[ch].extract_bucket());
                            return Flow::Continue;
                        }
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
                let (fluid, mb) = VOID_NET.with_borrow(|n| {
                    let f = &n.tank_fluids[ch];
                    (
                        if f.bucket_item.is_empty() {
                            "Empty".to_owned()
                        } else {
                            f.bucket_item.trim_end_matches("_bucket").to_owned()
                        },
                        f.amount_mb,
                    )
                });
                let _ = player.action_bar(
                    host,
                    Text::literal(format!(
                        "Void Tank #{ch}: {fluid} ({mb} / {VOID_TANK_CAPACITY_MB} mB)"
                    )),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 5. Void Motor: register + bare-hand RPM inspection.
        if block_id == VOID_MOTOR && held_id.is_none() {
            let (ch, rpm) = VOID_NET.with_borrow_mut(|n| {
                let ch = n.channel_of(&dim, click.pos);
                n.motors.entry((dim.clone(), click.pos)).or_insert(0.0);
                (ch, n.motor_rpm[usize::from(ch)])
            });
            let _ = player.action_bar(
                host,
                Text::literal(format!("Void Motor #{ch}: {rpm:.0} RPM")),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        Flow::Continue
    }
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

/// Each block's channel, owner, batteries, and wireless FE/fluid channels into the void chests' file.
fn write_blocks(data: &mut mod_api::Compound) {
    VOID_NET.with_borrow(|n| {
        let blocks = n.block_channel.iter().map(|((dim, pos), channel)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Channel", Tag::Int(i32::from(*channel)));
            if let Some(owner) = n.block_owner.get(&(dim.clone(), *pos)) {
                let id = format!("{owner:032x}");
                saved::put(&mut c, "Owner", Tag::String(id.as_str().into()));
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

        let energy = n.battery_energy.iter().enumerate().map(|(ch, &fe)| {
            mod_api::Compound::from([
                ("Channel".into(), Tag::Int(ch as i32)),
                ("Fe".into(), Tag::Long(fe as i64)),
            ])
        });
        saved::put(data, "BatteryEnergy", saved::list(energy));

        let tanks = n.tank_fluids.iter().enumerate().filter_map(|(ch, f)| {
            (f.amount_mb > 0 && !f.bucket_item.is_empty()).then(|| {
                mod_api::Compound::from([
                    ("Channel".into(), Tag::Int(ch as i32)),
                    ("Bucket".into(), Tag::String(f.bucket_item.as_str().into())),
                    ("Amount".into(), Tag::Int(f.amount_mb as i32)),
                ])
            })
        });
        saved::put(data, "TankFluids", saved::list(tanks));
    });
}

fn read_blocks(data: &mod_api::Compound) {
    VOID_NET.with_borrow_mut(|n| {
        for c in saved::entries(data, "Blocks") {
            if let Some(place) = saved::place(c) {
                n.block_channel
                    .insert(place.clone(), saved::int(c, "Channel") as u8 % (CHANNELS as u8));
                if let Some(owner) =
                    saved::text(c, "Owner").and_then(|s| u128::from_str_radix(&s, 16).ok())
                {
                    n.block_owner.insert(place, owner);
                }
            }
        }
        for c in saved::entries(data, "BatteryEnergy") {
            let ch = saved::int(c, "Channel");
            if (0..CHANNELS as i32).contains(&ch) {
                n.battery_energy[ch as usize] =
                    (saved::long(c, "Fe").max(0) as u64).min(VOID_BATTERY_CAPACITY);
            }
        }
        for c in saved::entries(data, "Batteries") {
            if let Some(place) = saved::place(c) {
                let ch = usize::from(n.channel_of(&place.0, place.1));
                n.batteries.insert(place, n.battery_energy[ch]);
            }
        }
        for c in saved::entries(data, "TankFluids") {
            let ch = saved::int(c, "Channel");
            if (0..CHANNELS as i32).contains(&ch)
                && let Some(bucket) = saved::text(c, "Bucket")
            {
                n.tank_fluids[ch as usize] = engine::FluidSlot {
                    bucket_item: bucket,
                    amount_mb: (saved::int(c, "Amount").max(0) as u32).min(VOID_TANK_CAPACITY_MB),
                };
            }
        }
        for c in saved::entries(data, "TankBlocks") {
            if let Some(place) = saved::place(c) {
                let ch = usize::from(n.channel_of(&place.0, place.1));
                let f = &n.tank_fluids[ch];
                n.tanks.insert(place, (f.fluid_id().map(str::to_owned), f.amount_mb));
            }
        }
        for c in saved::entries(data, "MotorBlocks") {
            if let Some(place) = saved::place(c) {
                n.motors.insert(place, 0.0);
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

fn sample_motor_input_rpm(host: &dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3]) -> f32 {
    let face = level
        .block_state(host, pos)
        .and_then(|st| {
            let facts = host.block_states();
            st.property(&facts, "facing")
                .ok()
                .flatten()
                .and_then(create_kinetics::parse_direction)
        })
        .unwrap_or(mod_api::Direction::North);
    let offset = match face {
        mod_api::Direction::Down => [0, -1, 0],
        mod_api::Direction::Up => [0, 1, 0],
        mod_api::Direction::North => [0, 0, -1],
        mod_api::Direction::South => [0, 0, 1],
        mod_api::Direction::West => [-1, 0, 0],
        mod_api::Direction::East => [1, 0, 0],
    };
    let nb = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
    create_kinetics::face_speed(level, nb, create_kinetics::opposite(face)).unwrap_or(0.0)
}
