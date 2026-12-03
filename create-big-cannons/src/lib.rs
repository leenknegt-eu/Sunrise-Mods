//! Create Big Cannons native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers all 12 custom `createbigcannons:*` recipe types, handles multi-block cannon loading
//! (powder charges, shells, ram rod, worm), live ballistic projectile simulation with gravity,
//! drag, smoke trails, and impact explosions, breech/mount wrench controls, and block armor inspection.

mod engine;

use engine::{
    ActiveProjectile, CBC_RECIPE_TYPES, CannonMaterial, CannonWorld, ShellSpec, facing_vector,
    is_propellant, rotate_horizontal,
};
use mod_api::{
    self, DataPackFilesEvent, BlockUpdateFlags, ExplosionInteraction, ExplosionSettings, Flow, Hand, Hooks,
    HostBlockStates, HostSide, Identifier, InteractionResult, ItemStack, LevelTickPostEvent,
    ParticleKey, ParticleOptions, Registrar, RegistrationContext, RightClickBlockEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Text,
};
use std::cell::RefCell;
use std::sync::OnceLock;

static EXPLOSION_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();
static SMOKE_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();

thread_local! {
    static WORLD: RefCell<CannonWorld> = RefCell::new(CannonWorld::default());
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

#[mod_api::sunrise_mod]
impl Hooks for CreateBigCannons {
    /// The jar's advancements in other mods' namespaces, left out. A mod's `data/` may not hold
    /// them (`tools/upgrade-jar-data`).
    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        event.files.extend(overrides());
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        for id in CBC_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        let _ = EXPLOSION_PARTICLE.set(r.particle_key("minecraft:explosion"));
        let _ = SMOKE_PARTICLE.set(r.particle_key("minecraft:large_smoke"));
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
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
            let cell = proj.step();
            if let Some(&smoke) = SMOKE_PARTICLE.get() {
                let opts = ParticleOptions::simple(smoke);
                level.send_particles(host, &opts, None, proj.pos, [0.1, 0.1, 0.1], 0.01, 2);
            }
            let hit_solid = level
                .block_state(&*host, cell)
                .and_then(|s| s.block().id(&*host).map(str::to_owned))
                .is_some_and(|name| {
                    !matches!(
                        name.as_str(),
                        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                    )
                });
            if hit_solid || proj.age_ticks >= 200 || proj.pos[1] < -64.0 {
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
            let tier = CannonMaterial::from_block_id(&block_id)
                .map(|m| format!("{m:?} (max {} charges)", m.max_safe_charges()))
                .unwrap_or_else(|| "Standard block".to_owned());
            let _ = player.tell(host, Text::literal(format!("Armor Inspect [{block_id}]: {tier}")));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        if !block_id.starts_with("createbigcannons:") {
            return Flow::Continue;
        }

        // 2. Loading, ramming, unloading, and firing on Cannon Mounts or Breeches.
        let is_mount_or_breech = matches!(
            block_id.as_str(),
            "createbigcannons:cannon_mount" | "createbigcannons:fixed_cannon_mount"
        ) || block_id.contains("breech");

        if is_mount_or_breech {
            let key = (dim.clone(), click.pos);
            let max_charges = CannonMaterial::from_block_id(&block_id)
                .map_or(6, CannonMaterial::max_safe_charges);

            if let Some(ref item_id) = held_id {
                if is_propellant(item_id) {
                    let loaded = WORLD.with_borrow_mut(|w| {
                        let entry = w.mounts.entry(key.clone()).or_default();
                        if entry.load_charge(max_charges) {
                            Some(entry.charges)
                        } else {
                            None
                        }
                    });
                    if let Some(charges) = loaded {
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
                            Text::literal(format!("Loaded propellant ({charges}/{max_charges})")),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if ShellSpec::from_item_id(item_id).is_some() {
                    let loaded = WORLD.with_borrow_mut(|w| {
                        w.mounts.entry(key.clone()).or_default().load_shell(item_id)
                    });
                    if loaded {
                        level.play_sound(
                            host,
                            "minecraft:block.anvil.place",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.6,
                            1.1,
                            None,
                        );
                        let _ = player.tell(host, Text::literal(format!("Loaded shell: {item_id}")));
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if item_id == "createbigcannons:ram_rod" {
                    let ok = WORLD.with_borrow_mut(|w| w.mounts.entry(key.clone()).or_default().ram());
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
                        let _ = player.tell(host, Text::literal("Rammed cannon chamber — ready to fire!"));
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if item_id == "createbigcannons:worm" {
                    let (charges, shell) = WORLD.with_borrow_mut(|w| {
                        w.mounts.entry(key.clone()).or_default().unload()
                    });
                    if charges > 0 || shell.is_some() {
                        if charges > 0 {
                            if let Some(s) = make_stack(host, "createbigcannons:powder_charge", charges) {
                                let _ = player.give_stack(host, s);
                            }
                        }
                        if let Some(ref sh) = shell {
                            if let Some(s) = make_stack(host, sh, 1) {
                                let _ = player.give_stack(host, s);
                            }
                        }
                        let _ = player.tell(host, Text::literal("Unloaded cannon chamber"));
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            } else {
                // Bare-hand click on a loaded mount/breech fires the cannon!
                let fired = WORLD.with_borrow_mut(|w| {
                    let entry = w.mounts.get_mut(&key)?;
                    if !entry.ready_to_fire() {
                        return None;
                    }
                    let (charges, shell) = entry.unload();
                    Some((charges, shell?))
                });
                if let Some((charges, shell_id)) = fired {
                    if let Some(spec) = ShellSpec::from_item_id(&shell_id) {
                        let dir_str = {
                            let facts = host.block_states();
                            state
                                .property(&facts, "facing")
                                .ok()
                                .flatten()
                                .unwrap_or("north")
                                .to_owned()
                        };
                        let mut dir = facing_vector(&dir_str);
                        // Slight upward elevation when horizontal so artillery arcs cleanly.
                        if dir[1].abs() < 0.01 {
                            dir[1] = 0.25;
                        }
                        let muzzle = [
                            f64::from(click.pos[0]) + 0.5 + dir[0] * 2.0,
                            f64::from(click.pos[1]) + 1.5 + dir[1] * 2.0,
                            f64::from(click.pos[2]) + 0.5 + dir[2] * 2.0,
                        ];
                        let proj = ActiveProjectile::launch(dim, muzzle, dir, charges, 4, spec);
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
                        let _ = player.tell(
                            host,
                            Text::literal(format!("Cannon fired {shell_id} with {charges} charges!")),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            }
        }

        // 3. Wrench rotation & breech opening on CBC blocks.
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

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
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
        assert!(files.iter().all(|(key, _)| key.contains('/') && key.contains(':')));
    }
}
