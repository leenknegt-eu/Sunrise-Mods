//! Create: Enchantment Industry native mod for Sunrise, compatible with `create-sunrise`.

mod create_kinetics;
mod engine;
mod grindstone;
mod held;
mod placement;
mod printer;
mod saved;

use engine::{
    CEI_RECIPE_TYPES, XP_FLUID_BLOCKS, XpStore, bookshelf_power, cycle_axis, enchantments_patch,
    hatch_deposit_amount, is_xp_fluid_block, lantern_light_from_xp, merge_enchantments,
    next_blaze_state, printer_blank_cost, read_enchantments, rotate_horizontal, xp_value_of_item,
};
use mod_api::{
    self, BlockPart, BlockUpdateFlags, Compound, ENTITY_ITEMS, EnchantPowerBonusEvent, FLUIDS,
    Flow, Hand, Hooks, Host, HostBlockStates, HostSide, HostTransaction, Identifier,
    InteractionResult, ItemStack, LevelRef, LevelTickPostEvent, ModFluidTanks, PlayerRef,
    Registrar, RegistrationContext, ReloadContext, ResourceHandler, RightClickBlockEvent,
    RightClickItemEvent, ServerHost, ServerStoppedEvent, SoundSource, Tag, TagsUpdateCause,
    TagsUpdatedEvent, Text, resource_util,
};
use std::cell::RefCell;

pub(crate) const MACHINE_XP_CAP_MB: u32 = 8000;
const XP_FLUID_ID: &str = "create_enchantment_industry:experience";

thread_local! {
    pub(crate) static XP: RefCell<XpStore> = RefCell::new(XpStore::default());
    /// Dropped XP nuggets from broken machines `(dim, pos, nugget_count)`.
    static XP_DROPS: RefCell<Vec<(String, [i32; 3], u32)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct EnchantmentIndustry;

#[mod_api::sunrise_mod]
impl Hooks for EnchantmentIndustry {
    /// A block gone takes its state with it; a newly placed XP block registers for fluid sync.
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
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if old.is_some_and(|b| b.starts_with("create_enchantment_industry:")) {
            let lost_xp = XP.with_borrow_mut(|s| {
                let amt = s.amount(dim, pos);
                s.remove(dim, pos);
                amt
            });
            let nuggets = lost_xp / 3;
            if nuggets > 0 {
                XP_DROPS.with_borrow_mut(|d| d.push((dim.to_owned(), pos, nuggets)));
            }
        }
        if let Some(nb) = new
            && (is_xp_fluid_block(nb) || nb == grindstone::BLOCK)
        {
            XP.with_borrow_mut(|store| {
                store.track(dim, pos);
            });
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
        let tracked = XP.with_borrow(|s| s.tracked_in(&dim));
        for pos in tracked {
            let Some(be) = host.block_entity(event.level, pos) else {
                continue;
            };
            let Some(data) = be.data(&*host) else {
                continue;
            };
            let Some(local_mb) = read_xp_tank(&data) else {
                continue;
            };
            let store_mb =
                XP.with_borrow_mut(|s| s.sync_tank(&dim, pos, local_mb, MACHINE_XP_CAP_MB));
            if store_mb != local_mb {
                let mut t = Compound::new();
                t.insert(
                    "Fluid".into(),
                    Tag::String(
                        if store_mb > 0 {
                            XP_FLUID_ID
                        } else {
                            "minecraft:empty"
                        }
                        .into(),
                    ),
                );
                t.insert("Amount".into(), Tag::Int(store_mb as i32));
                if be.merge_data(
                    host,
                    Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(t)]))]),
                ) != Ok(true)
                {
                    XP.with_borrow_mut(|store| store.track(&dim, pos).synced = Some(local_mb));
                    continue;
                }
            }
            if let Some(state) = event.level.block_state(&*host, pos) {
                let bid = state.block().id(&*host).map(str::to_owned);
                if bid.as_deref() == Some("create_enchantment_industry:experience_lantern") {
                    let want = lantern_light_from_xp(store_mb);
                    let next_state = {
                        let facts = host.block_states();
                        if state.property(&facts, "light").ok().flatten() != Some(want) {
                            state.with(&facts, "light", want).ok()
                        } else {
                            None
                        }
                    };
                    if let Some(ns) = next_state {
                        let _ = event.level.set_block(
                            host,
                            pos,
                            ns,
                            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                        );
                    }
                } else if bid.as_deref() == Some("create_enchantment_industry:grindstone_drain")
                    && store_mb > 0
                {
                    let below = [pos[0], pos[1] - 1, pos[2]];
                    if let (Some(src), Some(dst)) = (
                        event
                            .level
                            .capability(host, &FLUIDS, pos, Some(mod_api::Direction::Down)),
                        event
                            .level
                            .capability(host, &FLUIDS, below, Some(mod_api::Direction::Up)),
                    ) {
                        let _ = resource_util::move_resources(host, &src, &dst, |_| true, 100, None);
                    }
                }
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
        let xp_be = r
            .block_entity_type("xp_fluid_machine")
            .blocks(&XP_FLUID_BLOCKS)
            .build();
        #[cfg(not(test))]
        {
            use create::api::kinetics::{KineticPart, register_part};
            let _ = register_part(
                r,
                "create_enchantment_industry:grindstone_drain",
                &xp_be,
                |q| {
                    let facing = q
                        .property("facing")
                        .and_then(create_kinetics::parse_direction)
                        .unwrap_or(mod_api::Direction::North);
                    Some(KineticPart::half(facing).with_impact(4.0))
                },
            );
        }
        if let Err(e) = r.block_entity_part(&xp_be, GrindstoneDrainDraw) {
            log::error!("the grindstone drain's draw was refused: {e:?}");
        }
        #[cfg(not(test))]
        printer::register();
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
        XP_DROPS.with_borrow_mut(Vec::clear);
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held_id = click.stack.item().id(&*host).map(str::to_owned);
        let pts = match held_id.as_deref() {
            Some("create_enchantment_industry:super_experience_nugget") => Some(3),
            Some("create_enchantment_industry:experience_cake") => Some(300),
            Some("create_enchantment_industry:experience_cake_slice") => Some(75),
            _ => None,
        };
        if let Some(pts) = pts
            && let Some(player) = host.player(click.player)
        {
            if !held::use_one(host, player, click.hand) {
                return Flow::Continue;
            }
            let _ = player.give_experience_points(host, pts);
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

        // 0. Ender Woven Bag opens player's Ender Chest.
        if block_id == "create_enchantment_industry:ender_woven_bag"
            && held_id.as_deref() != Some("create:wrench")
        {
            let _ = player.open_ender_chest(
                host,
                Text::translate("create_enchantment_industry.sunrise.ender_woven_bag.title", vec![]),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1. Feeding liquid XP / XP nuggets ONLY into valid XP-holding machines (never bookshelves!).
        if is_xp_fluid_block(&block_id)
            && let Some(ref item_id) = held_id
            && let Some(xp_val) = xp_value_of_item(item_id)
        {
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
                sync_lantern_light(host, level, click.pos, &block_id, state, total, flags);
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
                    Text::translate(
                        "create_enchantment_industry.sunrise.xp.stored",
                        vec![Text::literal(added.to_string()), Text::literal(total.to_string())],
                    ),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 1b. Printer copies enchanted books / written books / name tags (MUST consume a blank book/nametag + 100 mB XP).
        if block_id == "create_enchantment_industry:printer"
            && let Some(stack) = click.stack
            && let Some(ref item_id) = held_id
            && let Some(blank_id) = printer_blank_cost(item_id)
        {
            // The template the belt or depot below prints from, as the filter slot keeps it.
            printer::set_template(host, level, click.pos, stack);
            let cost = 100u32;
            let has_xp = XP.with_borrow(|s| s.amount(&dim, click.pos));
            if has_xp < cost {
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        "create_enchantment_industry.sunrise.printer.need_xp",
                        vec![Text::literal(cost.to_string()), Text::literal(has_xp.to_string())],
                    ),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if !consume_blank_for_printer(host, player, blank_id, item_id == "minecraft:name_tag") {
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        "create_enchantment_industry.sunrise.printer.missing_blank",
                        vec![Text::literal(blank_id.to_owned())],
                    ),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            let paid = XP.with_borrow_mut(|s| s.withdraw(&dim, click.pos, cost) == cost);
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
                let _ = player.action_bar(
                    host,
                    Text::translate("create_enchantment_industry.sunrise.printer.copied", vec![]),
                );
            }
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1c. Blaze Cake fueling on Blaze Enchanter / Forger / Composer (`seething`).
        if matches!(
            block_id.as_str(),
            "create_enchantment_industry:blaze_enchanter"
                | "create_enchantment_industry:classic_blaze_enchanter"
                | "create_enchantment_industry:blaze_forger"
                | "create_enchantment_industry:blaze_composer"
        ) && held_id.as_deref() == Some("create:blaze_cake")
            && held::use_one(host, player, click.hand)
        {
            let next_state = {
                let facts = host.block_states();
                state.with(&facts, "blaze", "seething").ok()
            };
            if let Some(ns) = next_state {
                let _ = level.set_block(host, click.pos, ns, flags);
            }
            level.play_sound(
                host,
                "minecraft:entity.blaze.ambient",
                center(click.pos),
                SoundSource::Blocks,
                0.8,
                1.0,
                None,
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1d. Blaze Enchanter / Classic Blaze Enchanter: enchant held book/gear using stored XP.
        if matches!(
            block_id.as_str(),
            "create_enchantment_industry:blaze_enchanter"
                | "create_enchantment_industry:classic_blaze_enchanter"
        ) && let Some(stack) = click.stack
            && let Some(ref item_id) = held_id
            && item_id != "create:wrench"
            && try_blaze_enchant(host, level, &dim, click.pos, player, click.hand, stack, item_id, state)
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1e. Blaze Forger: merge offhand enchanted book/item onto mainhand item using stored XP.
        if block_id == "create_enchantment_industry:blaze_forger"
            && let Some(stack) = click.stack
            && held_id.as_deref() != Some("create:wrench")
            && try_blaze_forge(host, level, &dim, click.pos, player, click.hand, stack, state)
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1f. Blaze Composer: upgrade enchanting_template -> super_enchanting_template when seething.
        if block_id == "create_enchantment_industry:blaze_composer"
            && held_id.as_deref() == Some("create_enchantment_industry:enchanting_template")
        {
            let seething = {
                let facts = host.block_states();
                state.property(&facts, "blaze").ok().flatten() == Some("seething")
            };
            let cost = 500u32;
            let has = XP.with_borrow(|s| s.amount(&dim, click.pos));
            if seething && has >= cost && held::use_one(host, player, click.hand) {
                XP.with_borrow_mut(|s| s.withdraw(&dim, click.pos, cost));
                if let Some(st) = held::stack(&*host, "create_enchantment_industry:super_enchanting_template", 1) {
                    let _ = player.give_stack(host, st);
                }
                level.play_sound(
                    host,
                    "minecraft:block.enchantment_table.use",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.8,
                    1.3,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 1g. Infuser: infuse glass bottle / nugget / ingot with stored XP.
        if block_id == "create_enchantment_industry:infuser"
            && let Some(ref item_id) = held_id
            && try_infuse_item(host, level, &dim, click.pos, player, click.hand, item_id)
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1h. Grindstone Drain: right-click enchanted item to strip enchantments into liquid XP.
        if block_id == "create_enchantment_industry:grindstone_drain"
            && let Some(stack) = click.stack
            && held_id.as_deref() != Some("create:wrench")
        {
            let xp = grindstone::enchantment_xp_value(&stack);
            if xp > 0
                && let Some(clean) = grindstone::strip_enchantments(&*host, &stack)
                && held::use_one(host, player, click.hand)
            {
                XP.with_borrow_mut(|s| s.deposit(&dim, click.pos, xp, MACHINE_XP_CAP_MB));
                let _ = player.give_stack(host, clean);
                level.play_sound(
                    host,
                    "minecraft:block.grindstone.use",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.8,
                    1.0,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 2. Experience Hatch: sneak + bare hand deposits player XP; bare hand withdraws XP.
        if held_id.is_none() && block_id == "create_enchantment_industry:experience_hatch" {
            if sneaking {
                let total_xp = player.experience(&*host).map_or(0, |e| e.total);
                let hatch_cur = XP.with_borrow(|s| s.amount(&dim, click.pos));
                let give = hatch_deposit_amount(total_xp, hatch_cur, MACHINE_XP_CAP_MB);
                if give > 0 && player.give_experience_points(host, -(give as i32)) {
                    XP.with_borrow_mut(|s| s.deposit(&dim, click.pos, give, MACHINE_XP_CAP_MB));
                    level.play_sound(
                        host,
                        "minecraft:entity.experience_orb.pickup",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.7,
                        0.9,
                        None,
                    );
                    let _ = player.tell(
                        host,
                        Text::translate(
                            "create_enchantment_industry.sunrise.hatch.deposited",
                            vec![Text::literal(give.to_string())],
                        ),
                    );
                } else {
                    let _ = player.tell(
                        host,
                        Text::translate("create_enchantment_industry.sunrise.hatch.cannot_deposit", vec![]),
                    );
                }
            } else {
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
                        Text::translate(
                            "create_enchantment_industry.sunrise.hatch.withdrew",
                            vec![Text::literal(taken.to_string())],
                        ),
                    );
                } else {
                    let _ = player.tell(
                        host,
                        Text::translate("create_enchantment_industry.sunrise.hatch.empty", vec![]),
                    );
                }
            }
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 3. Wrench rotation (including `mechanical_grindstone` axis rotation!).
        if held_id.as_deref() == Some("create:wrench") {
            let next_state = {
                let facts = host.block_states();
                if sneaking {
                    if let Ok(Some(blaze)) = state.property(&facts, "blaze") {
                        state.with(&facts, "blaze", next_blaze_state(blaze)).ok()
                    } else {
                        None
                    }
                } else if let Ok(Some(axis)) = state.property(&facts, "axis") {
                    if matches!(axis, "x" | "y" | "z") {
                        state.with(&facts, "axis", cycle_axis(axis)).ok()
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
                let _ = create_kinetics::refresh(host, level, click.pos);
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

fn sync_lantern_light(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    block_id: &str,
    state: mod_api::BlockState,
    total_xp: u32,
    flags: BlockUpdateFlags,
) {
    if block_id == "create_enchantment_industry:experience_lantern" {
        let light_str = lantern_light_from_xp(total_xp);
        let next_state = {
            let facts = host.block_states();
            state.with(&facts, "light", light_str).ok()
        };
        if let Some(ns) = next_state {
            let _ = level.set_block(host, pos, ns, flags);
        }
    }
}

fn consume_blank_for_printer(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    blank_id: &str,
    require_unnamed: bool,
) -> bool {
    if player.is_creative(&*host) == Some(true) {
        return true;
    }
    let Some(target_key) = Identifier::parse(blank_id)
        .ok()
        .and_then(|id| host.item_key(&id))
    else {
        return false;
    };
    let Some(inv) = player.entity().capability(host, &ENTITY_ITEMS, ()) else {
        return false;
    };
    let size = inv.size(host);
    // Skip slot 0 / selected slot if possible by preferring offhand or non-named items.
    for slot in 0..size {
        if let Some(res) = inv.resource(host, slot)
            && inv.amount(host, slot) > 0
            && res.item() == target_key
        {
            if require_unnamed
                && let Some(st) = res.to_stack(1)
                && st
                    .components()
                    .is_some_and(|c| c.as_nbt().contains_key(&"minecraft:custom_name".into()))
            {
                continue;
            }
            let ok = host
                .transaction(|host, tx| inv.extract_at(host, tx, slot, &res, 1))
                .is_ok_and(|taken| taken == 1);
            if ok {
                return true;
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn try_blaze_enchant(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
    item_id: &str,
    state: mod_api::BlockState,
) -> bool {
    let seething = {
        let facts = host.block_states();
        state.property(&facts, "blaze").ok().flatten() == Some("seething")
    };
    let cost = if seething { 300 } else { 100 };
    if XP.with_borrow(|s| s.amount(dim, pos)) < cost {
        return false;
    }
    let is_book = item_id == "minecraft:book";
    let existing = read_enchantments(stack);
    if !existing.is_empty() {
        return false;
    }
    let all_ench = host.enchantments();
    let mut picked: Vec<(String, i32)> = Vec::new();
    for info in &all_ench {
        if info.curse {
            continue;
        }
        if !is_book && !host.enchantment_supports(&info.id, stack.item()) {
            continue;
        }
        if picked
            .iter()
            .all(|(eid, _)| host.enchantments_compatible(eid, &info.id))
        {
            let lvl = if seething {
                (info.max_level as i32).min(5)
            } else {
                ((info.max_level + 1) / 2).max(1) as i32
            };
            picked.push((info.id.clone(), lvl));
            if picked.len() >= if seething { 2 } else { 1 } {
                break;
            }
        }
    }
    if picked.is_empty() {
        return false;
    }
    if !held::use_one(host, player, hand) {
        return false;
    }
    XP.with_borrow_mut(|s| s.withdraw(dim, pos, cost));
    let out_stack = if is_book {
        let Some(eb_key) = Identifier::parse("minecraft:enchanted_book")
            .ok()
            .and_then(|id| host.item_key(&id))
        else {
            return false;
        };
        let Some(mut eb) = ItemStack::new(eb_key, 1) else {
            return false;
        };
        let _ = eb.apply_components(&enchantments_patch("minecraft:stored_enchantments", &picked));
        eb
    } else {
        let mut out = stack.clone();
        let _ = out.set_count(1);
        let _ = out.apply_components(&enchantments_patch("minecraft:enchantments", &picked));
        out
    };
    let _ = player.give_stack(host, out_stack);
    level.play_sound(
        host,
        "minecraft:block.enchantment_table.use",
        center(pos),
        SoundSource::Blocks,
        0.8,
        1.1,
        None,
    );
    true
}

#[allow(clippy::too_many_arguments)]
fn try_blaze_forge(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
    state: mod_api::BlockState,
) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(Some(off_stack)) = living.with_hand_item(&*host, Hand::Off, |s| s.project()) else {
        return false;
    };
    let sac = read_enchantments(&off_stack);
    if sac.is_empty() {
        return false;
    }
    let seething = {
        let facts = host.block_states();
        state.property(&facts, "blaze").ok().flatten() == Some("seething")
    };
    let cost = 150u32;
    if XP.with_borrow(|s| s.amount(dim, pos)) < cost {
        return false;
    }
    let all_ench = host.enchantments();
    let mut base = read_enchantments(stack);
    let is_book = stack.item().id(&*host) == Some("minecraft:enchanted_book");
    let target_item = stack.item();
    let filtered_sac: Vec<(String, i32)> = sac
        .into_iter()
        .filter(|(id, _)| is_book || host.enchantment_supports(id, target_item))
        .collect();
    let changed = merge_enchantments(
        &mut base,
        &filtered_sac,
        seething,
        |id| all_ench.iter().find(|e| e.id == id).map_or(1, |e| e.max_level),
        |a, b| host.enchantments_compatible(a, b),
    );
    if !changed {
        return false;
    }
    if !held::use_one(host, player, hand) || !held::use_one(host, player, Hand::Off) {
        return false;
    }
    XP.with_borrow_mut(|s| s.withdraw(dim, pos, cost));
    let mut out = stack.clone();
    let _ = out.set_count(1);
    let comp_key = if is_book {
        "minecraft:stored_enchantments"
    } else {
        "minecraft:enchantments"
    };
    let _ = out.apply_components(&enchantments_patch(comp_key, &base));
    let _ = player.give_stack(host, out);
    level.play_sound(
        host,
        "minecraft:block.anvil.use",
        center(pos),
        SoundSource::Blocks,
        0.8,
        1.1,
        None,
    );
    true
}

fn try_infuse_item(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    player: PlayerRef,
    hand: Hand,
    item_id: &str,
) -> bool {
    let (cost, result_id): (u32, &str) = match item_id {
        "minecraft:glass_bottle" => (10, "minecraft:experience_bottle"),
        "minecraft:gold_nugget" => (3, "create_enchantment_industry:super_experience_nugget"),
        "minecraft:gold_block" => (27, "create_enchantment_industry:super_experience_block"),
        _ => return false,
    };
    let has = XP.with_borrow(|s| s.amount(dim, pos));
    if has < cost {
        return false;
    }
    let Some(res_stack) = held::stack(&*host, result_id, 1) else {
        return false;
    };
    if !held::use_one(host, player, hand) {
        return false;
    }
    XP.with_borrow_mut(|s| s.withdraw(dim, pos, cost));
    let _ = player.give_stack(host, res_stack);
    level.play_sound(
        host,
        "minecraft:entity.experience_orb.pickup",
        center(pos),
        SoundSource::Blocks,
        0.7,
        1.2,
        None,
    );
    true
}

struct CeiBookshelfPart;

#[mod_api::sunrise_part]
impl BlockPart for CeiBookshelfPart {
    fn enchant_power_bonus(&self, host: &dyn Host, event: &mut EnchantPowerBonusEvent) {
        if let Some(id) = event.state.block().id(host)
            && let Some(power) = bookshelf_power(id)
        {
            event.power = power;
        }
    }
}

fn write_state() -> mod_api::Compound {
    let tanks = XP.with_borrow(|s| {
        saved::list(s.iter().map(|((dim, pos), tank)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Amount", Tag::Int(tank.amount as i32));
            if let Some(synced) = tank.synced {
                saved::put(&mut c, "Synced", Tag::Int(synced as i32));
            }
            c
        }))
    });
    mod_api::Compound::from([("Tanks".into(), tanks)])
}

fn read_state(data: &mod_api::Compound) {
    XP.with_borrow_mut(|s| {
        s.clear();
        for c in saved::entries(data, "Tanks") {
            if let Some((dim, pos)) = saved::place(c) {
                let amount = saved::int(c, "Amount").max(0) as u32;
                let synced = match c.get(&"Synced".into()) {
                    Some(Tag::Int(value)) => Some((*value).max(0) as u32),
                    _ => None,
                };
                s.load(&dim, pos, amount, synced, MACHINE_XP_CAP_MB);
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

fn read_xp_tank(nbt: &Compound) -> Option<u32> {
    let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
        return Some(0);
    };
    let Some(Tag::Compound(first)) = list.first() else {
        return Some(0);
    };
    let amount = match first.get(&"Amount".into()) {
        Some(Tag::Int(amount)) if *amount > 0 => (*amount as u32).min(MACHINE_XP_CAP_MB),
        _ => return Some(0),
    };
    let is_xp = match first.get(&"Fluid".into()) {
        Some(Tag::String(s)) => {
            let id = s.to_string_lossy();
            id == XP_FLUID_ID || id.contains("experience")
        }
        _ => false,
    };
    is_xp.then_some(amount)
}

fn attach_xp_tank(event: &mut mod_api::BlockEntityOnLoadEvent<'_>) {
    let mod_api::BlockEntitySideScope::Server(scope) = &mut event.subject else {
        return;
    };
    let Some((level, pos, local)) =
        scope.with_view(|view| (view.level(), view.position(), read_xp_tank(view.nbt())))
    else {
        return;
    };
    if let Some(dim) = level.dimension().id(&*scope.host()) {
        XP.with_borrow_mut(|store| store.attach(dim, pos, local.unwrap_or(0)));
    }
}

/// `GrindstoneDrainRenderer`: the mechanical grindstone's model on the drain's axis, turning.
struct GrindstoneDrainDraw;

#[mod_api::sunrise_part]
impl mod_api::BlockPart for GrindstoneDrainDraw {}

#[mod_api::sunrise_part]
impl mod_api::BlockEntityPart for GrindstoneDrainDraw {
    fn block_entity_on_load(&self, event: &mut mod_api::BlockEntityOnLoadEvent<'_>) {
        attach_xp_tank(event);
    }

    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        if event.block != "create_enchantment_industry:grindstone_drain" {
            return;
        }
        let facing =
            create_kinetics::state_facing(host, event.state).unwrap_or(mod_api::Direction::North);
        let axis = create_kinetics::TurnAxis::of(facing);
        let state = format!(
            "create_enchantment_industry:mechanical_grindstone[axis={}]",
            axis.name()
        );
        let rpm = create_kinetics::client_rpm(host, event.pos);
        let draw = &mut *event.draw;
        if create_kinetics::draw_state_turning(host, draw, event.pos, &state, axis, false, rpm) {
            create_kinetics::keep_unless_flashing(draw, event.pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_non_xp_fluid_is_not_an_empty_tank() {
        let water = Compound::from([
            ("Fluid".into(), Tag::String("minecraft:water".into())),
            ("Amount".into(), Tag::Int(250)),
        ]);
        let data = Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(water)]))]);
        assert_eq!(read_xp_tank(&data), None);
        assert_eq!(read_xp_tank(&Compound::new()), Some(0));
    }

    #[test]
    fn empty_tanks_survive_reload_and_missing_tanks_are_discovered() {
        let dim = "minecraft:overworld";
        let printer = [0, 64, 0];
        let omitted = [1, 64, 0];
        XP.with_borrow_mut(|store| {
            store.track(dim, printer);
            store.sync_tank(dim, printer, 0, MACHINE_XP_CAP_MB);
        });
        read_state(&write_state());
        XP.with_borrow_mut(|store| {
            assert_eq!(store.tracked_in(dim), vec![printer]);
            assert_eq!(store.sync_tank(dim, printer, 250, MACHINE_XP_CAP_MB), 250);
            store.attach(dim, omitted, 150);
            assert!(store.tracked_in(dim).contains(&omitted));
            assert_eq!(store.sync_tank(dim, omitted, 150, MACHINE_XP_CAP_MB), 150);
            store.clear();
        });
    }

    #[test]
    fn legacy_store_wins_until_attachment_then_pipe_deltas_apply() {
        let dim = "minecraft:overworld";
        let deposit = [0, 64, 0];
        let spent = [1, 64, 0];
        let tanks = [(deposit, 1000), (spent, 400)]
            .into_iter()
            .map(|(pos, amount)| {
                let mut entry = saved::at(dim, pos);
                saved::put(&mut entry, "Amount", Tag::Int(amount));
                entry
            });
        read_state(&Compound::from([("Tanks".into(), saved::list(tanks))]));
        read_state(&write_state());
        XP.with_borrow_mut(|store| {
            store.attach(dim, deposit, 0);
            store.attach(dim, spent, 700);
        });
        read_state(&write_state());
        XP.with_borrow_mut(|store| {
            assert_eq!(store.sync_tank(dim, deposit, 0, MACHINE_XP_CAP_MB), 1000);
            assert_eq!(store.sync_tank(dim, spent, 700, MACHINE_XP_CAP_MB), 400);
            store.load(dim, deposit, 1000, None, MACHINE_XP_CAP_MB);
            store.attach(dim, deposit, 0);
            assert_eq!(store.sync_tank(dim, deposit, 250, MACHINE_XP_CAP_MB), 1250);
            store.clear();
        });
    }

    #[test]
    fn saved_state_roundtrip_and_legacy_reload_preserve_xp() {
        let dim = "minecraft:overworld";
        let enchanter = [-1, 200, 0];
        let forger = [1, 200, 0];

        // Legacy save (no `Synced` key) + reloaded block entity tanks must not double on first tick.
        let mut e = saved::at(dim, enchanter);
        saved::put(&mut e, "Amount", Tag::Int(700));
        let mut f = saved::at(dim, forger);
        saved::put(&mut f, "Amount", Tag::Int(850));
        let legacy = Compound::from([("Tanks".into(), saved::list([e, f].into_iter()))]);

        read_state(&legacy);
        XP.with_borrow_mut(|s| {
            assert_eq!(s.sync_tank(dim, enchanter, 700, MACHINE_XP_CAP_MB), 700);
            assert_eq!(s.sync_tank(dim, forger, 850, MACHINE_XP_CAP_MB), 850);
        });

        // Saving and reloading repeatedly keeps the exact amounts.
        for _ in 0..2 {
            let saved = write_state();
            XP.with_borrow_mut(XpStore::clear);
            read_state(&saved);
            XP.with_borrow_mut(|s| {
                assert_eq!(s.sync_tank(dim, enchanter, 700, MACHINE_XP_CAP_MB), 700);
                assert_eq!(s.sync_tank(dim, forger, 850, MACHINE_XP_CAP_MB), 850);
            });
        }

        // Saving after a store deposit before the tick sync runs preserves the deposit on reload.
        XP.with_borrow_mut(|s| {
            s.deposit(dim, enchanter, 1000, MACHINE_XP_CAP_MB);
        });
        let mid_tick = write_state();
        XP.with_borrow_mut(XpStore::clear);
        read_state(&mid_tick);
        XP.with_borrow_mut(|s| {
            assert_eq!(s.sync_tank(dim, enchanter, 700, MACHINE_XP_CAP_MB), 1700);
            assert_eq!(s.sync_tank(dim, forger, 850, MACHINE_XP_CAP_MB), 850);
            s.clear();
        });
    }
}
