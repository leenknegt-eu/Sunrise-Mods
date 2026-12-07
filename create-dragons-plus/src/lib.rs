//! Create: Dragons Plus native mod for Sunrise, compatible with `create-sunrise`.

mod engine;
mod held;
mod placement;

use engine::{CDP_RECIPE_TYPES, cauldron_step, rotate_horizontal};
use mod_api::{
    self, BlockUpdateFlags, Compound, Flow, Hand, Hooks, HostBlockStates, HostSide, Identifier,
    InteractionResult, ItemStack, ModFluidTanks, Registrar, RegistrationContext,
    RightClickBlockEvent, ServerHost, SoundSource, Tag, Text,
};

const FLUID_BLOCKS: [(&str, i32); 3] = [
    ("create_dragons_plus:fluid_hatch", 4_000),
    ("create_dragons_plus:fragile_fluid_tank", 8_000),
    ("create_dragons_plus:levitite_fragile_fluid_tank", 8_000),
];

#[derive(Default)]
struct DragonsPlus;

#[mod_api::sunrise_mod]
impl Hooks for DragonsPlus {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        for id in CDP_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        let ids: Vec<&str> = FLUID_BLOCKS.iter().map(|(id, _)| *id).collect();
        for &(id, cap) in &FLUID_BLOCKS {
            let key = r.block_key(id);
            let mut ft = ModFluidTanks::default();
            ft.tanks = vec![cap];
            ft.faces = std::array::from_fn(|_| vec![0]);
            ft.inputs = vec![0];
            ft.outputs = vec![0];
            r.block_fluids(&key, ft);
        }
        let _ = r.block_entity_type("dragon_fluid_tank").blocks(&ids).build();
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
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1. Dragon Breath Cauldron filling (dragon_breath) / bottling (glass_bottle).
        if block_id == "create_dragons_plus:dragon_breath_cauldron" {
            if held_id.as_deref() == Some("minecraft:glass_bottle") {
                let next_state = {
                    let facts = host.block_states();
                    let cur = state
                        .property(&facts, "level")
                        .ok()
                        .flatten()
                        .unwrap_or("1");
                    cauldron_step(cur, false).and_then(|n| state.with(&facts, "level", n).ok())
                };
                if let Some(next_state) = next_state {
                    if !held::use_one(host, player, click.hand) {
                        return Flow::Continue;
                    }
                    let _ = level.set_block(host, click.pos, next_state, flags);
                    if let Some(stack) = make_stack(host, "minecraft:dragon_breath", 1) {
                        let _ = player.give_stack(host, stack);
                    }
                    level.play_sound(
                        host,
                        "minecraft:item.bottle.fill_dragonbreath",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.8,
                        1.0,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if held_id.as_deref() == Some("minecraft:dragon_breath") {
                let next_state = {
                    let facts = host.block_states();
                    let cur = state
                        .property(&facts, "level")
                        .ok()
                        .flatten()
                        .unwrap_or("1");
                    cauldron_step(cur, true).and_then(|n| state.with(&facts, "level", n).ok())
                };
                if let Some(next_state) = next_state {
                    if !held::empty_one(host, player, click.hand, "minecraft:dragon_breath") {
                        return Flow::Continue;
                    }
                    let _ = level.set_block(host, click.pos, next_state, flags);
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 2. Bucket fill/drain & bare-hand inspection on Fluid Hatch and Fragile Fluid Tanks (`FLUIDS`).
        if let Some(&(_, cap_mb)) = FLUID_BLOCKS.iter().find(|(id, _)| *id == block_id)
            && held_id.as_deref() != Some("create:wrench")
            && let Some(be) = host.block_entity(level, click.pos)
        {
            let data = be.data(&*host).unwrap_or_default();
            let (cur_f, cur_amt) = read_first_tank(&data);
            if let Some(ref item_id) = held_id {
                if item_id.ends_with("_bucket") && item_id != "minecraft:bucket" {
                    let fid = item_id.trim_end_matches("_bucket");
                    if (cur_f.is_none() || cur_f.as_deref() == Some(fid))
                        && cur_amt + 1_000 <= cap_mb
                        && held::empty_one(host, player, click.hand, item_id)
                    {
                        let next_amt = cur_amt + 1_000;
                        let _ = be.merge_data(host, write_first_tank(Some(fid), next_amt));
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
                } else if item_id == "minecraft:bucket"
                    && let Some(ref fid) = cur_f
                    && cur_amt >= 1_000
                    && let Some(b_stack) = make_stack(host, &format!("{fid}_bucket"), 1)
                    && held::use_one(host, player, click.hand)
                {
                    let _ = player.give_stack(host, b_stack);
                    let rem = cur_amt - 1_000;
                    let _ = be.merge_data(host, write_first_tank((rem > 0).then_some(fid.as_str()), rem));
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
            } else {
                let label = cur_f.as_deref().unwrap_or("Empty");
                let _ = player.action_bar(
                    host,
                    Text::literal(format!("Tank: {label} ({cur_amt}/{cap_mb} mB)")),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 3. Wrench rotation on Fluid Hatch.
        if block_id == "create_dragons_plus:fluid_hatch"
            && held_id.as_deref() == Some("create:wrench")
        {
            let next_state = {
                let facts = host.block_states();
                state
                    .property(&facts, "facing")
                    .ok()
                    .flatten()
                    .and_then(|f| state.with(&facts, "facing", rotate_horizontal(f)).ok())
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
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

fn read_first_tank(nbt: &Compound) -> (Option<String>, i32) {
    let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
        return (None, 0);
    };
    let Some(Tag::Compound(first)) = list.first() else {
        return (None, 0);
    };
    let amount = match first.get(&"Amount".into()) {
        Some(Tag::Int(a)) if *a > 0 => *a,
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

fn write_first_tank(fluid: Option<&str>, amount: i32) -> Compound {
    let mut t = Compound::new();
    t.insert(
        "Fluid".into(),
        Tag::String(fluid.unwrap_or("minecraft:empty").into()),
    );
    t.insert("Amount".into(), Tag::Int(amount));
    Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(t)]))])
}
