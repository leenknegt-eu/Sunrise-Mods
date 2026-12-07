//! Create Stuff 'N Additions native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 features:
//! - Fuelable Jetpacks (Andesite, Copper, Brass, Netherite): fuel stored on the item stack in
//!   `minecraft:custom_data.fuel`, refuelable by right-clicking with coal/charcoal/water/lava,
//!   consumed during flight (free in creative).
//! - Grapplin Whisk: launches player along their exact look vector (forward + upward grapple).
//! - Flamethrower: shoots a fire cone up to 8 blocks along player's look vector, damaging and
//!   igniting living entities in range while consuming fuel.
//! - Portable Drill: 3x3 area mining when breaking stone/ore/dirt blocks in survival.
//! - Copper Magnet: pulls nearby dropped item entities toward the player when held or active.

mod engine;
mod jar_recipes;

use engine::{is_sa_jetpack, jetpack_lift_velocity};
use mod_api::{
    self, BreakBlockEvent, Compound, EquipmentSlot, Flow, Hand, Hooks, HostSide, Identifier,
    InteractionResult, ItemStack, PlayerTickPostEvent, RightClickBlockEvent, RightClickItemEvent,
    SoundSource, Tag, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// Track each player's downward vertical speed on the previous tick for Slime Boots bounce.
    static LAST_FALL_VY: RefCell<HashMap<u128, f64>> = RefCell::new(HashMap::new());
}

const FUEL_KEY: &str = "fuel";
const MAX_FUEL: i32 = 1600;

fn stack_fuel(stack: &ItemStack) -> i32 {
    let data = stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()));
    match data {
        Some(Tag::Compound(c)) => match c.get(&FUEL_KEY.into()) {
            Some(Tag::Int(v)) => (*v).max(0),
            _ => 400, // Newly crafted jetpacks/tools start with an initial charge.
        },
        _ => 400,
    }
}

fn set_stack_fuel(stack: &mut ItemStack, fuel: i32) {
    let mut custom = match stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    custom.insert(FUEL_KEY.into(), Tag::Int(fuel.clamp(0, MAX_FUEL)));
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(custom))]);
    let _ = stack.apply_components(&patch);
}

fn look_vec(yaw_deg: f32, pitch_deg: f32) -> [f64; 3] {
    let yaw = f64::from(yaw_deg).to_radians();
    let pitch = f64::from(pitch_deg).to_radians();
    let cos_p = pitch.cos();
    [-yaw.sin() * cos_p, -pitch.sin(), yaw.cos() * cos_p]
}

#[derive(Default)]
struct StuffNAdditions;

#[mod_api::sunrise_mod]
impl Hooks for StuffNAdditions {
    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _cx: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("create_sa", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
    }

    /// Portable Drill 3x3 mining around the broken block.
    fn break_block(&self, host: &mut dyn mod_api::ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if event.cancelled {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        let Some(living) = host.living(player.entity()) else {
            return Flow::Continue;
        };
        let holding_drill = living
            .with_hand_item(&*host, Hand::Main, |s| s.item().id(&*host).map(str::to_owned))
            .flatten()
            .as_deref()
            == Some("create_sa:portable_drill");
        if !holding_drill || player.entity().is_shift_key_down(&*host) == Some(true) {
            return Flow::Continue;
        }
        let Some(level) = player.entity().level(&*host) else {
            return Flow::Continue;
        };
        let drop_items = player.is_creative(&*host) != Some(true);
        let [bx, by, bz] = event.pos;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let p = [bx + dx, by + dy, bz + dz];
                    if let Some(st) = level.block_state(&*host, p)
                        && let Some(id) = st.block().id(&*host)
                        && !matches!(
                            id,
                            "minecraft:air"
                                | "minecraft:cave_air"
                                | "minecraft:void_air"
                                | "minecraft:bedrock"
                                | "minecraft:obsidian"
                                | "minecraft:water"
                                | "minecraft:lava"
                        )
                    {
                        let _ = level.destroy_block(
                            host,
                            p,
                            drop_items,
                            None,
                            Some(player.entity()),
                            false,
                        );
                    }
                }
            }
        }
        Flow::Continue
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held_id = click.stack.item().id(&*host).map(str::to_owned);
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let ent = player.entity();

        // 1. Grapplin Whisk: pulls player along their exact look direction.
        if held_id.as_deref() == Some("create_sa:grapplin_whisk") {
            let rot = ent.rotation(&*host).unwrap_or([0.0; 2]);
            let dir = look_vec(rot[0], rot[1]);
            let v = ent.delta_movement(&*host).unwrap_or([0.0; 3]);
            let _ = ent.set_delta_movement(
                host,
                [
                    (v[0] + dir[0] * 1.1).clamp(-1.8, 1.8),
                    (v[1] + dir[1] * 0.9 + 0.35).clamp(-0.5, 1.1),
                    (v[2] + dir[2] * 1.1).clamp(-1.8, 1.8),
                ],
            );
            let _ = ent.sync_velocity(host);
            player.play_sound(
                host,
                "minecraft:entity.fishing_bobber.throw",
                SoundSource::Players,
                0.8,
                1.2,
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 2. Flamethrower: damages & ignites living entities in an 8-block cone ahead.
        if held_id.as_deref() == Some("create_sa:flamethrower") {
            let creative = player.is_creative(&*host) == Some(true);
            let mut stack = click.stack.clone();
            let fuel = stack_fuel(&stack);
            if !creative && fuel < 4 {
                let _ = player.action_bar(host, Text::literal("Flamethrower out of fuel!"));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if !creative
                && let Some(living) = host.living(ent)
            {
                set_stack_fuel(&mut stack, fuel - 4);
                let _ = living.set_hand_item(host, click.hand, Some(stack));
            }
            if let (Some(pos), Some(level)) = (ent.position(&*host), ent.level(&*host)) {
                let rot = ent.rotation(&*host).unwrap_or([0.0; 2]);
                let dir = look_vec(rot[0], rot[1]);
                let eye = [pos[0], pos[1] + 1.4, pos[2]];
                let min = [eye[0] - 8.5, eye[1] - 4.0, eye[2] - 8.5];
                let max = [eye[0] + 8.5, eye[1] + 4.0, eye[2] + 8.5];
                let mut targets = Vec::new();
                let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
                    if e.id() != ent.id()
                        && host.living(e).is_some()
                        && let Some(ep) = e.position(&*host)
                    {
                        let rel = [ep[0] - eye[0], ep[1] + 0.8 - eye[1], ep[2] - eye[2]];
                        let dist = (rel[0] * rel[0] + rel[1] * rel[1] + rel[2] * rel[2]).sqrt();
                        if dist > 0.1 && dist <= 8.0 {
                            let dot = (rel[0] * dir[0] + rel[1] * dir[1] + rel[2] * dir[2]) / dist;
                            if dot > 0.82 {
                                targets.push(e);
                            }
                        }
                    }
                    std::ops::ControlFlow::Continue(())
                });
                for target in targets {
                    let _ = target.hurt(host, "minecraft:on_fire", 4.0, Some(ent), Some(ent));
                    target.set_remaining_fire_ticks(host, 80);
                }
            }
            player.play_sound(
                host,
                "minecraft:entity.blaze.shoot",
                SoundSource::Players,
                0.7,
                1.1,
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 3. Refuel worn jetpack using coal/charcoal/lava/water bucket or filling/fueling tanks.
        if let Some(ref item_id) = held_id {
            let add_fuel = match item_id.as_str() {
                "minecraft:coal" | "minecraft:charcoal" => 200,
                "minecraft:blaze_powder" => 400,
                "create_sa:small_fueling_tank" | "create_sa:small_filling_tank" => 400,
                "create_sa:medium_fueling_tank" | "create_sa:medium_filling_tank" => 800,
                "create_sa:large_fueling_tank" | "create_sa:large_filling_tank" => 1600,
                "create_sa:creative_filling_tank" => MAX_FUEL,
                _ => 0,
            };
            if add_fuel > 0
                && let Some(living) = host.living(ent)
                && let Some(mut chest) = living
                    .with_equipment(&*host, EquipmentSlot::Chest, |s| s.project())
                    .flatten()
                && chest.item().id(&*host).is_some_and(is_sa_jetpack)
            {
                let cur = stack_fuel(&chest);
                if cur < MAX_FUEL {
                    let next = (cur + add_fuel).min(MAX_FUEL);
                    set_stack_fuel(&mut chest, next);
                    let _ = living.set_equipment(host, EquipmentSlot::Chest, Some(chest));
                    if player.is_creative(&*host) != Some(true)
                        && !item_id.contains("tank")
                    {
                        let _ = living.set_hand_item(host, click.hand, click.stack.clone().shrink(1));
                    }
                    let _ = player.action_bar(
                        host,
                        Text::literal(format!("Jetpack refueled: {next} / {MAX_FUEL}")),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        Flow::Continue
    }

    /// Block Picker: right-clicking a breakable block picks it directly into the player's inventory.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        if held_id.as_deref() != Some("create_sa:block_picker") {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(block_id) = level
            .block_state(&*host, click.pos)
            .and_then(|s| s.block().id(&*host).map(str::to_owned))
        else {
            return Flow::Continue;
        };
        if matches!(
            block_id.as_str(),
            "minecraft:air"
                | "minecraft:cave_air"
                | "minecraft:void_air"
                | "minecraft:bedrock"
                | "minecraft:barrier"
                | "minecraft:end_portal_frame"
                | "minecraft:end_portal"
                | "minecraft:nether_portal"
                | "minecraft:water"
                | "minecraft:lava"
        ) {
            return Flow::Continue;
        }
        if let Ok(ident) = Identifier::parse(&block_id)
            && let Some(item_key) = host.item_key(&ident)
            && let Some(stack) = ItemStack::new(item_key, 1)
        {
            let _ = level.destroy_block(
                host,
                click.pos,
                false,
                None,
                Some(player.entity()),
                false,
            );
            let _ = player.give_stack(host, stack);
            player.play_sound(
                host,
                "minecraft:entity.item.pickup",
                SoundSource::Players,
                0.7,
                1.2,
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let player = event.player;
        let ent = player.entity();
        let Some(living) = host.living(ent) else {
            return;
        };

        // 1. Copper Magnet in main or off hand pulls nearby item entities toward player.
        let has_magnet = [Hand::Main, Hand::Off].into_iter().any(|h| {
            living
                .with_hand_item(&*host, h, |s| s.item().id(&*host).map(str::to_owned))
                .flatten()
                .as_deref()
                == Some("create_sa:copper_magnet")
        });
        if has_magnet
            && let (Some(ppos), Some(level)) = (ent.position(&*host), ent.level(&*host))
        {
            let min = [ppos[0] - 6.0, ppos[1] - 4.0, ppos[2] - 6.0];
            let max = [ppos[0] + 6.0, ppos[1] + 4.0, ppos[2] + 6.0];
            let mut items = Vec::new();
            let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
                if e.kind(&*host)
                    .and_then(|k| k.id(&*host))
                    .is_some_and(|n| n.as_str() == "minecraft:item")
                    && let Some(ep) = e.position(&*host)
                {
                    items.push((e, ep));
                }
                std::ops::ControlFlow::Continue(())
            });
            for (item, ep) in items {
                let dx = ppos[0] - ep[0];
                let dy = (ppos[1] + 0.5) - ep[1];
                let dz = ppos[2] - ep[2];
                let d = (dx * dx + dy * dy + dz * dz).sqrt().max(0.2);
                let _ = item.set_delta_movement(host, [dx / d * 0.35, dy / d * 0.35, dz / d * 0.35]);
            }
        }

        // 1b. Slime Boots: negate fall damage and bounce upward on landing (unless sneaking).
        let wearing_slime_boots = living
            .with_equipment(&*host, EquipmentSlot::Feet, |s| {
                s.item().id(&*host).map(str::to_owned)
            })
            .flatten()
            .as_deref()
            == Some("create_sa:slime_boots");
        if wearing_slime_boots {
            let on_ground = ent.on_ground(&*host) == Some(true);
            let vel = ent.delta_movement(&*host).unwrap_or([0.0; 3]);
            let sneaking = ent.is_shift_key_down(&*host) == Some(true);
            let prev_vy = LAST_FALL_VY.with_borrow_mut(|m| {
                let prev = m.get(&player.uuid()).copied().unwrap_or(0.0);
                m.insert(player.uuid(), vel[1]);
                prev
            });
            if !on_ground && vel[1] < -0.2 {
                let _ = ent.reset_fall_distance(host);
            } else if on_ground && prev_vy < -0.45 && !sneaking {
                let _ = ent.reset_fall_distance(host);
                let bounce_y = (-prev_vy * 0.85).clamp(0.45, 1.35);
                let _ = ent.set_delta_movement(host, [vel[0] * 1.05, bounce_y, vel[2] * 1.05]);
                let _ = ent.set_on_ground(host, false);
                let _ = ent.sync_velocity(host);
                player.play_sound(
                    host,
                    "minecraft:block.slime_block.fall",
                    SoundSource::Players,
                    0.8,
                    1.0,
                );
            }
        }

        // 2. Fuel-consuming SA Jetpack flight.
        let Some(mut chest) = living
            .with_equipment(&*host, EquipmentSlot::Chest, |s| s.project())
            .flatten()
        else {
            return;
        };
        let Some(chest_id) = chest.item().id(&*host).map(str::to_owned) else {
            return;
        };
        if !is_sa_jetpack(&chest_id) || ent.on_ground(&*host) == Some(true) {
            return;
        }
        let creative = player.is_creative(&*host) == Some(true);
        let fuel = stack_fuel(&chest);
        if !creative && fuel <= 0 {
            return;
        }
        let vel = ent.delta_movement(&*host).unwrap_or([0.0; 3]);
        let sneaking = ent.is_shift_key_down(&*host) == Some(true);
        if vel[1] > 0.05 && !sneaking {
            let high_tier = chest_id.contains("brass") || chest_id.contains("netherite");
            let vy = jetpack_lift_velocity(vel[1], high_tier);
            let _ = ent.set_delta_movement(host, [vel[0], vy, vel[2]]);
            let _ = ent.sync_velocity(host);
            if !creative {
                set_stack_fuel(&mut chest, fuel - 1);
                let _ = living.set_equipment(host, EquipmentSlot::Chest, Some(chest));
            }
        }
    }
}
