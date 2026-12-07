//! Create: Enchantment Industry native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers `create_enchantment_industry:grinding` & `infusing` recipe types, implements
//! `BlockPart::enchant_power_bonus` for Brass (+3) and Creative (+15) Bookshelves, liquid XP
//! storage & hatching (`experience_hatch`), experience lantern illumination, blaze enchanter/forger
//! fueling, super experience nugget consumption, and `create:wrench` adjustments.

mod create_kinetics;
mod engine;
mod grindstone;
mod held;
mod placement;
mod saved;

use engine::{
    CEI_RECIPE_TYPES, XpStore, bookshelf_power, lantern_light_from_xp, next_blaze_state,
    rotate_horizontal, xp_value_of_item,
};
use mod_api::{
    self, BlockPart, BlockUpdateFlags, Compound, EnchantPowerBonusEvent, Flow, Hand, Hooks, Host,
    HostBlockStates, HostSide, InteractionResult, LevelTickPostEvent, ModFluidTanks, Registrar,
    RegistrationContext, ReloadContext, RightClickBlockEvent, RightClickItemEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Tag, TagsUpdateCause, TagsUpdatedEvent, Text,
};
use std::cell::RefCell;

pub(crate) const MACHINE_XP_CAP_MB: u32 = 8000;
const XP_FLUID_ID: &str = "create_enchantment_industry:experience";
const XP_FLUID_BLOCKS: [&str; 8] = [
    "create_enchantment_industry:printer",
    "create_enchantment_industry:blaze_enchanter",
    "create_enchantment_industry:classic_blaze_enchanter",
    "create_enchantment_industry:blaze_forger",
    "create_enchantment_industry:experience_hatch",
    "create_enchantment_industry:experience_lantern",
    "create_enchantment_industry:grindstone_drain",
    "create_enchantment_industry:infuser",
];

thread_local! {
    pub(crate) static XP: RefCell<XpStore> = RefCell::new(XpStore::default());
    /// Last synced fluid tank amount per `(dim, pos)` so Create pump/pipe changes sync bidirectionally.
    static LAST_SYNCED_XP: RefCell<std::collections::HashMap<(String, [i32; 3]), u32>> =
        RefCell::new(std::collections::HashMap::new());
    /// Dropped XP nuggets from broken machines `(dim, pos, nugget_count)`.
    static XP_DROPS: RefCell<Vec<(String, [i32; 3], u32)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct EnchantmentIndustry;

#[mod_api::sunrise_mod]
impl Hooks for EnchantmentIndustry {
    /// A block gone takes its state with it; what it held drops in the level's next tick.
    fn block_changed(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::BlockChangedEvent,
    ) {
        let old = level.state_block(event.old);
        if !old.is_some_and(|b| b.starts_with("create_enchantment_industry:"))
            || old == level.state_block(event.new)
        {
            return;
        }
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let lost_xp = XP.with_borrow_mut(|s| {
            let amt = s.amount(dim, pos);
            s.remove(dim, pos);
            amt
        });
        LAST_SYNCED_XP.with_borrow_mut(|m| {
            m.remove(&(dim.to_owned(), pos));
        });
        let new = level.state_block(event.new);
        if let Some(nb) = new
            && (XP_FLUID_BLOCKS.contains(&nb) || nb == grindstone::BLOCK)
        {
            LAST_SYNCED_XP.with_borrow_mut(|m| {
                m.entry((dim.to_owned(), pos)).or_insert(0);
            });
        }
        let nuggets = lost_xp / 3;
        if nuggets > 0 {
            XP_DROPS.with_borrow_mut(|d| d.push((dim.to_owned(), pos, nuggets)));
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let drops =
            XP_DROPS.with_borrow_mut(|d| d.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
        for (_, pos, nuggets) in drops {
            held::drop_at(
                host,
                event.level,
                pos,
                "create_enchantment_industry:super_experience_nugget",
                nuggets,
            );
        }

        // Bidirectional sync between `XP` store and Sunrise `FLUIDS` tanks so Create pipes/pumps
        // move `create_enchantment_industry:experience` into/out of every CEI machine.
        let tracked: Vec<[i32; 3]> = LAST_SYNCED_XP.with_borrow(|m| {
            let mut ps: Vec<[i32; 3]> = m
                .keys()
                .filter(|(d, _)| d == &dim)
                .map(|(_, p)| *p)
                .collect();
            XP.with_borrow(|s| {
                for ((d, p), _) in s.iter() {
                    if *d == dim && !ps.contains(p) {
                        ps.push(*p);
                    }
                }
            });
            ps
        });
        for pos in tracked {
            let Some(be) = host.block_entity(event.level, pos) else {
                continue;
            };
            let local_mb = be
                .data(&*host)
                .map(|d| read_xp_tank(&d))
                .unwrap_or(0);
            let prev = LAST_SYNCED_XP.with_borrow(|m| m.get(&(dim.clone(), pos)).copied().unwrap_or(0));
            let store_mb = XP.with_borrow_mut(|s| {
                if local_mb != prev {
                    if local_mb > prev {
                        s.deposit(&dim, pos, local_mb - prev, MACHINE_XP_CAP_MB);
                    } else {
                        s.withdraw(&dim, pos, prev - local_mb);
                    }
                }
                s.amount(&dim, pos)
            });
            LAST_SYNCED_XP.with_borrow_mut(|m| {
                m.insert((dim.clone(), pos), store_mb);
            });
            if store_mb != local_mb {
                let mut t = Compound::new();
                t.insert(
                    "Fluid".into(),
                    Tag::String(if store_mb > 0 { XP_FLUID_ID } else { "minecraft:empty" }.into()),
                );
                t.insert("Amount".into(), Tag::Int(store_mb as i32));
                let _ = be.merge_data(
                    host,
                    Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(t)]))]),
                );
            }
        }
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            grindstone::load(cx);
        }
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        grindstone::register(r);
        saved::register(r, "create_enchantment_industry:machines");
        for id in CEI_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        for shelf in [
            "create_enchantment_industry:brass_bookshelf",
            "create_enchantment_industry:creative_bookshelf",
        ] {
            let key = r.block_key(shelf);
            r.block_part(key, CeiBookshelfPart);
        }
        for id in XP_FLUID_BLOCKS {
            let key = r.block_key(id);
            let mut ft = ModFluidTanks::default();
            ft.tanks = vec![MACHINE_XP_CAP_MB as i32];
            ft.faces = std::array::from_fn(|_| vec![0]);
            ft.inputs = vec![0];
            ft.outputs = vec![0];
            r.block_fluids(&key, ft);
        }
        let _ = r
            .block_entity_type("xp_fluid_machine")
            .blocks(&XP_FLUID_BLOCKS)
            .build();
    }

    fn level_load(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::LevelLoadEvent<'_>,
    ) {
        saved::open(host, event.dimension, read_state);
    }

    fn world_saved(
        &self,
        host: &mut dyn mod_api::ServerHost,
        _event: &mut mod_api::WorldSavedEvent,
    ) {
        saved::save(host, write_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        XP.with_borrow_mut(XpStore::clear);
        LAST_SYNCED_XP.with_borrow_mut(std::collections::HashMap::clear);
        XP_DROPS.with_borrow_mut(Vec::clear);
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held_id = click.stack.item().id(&*host).map(str::to_owned);
        if held_id.as_deref() == Some("create_enchantment_industry:super_experience_nugget") {
            if let Some(player) = host.player(click.player) {
                // `ExperienceNuggetItem`: 3 points.
                if !held::use_one(host, player, click.hand) {
                    return Flow::Continue;
                }
                let _ = player.give_experience_points(host, 3);
                player.play_sound(
                    host,
                    "minecraft:entity.experience_orb.pickup",
                    SoundSource::Players,
                    0.8,
                    1.2,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        Flow::Continue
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
        if !block_id.starts_with("create_enchantment_industry:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1. Feeding liquid XP / XP nuggets into Experience Hatch, Lantern, Enchanter, Printer, Forger.
        if let Some(ref item_id) = held_id {
            if let Some(xp_val) = xp_value_of_item(item_id) {
                let added =
                    XP.with_borrow_mut(|s| s.deposit(&dim, click.pos, xp_val, MACHINE_XP_CAP_MB));
                // Only what fits whole is taken: no part of an item is lost.
                if added > 0 && added < xp_val {
                    XP.with_borrow_mut(|s| s.withdraw(&dim, click.pos, added));
                    return Flow::Continue;
                }
                if added > 0 {
                    if !held::empty_one(host, player, click.hand, item_id) {
                        XP.with_borrow_mut(|s| s.withdraw(&dim, click.pos, added));
                        return Flow::Continue;
                    }
                    let total = XP.with_borrow(|s| s.amount(&dim, click.pos));
                    if block_id == "create_enchantment_industry:experience_lantern" {
                        let light_str = lantern_light_from_xp(total);
                        let next_state = {
                            let facts = host.block_states();
                            state.with(&facts, "light", light_str).ok()
                        };
                        if let Some(next_state) = next_state {
                            let _ = level.set_block(host, click.pos, next_state, flags);
                        }
                    }
                    level.play_sound(
                        host,
                        "minecraft:entity.experience_orb.pickup",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.7,
                        1.1,
                        None,
                    );
                    let _ = player.tell(
                        host,
                        Text::literal(format!("Stored +{added} mB Liquid XP (total: {total} mB)")),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 1b. Printer copies enchanted books / written books / name tags for 100 mB liquid XP.
        if block_id == "create_enchantment_industry:printer"
            && let Some(stack) = click.stack
            && matches!(
                held_id.as_deref(),
                Some(
                    "minecraft:enchanted_book"
                        | "minecraft:written_book"
                        | "minecraft:name_tag"
                )
            )
        {
            let cost = 100u32;
            let paid = XP.with_borrow_mut(|s| {
                if s.amount(&dim, click.pos) >= cost {
                    s.withdraw(&dim, click.pos, cost) == cost
                } else {
                    false
                }
            });
            if paid {
                let mut copy = stack.clone();
                let _ = copy.set_count(1);
                let _ = player.give_stack(host, copy);
                level.play_sound(
                    host,
                    "minecraft:block.enchantment_table.use",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.2,
                    None,
                );
                let _ = player.action_bar(host, Text::literal("Printer duplicated item (-100 mB XP)"));
            } else {
                let has = XP.with_borrow(|s| s.amount(&dim, click.pos));
                let _ = player.action_bar(
                    host,
                    Text::literal(format!("Printer needs {cost} mB XP (has {has} mB)")),
                );
            }
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 2. Bare-hand interaction on Experience Hatch withdraws XP; on Lantern cycles brightness.
        if held_id.is_none() {
            if block_id == "create_enchantment_industry:experience_hatch" {
                let taken = XP.with_borrow_mut(|s| s.withdraw(&dim, click.pos, 100));
                if taken > 0 {
                    let _ = player.give_experience_points(host, taken as i32);
                    level.play_sound(
                        host,
                        "minecraft:entity.experience_orb.pickup",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.7,
                        1.3,
                        None,
                    );
                    let _ = player.tell(
                        host,
                        Text::literal(format!("Withdrew {taken} mB Liquid Experience")),
                    );
                } else {
                    let _ = player.tell(host, Text::literal("Experience Hatch is empty"));
                }
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        if held_id.as_deref() == Some("create:wrench") {
            let next_state = {
                let facts = host.block_states();
                if sneaking {
                    if let Ok(Some(blaze)) = state.property(&facts, "blaze") {
                        state.with(&facts, "blaze", next_blaze_state(blaze)).ok()
                    } else {
                        None
                    }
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

struct CeiBookshelfPart;

#[mod_api::sunrise_part]
impl BlockPart for CeiBookshelfPart {
    fn enchant_power_bonus(&self, host: &dyn Host, event: &mut EnchantPowerBonusEvent) {
        if let Some(id) = event.state.block().id(host) {
            if let Some(power) = bookshelf_power(id) {
                event.power = power;
            }
        }
    }
}

fn write_state() -> mod_api::Compound {
    let tanks = XP.with_borrow(|s| {
        saved::list(s.iter().map(|((dim, pos), amount)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Amount", mod_api::Tag::Int(*amount as i32));
            c
        }))
    });
    mod_api::Compound::from([("Tanks".into(), tanks)])
}

fn read_state(data: &mod_api::Compound) {
    XP.with_borrow_mut(|s| {
        for c in saved::entries(data, "Tanks") {
            if let Some((dim, pos)) = saved::place(c) {
                s.deposit(&dim, pos, saved::int(c, "Amount").max(0) as u32, u32::MAX);
            }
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

fn read_xp_tank(nbt: &Compound) -> u32 {
    let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
        return 0;
    };
    let Some(Tag::Compound(first)) = list.first() else {
        return 0;
    };
    let is_xp = match first.get(&"Fluid".into()) {
        Some(Tag::String(s)) => {
            let id = s.to_string_lossy();
            id == XP_FLUID_ID || id.contains("experience")
        }
        _ => false,
    };
    if !is_xp {
        return 0;
    }
    match first.get(&"Amount".into()) {
        Some(Tag::Int(a)) if *a > 0 => (*a as u32).min(MACHINE_XP_CAP_MB),
        _ => 0,
    }
}
