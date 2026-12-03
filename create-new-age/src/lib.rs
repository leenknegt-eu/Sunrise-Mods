//! Create: New Age native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers `create_new_age:energising`, computes magnetic generator output from surrounding magnet
//! blocks + adjacent `create:kinetic` shaft speed, handles nuclear fuel insertion into Reactor Fuel
//! Acceptors (lighting adjacent Reactor Rods), energiser overcharging, street light brightness
//! cycling, and `create:wrench` mode/orientation toggling.

mod engine;
mod held;
mod placement;

use engine::{
    CNA_RECIPE_TYPE, builtin_energising, cycle_axis, energiser_tier_name, generator_fe_per_tick,
    heater_blaze_state, magnet_strength, rotate_horizontal,
};
use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide, Identifier,
    InteractionResult, ItemStack, LevelRef, Registrar, RegistrationContext, ReloadContext,
    RightClickBlockEvent, ServerHost, SoundSource, Tag, TagsUpdateCause, TagsUpdatedEvent, Text,
};
use std::cell::RefCell;

thread_local! {
    static ENERGISING: RefCell<Vec<(String, String, u64)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct CreateNewAge;

#[mod_api::sunrise_mod]
impl Hooks for CreateNewAge {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        r.register_recipe_type(CNA_RECIPE_TYPE);
        r.register_raw_recipe_serializer(CNA_RECIPE_TYPE, CNA_RECIPE_TYPE);
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if !matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            return;
        }
        let mut loaded = Vec::new();
        for recipe in cx.recipes_of_type(CNA_RECIPE_TYPE).iter() {
            let energy = recipe
                .json
                .get("energy_needed")
                .and_then(|v| v.as_u64())
                .unwrap_or(1000);
            let ing = recipe
                .json
                .get("ingredients")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                // 26.3 writes an ingredient as `"id"`, a tag as `"#id"`.
                .and_then(|v| v.as_str())
                .filter(|id| !id.starts_with('#'));
            let out = recipe
                .json
                .get("results")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|o| o.get("id"))
                .and_then(|v| v.as_str());
            if let (Some(i), Some(o)) = (ing, out) {
                loaded.push((i.to_owned(), o.to_owned(), energy));
            }
        }
        ENERGISING.with_borrow_mut(|v| *v = loaded);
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
        if !block_id.starts_with("create_new_age:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1. Energiser overcharging items.
        if let Some(tier) = energiser_tier_name(&block_id) {
            if let Some(ref item_id) = held_id {
                if item_id != "create:wrench" {
                    if let Some((out_id, cost)) = lookup_energising(item_id) {
                        if let Some(stack) = make_stack(host, &out_id, 1) {
                            if !held::use_one(host, player, click.hand) {
                                return Flow::Continue;
                            }
                            let _ = player.give_stack(host, stack);
                            level.play_sound(
                                host,
                                "minecraft:entity.lightning_bolt.impact",
                                center(click.pos),
                                SoundSource::Blocks,
                                0.5,
                                1.5,
                                None,
                            );
                            let _ = player.tell(
                                host,
                                Text::literal(format!(
                                    "{tier} Energiser overcharged -> {out_id} ({cost} FE)"
                                )),
                            );
                            *event.cancellation_result = InteractionResult::Success;
                            return Flow::Cancel;
                        }
                    }
                }
            }
        }

        // 2. Nuclear Fuel inserted into Reactor Fuel Acceptor lights nearby Reactor Rods & Heaters.
        if block_id == "create_new_age:reactor_fuel_acceptor"
            && held_id.as_deref() == Some("create_new_age:nuclear_fuel")
        {
            if !held::use_one(host, player, click.hand) {
                return Flow::Continue;
            }
            let mut lit_rods = 0u32;
            for dx in -2..=2 {
                for dy in -2..=2 {
                    for dz in -2..=2 {
                        let p = [click.pos[0] + dx, click.pos[1] + dy, click.pos[2] + dz];
                        if let Some(st) = level.block_state(&*host, p) {
                            let bid = st.block().id(&*host).map(str::to_owned);
                            if bid.as_deref() == Some("create_new_age:reactor_rod") {
                                let updated = {
                                    let facts = host.block_states();
                                    st.with(&facts, "lit", "true").ok()
                                };
                                if let Some(u) = updated {
                                    let _ = level.set_block(host, p, u, flags);
                                    lit_rods += 1;
                                }
                            } else if bid.as_deref() == Some("create_new_age:heater") {
                                let updated = {
                                    let facts = host.block_states();
                                    st.with(&facts, "blaze", heater_blaze_state(800)).ok()
                                };
                                if let Some(u) = updated {
                                    let _ = level.set_block(host, p, u, flags);
                                }
                            }
                        }
                    }
                }
            }
            level.play_sound(
                host,
                "minecraft:block.beacon.activate",
                center(click.pos),
                SoundSource::Blocks,
                0.8,
                1.2,
                None,
            );
            let _ = player.tell(
                host,
                Text::literal(format!(
                    "Loaded Nuclear Fuel (ignited {lit_rods} reactor rods)"
                )),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 3. Bare-hand inspection on Generator Coil or Carbon Brushes reports magnetic FE/t.
        if held_id.is_none()
            && matches!(
                block_id.as_str(),
                "create_new_age:generator_coil" | "create_new_age:carbon_brushes"
            )
        {
            let mut total_mag = 0u32;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if dx == 0 && dy == 0 && dz == 0 {
                            continue;
                        }
                        let p = [click.pos[0] + dx, click.pos[1] + dy, click.pos[2] + dz];
                        if let Some(st) = level.block_state(&*host, p) {
                            if let Some(bid) = st.block().id(&*host) {
                                total_mag += magnet_strength(bid);
                            }
                        }
                    }
                }
            }
            let rpm = sample_adjacent_create_rpm(host, level, click.pos);
            let fe = generator_fe_per_tick(total_mag, rpm);
            let _ = player.tell(
                host,
                Text::literal(format!(
                    "Generator: magnetic strength {total_mag}, {rpm:.1} RPM -> {fe} FE/t"
                )),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 4. Bare-hand click on Street Light toggles light level 0 <-> 15.
        if held_id.is_none() && block_id == "create_new_age:street_light" {
            let next_state = {
                let facts = host.block_states();
                let cur = state
                    .property(&facts, "light_level")
                    .ok()
                    .flatten()
                    .unwrap_or("0");
                let next = if cur == "0" { "15" } else { "0" };
                state.with(&facts, "light_level", next).ok()
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 5. Wrench toggles electrical connector mode and rotates machines/coils.
        if held_id.as_deref() == Some("create:wrench") {
            let (next_state, msg) = {
                let facts = host.block_states();
                if block_id == "create_new_age:electrical_connector" {
                    let cur = state
                        .property(&facts, "mode")
                        .ok()
                        .flatten()
                        .unwrap_or("inert");
                    let next = if cur == "inert" { "pull" } else { "inert" };
                    (
                        state.with(&facts, "mode", next).ok(),
                        Some(format!("Electrical Connector mode: {next}")),
                    )
                } else if let Ok(Some(axis)) = state.property(&facts, "axis") {
                    (state.with(&facts, "axis", cycle_axis(axis)).ok(), None)
                } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                    if matches!(facing, "north" | "south" | "east" | "west") {
                        (
                            state.with(&facts, "facing", rotate_horizontal(facing)).ok(),
                            None,
                        )
                    } else {
                        (None, None)
                    }
                } else {
                    (None, None)
                }
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                if let Some(m) = msg {
                    let _ = player.tell(host, Text::literal(m));
                }
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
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

fn lookup_energising(item_id: &str) -> Option<(String, u64)> {
    let from_dp = ENERGISING.with_borrow(|v| {
        v.iter()
            .find(|(i, _, _)| i == item_id)
            .map(|(_, o, e)| (o.clone(), *e))
    });
    from_dp.or_else(|| builtin_energising(item_id).map(|(o, e)| (o.to_owned(), e)))
}

fn sample_adjacent_create_rpm(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    let mut best = 0.0_f32;
    for [dx, dy, dz] in [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ] {
        let nb = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if let Some(tag) = host.block_entity(level, nb).and_then(|be| be.data(host)) {
            if let Some(Tag::Float(theory_bits)) = tag.get(&"Theory".into()) {
                best = best.max(f32::from_bits(*theory_bits).abs());
            } else if let Some(Tag::List(speeds)) = tag.get(&"Speeds".into()) {
                if let Some(Tag::Float(s_bits)) = speeds.first() {
                    best = best.max(f32::from_bits(*s_bits).abs());
                }
            }
        }
    }
    best
}
