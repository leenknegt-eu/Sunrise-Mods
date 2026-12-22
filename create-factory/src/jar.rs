//! The jar blocks and their items: dyeing, fluid holding, drops and drawing.
//!
//! Upstream's `JarBlock` is a `BaseEntityBlock` with a 4,000 mB tank in its
//! block entity (`JarBlockEntity`), a `JarItem` that carries the tank in item
//! data, and a `JarItemFluidHandler` exposing it as `Capabilities.Fluid.ITEM`.
//! Sunrise provides the same pieces: a declared block entity with
//! `Registrar::block_fluids`, block/item Parts, and an `ITEM_FLUIDS` provider.

use crate::tank::{BLOCK_TANKS, CAPACITY, ITEM_TANK, TRANSFER, Tank};
use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityUpdateTagEvent,
    BlockPart, BlockUpdateFlags,
    ClientHost, Component, Compound, ContentsChangedEvent, Direction, FLUIDS, FluidBoxOptions,
    FluidResource, FluidStack, Hand, HostBlockStates, HostSide, HostTransaction, ITEM_FLUIDS,
    InteractionResult, ItemPart, ItemPlace, ItemStack, ItemStackView, JavaString, LevelRef,
    LightEmissionEvent, Overanswered, ParticleKey, ParticleOptions, PlayerRef, Registrar,
    ServerHost, SetPlacedByEvent, SoundSource, Tag, Text, TooltipEvent, TransactionContext,
    TransactionError, UseItemOnEvent,
};

/// The dyes and jar colours, in the order upstream registers them.
pub const JAR_COLORS: [&str; 16] = [
    "white",
    "red",
    "orange",
    "yellow",
    "lime",
    "green",
    "cyan",
    "light_blue",
    "blue",
    "purple",
    "magenta",
    "pink",
    "brown",
    "gray",
    "light_gray",
    "black",
];

/// The fluid that makes a jar glow (upstream `CFFluids.GLOW_BERRIES_JAM`).
pub const GLOW_BERRIES_JAM: &str = "create_factory:glow_berries_jam";

/// The jar colour a block id names, `create_factory:red_jar` or a bare `red_jar`.
pub fn jar_color(block_id: &str) -> Option<&'static str> {
    let path = block_id.strip_prefix("create_factory:").unwrap_or(block_id);
    let color = path.strip_suffix("_jar")?;
    JAR_COLORS.iter().copied().find(|known| *known == color)
}

/// The jar colour a dye item id names, `minecraft:red_dye` or a bare `red_dye`.
pub fn dye_color(item_id: &str) -> Option<&'static str> {
    let path = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    let color = path.strip_suffix("_dye")?;
    JAR_COLORS.iter().copied().find(|known| *known == color)
}

/// A jar's item id, `create_factory:red_jar`.
pub fn jar_item(color: &str) -> String {
    format!("create_factory:{color}_jar")
}

/// The tank a jar item stack carries in `minecraft:custom_data` under `Tank`.
fn tank_of_stack(stack: &ItemStack) -> Tank {
    stack
        .get(&CustomData)
        .map(|data| Tank::read(&data, ITEM_TANK))
        .unwrap_or_default()
}

/// The tank a block entity holds, read from its saved `fluids` list.
fn tank_of_block_entity(compound: &Compound) -> Tank {
    Tank::read_block(compound)
}

/// `minecraft:custom_data` as a whole compound, so a write keeps other entries.
#[derive(Clone, Copy)]
struct CustomData;

impl Component for CustomData {
    type Value = Compound;
    fn id(&self) -> &str {
        "minecraft:custom_data"
    }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(compound) => Some(compound.clone()),
            _ => None,
        }
    }
    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

/// Takes one item out of the player's hand, creative's infinite materials included.
fn shrink_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
    let place = ItemPlace::PlayerHand {
        player: player.uuid(),
        hand,
    };
    let Some(resource) = place.resource(host) else {
        return;
    };
    let _ = host.transaction(|host, tx| place.extract(host, tx, &resource, 1));
}

/// The jar's block behaviour.
pub struct JarPart {
    /// `minecraft:wax_on`, drawn above a jar holding glow berries jam.
    pub wax_on: ParticleKey,
}

impl JarPart {
    /// Upstream's `useItemOn` on the server: dye, jar item, bucket and other fluid
    /// containers, then the generic fluid handler interaction.
    fn use_on_server(
        &self,
        host: &mut dyn ServerHost,
        event: &UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        let held_id = click
            .stack
            .and_then(|stack| stack.item().id(&*host).map(str::to_owned));

        // 1. A dye turns the jar into that colour's jar, keeping its contents
        //    (upstream saves the block entity into the new block by hand).
        if let Some(color) = held_id.as_deref().and_then(dye_color)
            && let Some(key) = host.block_key(&jar_item(color))
            && let Some(state) = host
                .block_states()
                .states_of(key)
                .and_then(|states| states.iter().next())
        {
            let tank = host
                .block_entity(level, click.pos)
                .and_then(|entity| entity.data(&*host))
                .map(|data| tank_of_block_entity(&data))
                .unwrap_or_default();
            let replaced = level.set_block(
                host,
                click.pos,
                state,
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
            );
            if matches!(replaced, Ok(true)) {
                if !tank.is_empty() {
                    if let Some(entity) = host.block_entity(level, click.pos) {
                        let mut data = Compound::new();
                        tank.write_block(&mut data);
                        let _ = entity.merge_data(host, data);
                    }
                    sync_jar(host, level, click.pos);
                }
                if player.is_creative(&*host) != Some(true) {
                    shrink_one(host, player, click.hand);
                }
                return Some(InteractionResult::SuccessServer);
            }
        }

        // 2. Sneak-wrenching takes the jar, contents and all, as upstream's
        //    IWrenchable.onSneakWrenched does.
        if held_id.as_deref().is_some_and(is_wrench) {
            if player.entity().is_shift_key_down(&*host) == Some(true)
                && let Some(item) = host.block_item(event.state.block())
            {
                let tank = host
                    .block_entity(level, click.pos)
                    .and_then(|entity| entity.data(&*host))
                    .map(|data| tank_of_block_entity(&data))
                    .unwrap_or_default();
                let mut stack = ItemStack::of(item);
                if !tank.is_empty() {
                    set_stack_tank(&mut stack, &tank);
                }
                match player.give_stack(host, stack) {
                    Ok(Some(overflow)) => {
                        let _ = level.pop_resource(host, click.pos, overflow);
                    }
                    _ => {}
                }
                let _ = level.remove_block(host, click.pos, false);
                let pitch = level
                    .with_random(host, |random| random.next_float())
                    .unwrap_or(0.5)
                    * 0.5
                    + 0.5;
                let center = [
                    f64::from(click.pos[0]) + 0.5,
                    f64::from(click.pos[1]) + 0.5,
                    f64::from(click.pos[2]) + 0.5,
                ];
                let _ = level.play_sound(
                    host,
                    "create:wrench_remove",
                    center,
                    SoundSource::Blocks,
                    0.25,
                    0.75 * pitch,
                    None,
                );
                let _ = level.play_sound(
                    host,
                    "create:wrench_remove_compounded_1",
                    center,
                    SoundSource::Blocks,
                    0.25,
                    0.75 * pitch,
                    None,
                );
                return Some(InteractionResult::SuccessServer);
            }
            return Some(InteractionResult::SuccessServer);
        }

        // 3. A jar item carries fluid between the held stack and the block.
        if held_id.as_deref().and_then(jar_color).is_some() {
            let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
            transfer(host, player, level, click.pos, click.hand, sneaking);
            return Some(InteractionResult::SuccessServer);
        }

        // 4. Filling the held item from the jar, then emptying it into the jar, by Create's
        //    recipes. Upstream leaves buckets to the fluid handler interaction below.
        if let Some(stack) = click.stack
            && let Some(id) = held_id.as_deref()
            && !is_bucket(id)
            && exchange_held(host, player, level, click.pos, click.hand, stack, id)
        {
            return Some(InteractionResult::SuccessServer);
        }

        // 5. Buckets and other fluid-container items, as NeoForge's
        //    FluidUtil.interactWithFluidHandler.
        if click.stack.is_some() {
            let side = Direction::ALL
                .into_iter()
                .find(|direction| direction.normal() == click.hit.face);
            if mod_api::fluid_util::interact_with_fluid_handler(
                host, player, click.hand, level, click.pos, side,
            ) {
                level.check_light(host, click.pos);
                sync_jar(host, level, click.pos);
            }
        }
        Some(InteractionResult::SuccessServer)
    }
}

/// Whether an item is a wrench: Create's, or another mod's registered as one.
fn is_wrench(item: &str) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench(item);
    #[cfg(test)]
    return item == "create:wrench";
}

/// An empty or filled bucket (`BucketItem`).
fn is_bucket(item: &str) -> bool {
    item == "minecraft:bucket" || (item.ends_with("_bucket") && item != "minecraft:milk_bucket")
}

/// Upstream's `tryFillHeldItem` and `tryEmptyHeldItem`: whether one of the held item was
/// exchanged with the jar's tank.
fn exchange_held(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    hand: Hand,
    held: &ItemStack,
    id: &str,
) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let tank = entity
        .data(&*host)
        .map(|data| tank_of_block_entity(&data))
        .unwrap_or_default();
    let book = crate::fill::book();
    let (exchange, filled) = {
        let stack_of = |id: &str| {
            let id = mod_api::Identifier::parse(id).ok()?;
            Some(ItemStack::of(host.item_key(&id)?))
        };
        match book.fill_held(id, &tank, &stack_of) {
            Some(filled) => (filled, true),
            None => {
                let water = crate::fill::is_water_bottle(id, held);
                match book.empty_held(id, water, &tank, &stack_of) {
                    Some(emptied) => (emptied, false),
                    None => return false,
                }
            }
        }
    };
    let mut data = Compound::new();
    exchange.tank.write_block(&mut data);
    if entity.merge_data(host, data).is_err() {
        return false;
    }
    level.check_light(host, pos);
    sync_jar(host, level, pos);
    // Filling uses the item up in creative too; emptying leaves a creative player's alone.
    if filled || player.is_creative(&*host) != Some(true) {
        shrink_one(host, player, hand);
        if let Some(made) = exchange.made {
            // A filled item goes back in an emptied hand, what an emptied one leaves does not.
            let in_hand = filled.then_some(hand);
            give_to(host, player, level, pos, in_hand, made);
        }
    }
    let sound = if filled {
        "minecraft:item.bottle.fill"
    } else {
        "minecraft:item.bottle.empty"
    };
    let at = pos.map(|v| f64::from(v) + 0.5);
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, 1.0, None);
    true
}

/// Puts `stack` in `hand` when one is named and empty, else in the inventory, else at the jar.
fn give_to(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    hand: Option<Hand>,
    stack: ItemStack,
) {
    if let Some(hand) = hand
        && let Some(living) = host.living(player.entity())
    {
        let place = ItemPlace::PlayerHand {
            player: player.uuid(),
            hand,
        };
        if place.resource(host).is_none()
            && living.set_hand_item(host, hand, Some(stack.clone())) == Ok(true)
        {
            return;
        }
    }
    if let Ok(Some(overflow)) = player.give_stack(host, stack) {
        let _ = level.pop_resource(host, pos, overflow);
    }
}

/// Moves up to [`TRANSFER`] mB between the held jar and the block's tank.
/// `to_item` drains the block into the item; otherwise the item fills the block.
fn transfer(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    hand: Hand,
    to_item: bool,
) -> bool {
    let place = ItemPlace::PlayerHand {
        player: player.uuid(),
        hand,
    };
    let Some(item_handler) = place.capability(host, &ITEM_FLUIDS) else {
        return false;
    };
    let Some(block_handler) = level.capability(host, &FLUIDS, pos, None) else {
        return false;
    };
    let from: &dyn mod_api::ResourceHandler<FluidResource> = if to_item {
        &block_handler
    } else {
        &item_handler
    };
    let to: &dyn mod_api::ResourceHandler<FluidResource> = if to_item {
        &item_handler
    } else {
        &block_handler
    };
    let moved = host.transaction(|host, tx| {
        mod_api::resource_util::move_resources(host, from, to, |_| true, TRANSFER, Some(tx))
    });
    let moved = matches!(moved, Ok(moved) if moved > 0);
    if moved {
        level.check_light(host, pos);
        sync_jar(host, level, pos);
    }
    moved
}

/// Marks a jar's tank changed and sends it to clients (the update tag carries `fluids`).
fn sync_jar(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let _ = entity.set_changed(host);
    let _ = entity.sync(host);
}

#[mod_api::sunrise_part]
impl BlockPart for JarPart {
    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut mod_api::AnimateTickEvent<'_>) {
        // Upstream's JarBlock.animateTick: wax-on sparkles above glow berries jam.
        let glowing = host
            .block_entity(event.level, [event.pos.x, event.pos.y, event.pos.z])
            .and_then(|entity| entity.data(&*host))
            .is_some_and(|data| {
                tank_of_block_entity(&data).fluid.as_deref() == Some(GLOW_BERRIES_JAM)
            });
        if !glowing || event.random.next_float() >= 0.3 {
            return;
        }
        let at = [
            crate::glow::jitter(
                event.pos.x,
                event.random.next_double(),
                event.random.next_double(),
            ),
            crate::glow::jitter(
                event.pos.y,
                event.random.next_double(),
                event.random.next_double(),
            ),
            crate::glow::jitter(
                event.pos.z,
                event.random.next_double(),
                event.random.next_double(),
            ),
        ];
        let options = ParticleOptions::simple(self.wax_on);
        host.add_particle(&options, at, [0.01, 0.02, 0.01]);
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => self.use_on_server(host, event),
            // Upstream answers sidedSuccess: the client consumes the click too.
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        // The engine-managed tank calls setChanged when it moves; relight the jar then.
        event
            .level
            .check_light(host, [event.pos.x, event.pos.y, event.pos.z]);
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else {
            return;
        };
        let tank = tank_of_stack(stack);
        if tank.is_empty() {
            return;
        }
        let Some(entity) = host.block_entity(event.level, event.pos) else {
            return;
        };
        let mut data = Compound::new();
        tank.write_block(&mut data);
        let _ = entity.merge_data(host, data);
    }

    fn light_emission(
        &self,
        host: &dyn mod_api::Host,
        event: &mut LightEmissionEvent,
    ) -> Option<u8> {
        let level = host.level(event.dimension.key().id())?;
        let entity = host.block_entity(level, [event.pos.x, event.pos.y, event.pos.z])?;
        let data = entity.data(host)?;
        (tank_of_block_entity(&data).fluid.as_deref() == Some(GLOW_BERRIES_JAM)).then_some(15)
    }
}

/// Writes `tank` into a jar stack's custom data, replacing any `Tank`.
pub fn set_stack_tank(stack: &mut ItemStack, tank: &Tank) -> bool {
    let mut data = stack.get(&CustomData).unwrap_or_default();
    if tank.is_empty() {
        data.remove(&JavaString::from(ITEM_TANK));
    } else {
        tank.write(&mut data, ITEM_TANK);
    }
    stack.set(&CustomData, data).is_ok()
}

/// The tank a jar stack carries, for tooltips and drops.
pub fn stack_tank(stack: &ItemStack) -> Tank {
    tank_of_stack(stack)
}

/// Puts the broken jar's tank on its prepared drop. Upstream copies the block
/// entity's custom data into the dropped item; here the tank is under `fluids`,
/// so it is moved to the item's own `Tank`.
pub fn carry_tank_to_drop(event: &mut mod_api::BlockDropsEvent<'_>) {
    let tank = event
        .block_entity_data
        .map(tank_of_block_entity)
        .unwrap_or_default();
    if tank.is_empty() {
        return;
    }
    let Some(mut drop) = event.drops.get_mut(0) else {
        return;
    };
    let Some(mut stack) = drop.stack().and_then(|stack| stack.project()) else {
        return;
    };
    if set_stack_tank(&mut stack, &tank) {
        let _ = drop.set_stack(stack);
    }
}

/// A jar tank as the tick remembers it: fluid id and millibuckets.
pub type TankSnapshot = (Option<String>, u32);

thread_local! {
    /// What each ticking jar held at its last tick, so a change syncs and relights once.
    static LAST_TANK: std::cell::RefCell<std::collections::HashMap<(String, [i32; 3]), TankSnapshot>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Whether a jar that held `previous` (none: never seen) needs a sync and relight.
pub fn tank_changed(previous: Option<&TankSnapshot>, current: &TankSnapshot) -> bool {
    match previous {
        Some(previous) => previous != current,
        // Nothing to send for an empty tank first seen.
        None => current.1 > 0,
    }
}

/// The jar block entity: light follows the tank, and the fluid is drawn inside.
pub struct JarEntityPart;

#[mod_api::sunrise_part]
impl BlockPart for JarEntityPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for JarEntityPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // The tank's own writes do not raise `contents_changed`, so notice a
        // glow-jam change here and relight then.
        let Some((level, pos, tank)) = event.subject.with_view(|view| {
            (
                view.level(),
                view.position(),
                tank_of_block_entity(view.nbt()),
            )
        }) else {
            return;
        };
        let current = (tank.fluid, tank.amount);
        let key = (level.dimension_id().to_owned(), pos);
        let changed = LAST_TANK.with_borrow_mut(|memo| {
            let changed = tank_changed(memo.get(&key), &current);
            memo.insert(key, current);
            changed
        });
        if changed {
            level.check_light(event.subject.host(), pos);
            sync_jar(event.subject.host(), level, pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        jar_update_tag(event.entity.nbt())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let tank = tank_of_block_entity(event.entity.nbt());
        if tank.is_empty() {
            return;
        }
        let Some(fluid) = tank.fluid.as_deref().and_then(|id| host.fluid_key(id)) else {
            return;
        };
        let stack = FluidStack::new(fluid, tank.amount);
        event.draw.level_light();
        event.draw.fluid_box(
            &stack,
            fluid_bounds(tank.amount as f32 / CAPACITY as f32),
            FluidBoxOptions::new(true, 0.1),
        );
    }
}

/// What clients get of a jar: its engine-managed tank list, as upstream's
/// `getUpdateTag` sends `Tank`. An absent list is sent as an empty one, so a
/// client never keeps a tank the jar no longer has.
pub fn jar_update_tag(nbt: &Compound) -> Option<Compound> {
    let fluids = nbt
        .get(&JavaString::from(BLOCK_TANKS))
        .cloned()
        .unwrap_or_else(|| mod_api::Tag::List(Vec::new()));
    Some(Compound::from([(JavaString::from(BLOCK_TANKS), fluids)]))
}

/// `text` in a named colour (`LangBuilder.style(ChatFormatting)`).
fn colored(text: Text, color: &str) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(color.into());
    text.with_style(style)
}

/// `CreateLang.number` for whole amounts (`LangNumberFormat`, en_us): grouped thousands.
fn number(value: u32) -> String {
    let digits = value.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    grouped
}

/// `FluidStack.getHoverName`: vanilla's fluids by their block, others by `fluid.<mod>.<name>`,
/// the key upstream's lang (and Create's Registrate fluids) name them by; the id when the key is
/// missing.
fn fluid_name(fluid: &str) -> Text {
    let key = match fluid {
        "minecraft:water" | "minecraft:flowing_water" => "block.minecraft.water".to_owned(),
        "minecraft:lava" | "minecraft:flowing_lava" => "block.minecraft.lava".to_owned(),
        _ => format!("fluid.{}", fluid.replacen(':', ".", 1).replace('/', ".")),
    };
    Text::translate_with_fallback(key, fluid, Vec::new())
}

/// `IHaveGoggleInformation.containedFluidTooltip` for the jar's single 4000 mB tank
/// (`JarBlockEntity.addToGoggleTooltip`), from the synced client data.
fn fluid_tooltip_lines(nbt: &Compound) -> Vec<(Text, u8)> {
    let header = Text::translate("create.gui.goggles.fluid_container", Vec::new());
    let tank = tank_of_block_entity(nbt);
    let unit = || Text::translate("create.generic.unit.millibuckets", Vec::new());
    let amount = |value: u32, color| colored(Text::literal(number(value)).append(unit()), color);
    let Some(fluid) = tank.fluid.filter(|_| tank.amount > 0) else {
        let capacity = Text::translate("create.gui.goggles.fluid_container.capacity", Vec::new())
            .append(amount(CAPACITY, "gold"));
        return vec![(header, 0), (colored(capacity, "gray"), 1)];
    };
    vec![
        (header, 0),
        (colored(fluid_name(&fluid), "gray"), 1),
        (
            Text::literal("")
                .append(amount(tank.amount, "gold"))
                .append(colored(Text::literal(" / "), "gray"))
                .append(amount(CAPACITY, "dark_gray")),
            1,
        ),
    ]
}

#[cfg(not(test))]
fn fluid_tooltip(query: &create::api::goggles::TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
    lines.extend(fluid_tooltip_lines(query.data).into_iter().map(|(line, indent)| {
        create::api::goggles::for_goggles(line, indent)
    }));
    true
}

/// The jar's inner tank box (upstream `JarRenderer.render`): 4.5..11.5 px wide and
/// deep, from 0.5 px up, the fluid column rising to 8.85 px when full.
pub fn fluid_bounds(fraction: f32) -> [f32; 6] {
    let fraction = fraction.clamp(0.0, 1.0);
    [
        0.28125,
        0.03125,
        0.28125,
        0.71875,
        0.03125 + 0.521875 * fraction,
        0.71875,
    ]
}

/// The jar item's tooltip: a hold hint and, while shifted, its fluid contents.
pub struct JarItemPart;

#[mod_api::sunrise_part]
impl ItemPart for JarItemPart {
    /// Upstream's `JarItem.useOn`: while sneaking, the block's own use is skipped,
    /// so a sneaking jar click drains the jar block into the item here.
    fn use_on(
        &self,
        host: HostSide<'_>,
        event: &mut mod_api::UseOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(event.player)?;
        if player.entity().is_shift_key_down(&*host) != Some(true) {
            return None;
        }
        let level = player.level(host)?;
        let state = level.block_state(host, event.pos)?;
        if jar_color(state.block().id(&*host)?).is_none() {
            return None;
        }
        transfer(host, player, level, event.pos, event.hand, true)
            .then_some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let shifted = host
            .local_player()
            .and_then(|player| player.entity().is_shift_key_down(&*host))
            == Some(true);
        let hold = Text::translate("tooltip.create_factory.jar.hold", Vec::new())
            .append(Text::literal("Shift"))
            .append(Text::translate(
                "tooltip.create_factory.jar.contents",
                Vec::new(),
            ));
        let _ = event.lines.push((hold, u32::MAX));
        if !shifted {
            return;
        }
        let tank = stack_tank(event.stack);
        let line = match tank.fluid {
            Some(fluid) if tank.amount > 0 => {
                Text::literal(format!("{fluid}  {} / {CAPACITY} mB", tank.amount))
            }
            _ => Text::translate("gui.goggles.fluid_container.empty", Vec::new()),
        };
        let _ = event.lines.push((line, u32::MAX));
    }
}

/// The `ITEM_FLUIDS` handler of a jar item: one 4,000 mB tank in `Tank` custom data.
pub struct JarItemFluids {
    /// Where the stack lives, so writes go through the game's journal.
    pub place: ItemPlace,
    /// The most one drain moves (upstream caps jar item drains at 1,000 mB).
    pub transfer: u32,
}

impl JarItemFluids {
    fn read(&self, host: &mut dyn ServerHost) -> Tank {
        self.place
            .with_stack(host, |stack: ItemStackView<'_>| {
                stack
                    .get(&CustomData)
                    .map(|data| Tank::read(&data, ITEM_TANK))
                    .unwrap_or_default()
            })
            .unwrap_or_default()
    }

    /// Stages `tank` on the stack; false when the place cannot be edited or the write is refused.
    fn write(&self, host: &mut dyn ServerHost, tx: &TransactionContext, tank: &Tank) -> bool {
        let mut written = true;
        let edited = self.place.edit(host, tx, |editor| {
            let mut data = editor.get(&CustomData).unwrap_or_default();
            if tank.is_empty() {
                data.remove(&JavaString::from(ITEM_TANK));
            } else {
                tank.write(&mut data, ITEM_TANK);
            }
            if editor.set(&CustomData, data).is_err() {
                written = false;
            }
        });
        edited.is_ok() && written
    }
}

impl mod_api::ResourceHandler<FluidResource> for JarItemFluids {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index != 0 {
            return None;
        }
        let tank = self.read(host);
        if tank.amount == 0 {
            return None;
        }
        let fluid = tank.fluid?;
        let key = host.fluid_key(&fluid)?;
        Some(FluidResource::of(&FluidStack::new(key, tank.amount)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            0
        } else {
            self.read(host).amount
        }
    }

    fn capacity(
        &self,
        _host: &mut dyn ServerHost,
        index: usize,
        _resource: Option<&FluidResource>,
    ) -> u32 {
        if index == 0 { CAPACITY } else { 0 }
    }

    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if index != 0 || amount == 0 {
            return Ok(0);
        }
        if resource.to_stack(1).has_components() {
            // The tank keeps no components, so it refuses rather than dropping them.
            return Ok(0);
        }
        let Some(key) = resource.fluid().key() else {
            return Ok(0);
        };
        let Some(fluid) = key.id(&*host).map(str::to_owned) else {
            return Ok(0);
        };
        let mut tank = self.read(host);
        let accepted = tank.fill(&fluid, amount);
        if accepted > 0 && !self.write(host, tx, &tank) {
            return Ok(0);
        }
        Ok(accepted)
    }

    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if index != 0 || amount == 0 || resource.to_stack(1).has_components() {
            return Ok(0);
        }
        let mut tank = self.read(host);
        let Some(fluid) = tank.fluid.clone() else {
            return Ok(0);
        };
        let matches = resource
            .fluid()
            .key()
            .and_then(|key| key.id(&*host))
            .is_some_and(|id| id == fluid);
        if !matches {
            return Ok(0);
        }
        let out = tank.drain(&fluid, amount.min(self.transfer));
        if out > 0 && !self.write(host, tx, &tank) {
            return Ok(0);
        }
        Ok(out)
    }
}

/// One 4,000 mB tank reachable from every face, filled and drained from any side.
fn single_tank() -> mod_api::ModFluidTanks {
    let mut tanks = mod_api::ModFluidTanks::default();
    tanks.tanks = vec![CAPACITY as i32];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

/// Declares everything the jar blocks and items need.
pub fn register(r: &mut dyn Registrar, wax_on: ParticleKey) {
    let owned: Vec<String> = JAR_COLORS
        .iter()
        .map(|color| format!("create_factory:{color}_jar"))
        .collect();
    // `blocks` reads the names for the call only.
    let names: Vec<&str> = owned.iter().map(String::as_str).collect();
    #[cfg(not(test))]
    for &name in &names {
        create::api::goggles::register_goggle_tooltip(name, fluid_tooltip)
            .expect("jar block id is valid");
    }
    let jar_type = r.block_entity_type("jar").blocks(&names).build();
    for color in JAR_COLORS {
        let block = r.block_key(&format!("create_factory:{color}_jar"));
        r.block_fluids(&block, single_tank());
        r.block_part(block, JarPart { wax_on });
        let item = r.item_key(&jar_item(color));
        r.item_part(item, JarItemPart);
        r.item_capability(&ITEM_FLUIDS, &jar_item(color), |_, place| {
            Some(Box::new(JarItemFluids {
                place: place.clone(),
                transfer: TRANSFER,
            }))
        });
    }
    let _ = r.block_entity_part(&jar_type, JarEntityPart);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goggles_read_fluid_and_capacity_from_the_client_update() {
        let mut data = Compound::new();
        Tank::of("create_factory:glow_berries_jam", 750).write_block(&mut data);
        let full = fluid_tooltip_lines(&jar_update_tag(&data).unwrap());
        let indents: Vec<u8> = full.iter().map(|(_, indent)| *indent).collect();
        assert_eq!(indents, [0, 1, 1]);
        assert_eq!(full[1].0.content, Text::translate_with_fallback(
            "fluid.create_factory.glow_berries_jam", "create_factory:glow_berries_jam", Vec::new(),
        ).content);
        assert_eq!(full[1].0.style.color.as_deref(), Some("gray"));
        // `750mB / 4,000mB`: gold amount, gray slash, dark gray capacity.
        assert_eq!(full[2].0.children[0].content, Text::literal("750").content);
        assert_eq!(full[2].0.children[0].style.color.as_deref(), Some("gold"));
        assert_eq!(full[2].0.children[2].content, Text::literal("4,000").content);
        assert_eq!(full[2].0.children[2].style.color.as_deref(), Some("dark_gray"));
        let empty = fluid_tooltip_lines(&jar_update_tag(&Compound::new()).unwrap());
        assert_eq!(empty.len(), 2);
        assert_eq!(empty[1].0.children[0].content, Text::literal("4,000").content);
        assert_eq!(fluid_name("minecraft:water").content, Text::translate_with_fallback(
            "block.minecraft.water", "minecraft:water", Vec::new(),
        ).content);
    }
}
