//! The sandwich block and the sandwiching station (J/common/block/SandwichBlock.java,
//! SandwichBlockEntity.java, and J/common/event/BlockEventHandler.java).

use crate::contents::{self, Layer};
use crate::ids;
use crate::ingredients;
use crate::util::{self, SANDWICH_KEY};
use mod_api::*;

pub const SANDWICH: &str = ids::SANDWICH;
pub const STATION: &str = ids::SANDWICHING_STATION;

/// Declare the sandwich's block entity and attach both blocks' parts.
pub fn register(registrar: &mut dyn Registrar) {
    let sandwich = registrar.block_key(SANDWICH);
    let station = registrar.block_key(STATION);
    let sandwich_item = registrar.item_key(ids::SANDWICH_ITEM);
    let _ = SANDWICH_ITEM.set(sandwich_item);
    registrar.block_part(
        sandwich,
        SandwichBlock {
            item: sandwich_item,
        },
    );
    registrar.block_part(station, SandwichingStation);
    let kind = registrar
        .block_entity_type("sandwich")
        .blocks(&["sandwich"])
        .build();
    let _ = SANDWICH_BE_TYPE.set(kind);
    if let Err(error) = registrar.block_entity_part(&kind, SandwichBlockEntityPart) {
        log::error!("someassemblyrequired: the sandwich block entity was refused: {error:?}");
    }
}

/// The sandwich block entity: client drawing only, its data is saved by the engine.
pub struct SandwichBlockEntityPart;

impl BlockPart for SandwichBlockEntityPart {
    fn block_subscribed(&self) -> &'static [Option<HookId>] {
        &[]
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for SandwichBlockEntityPart {
    /// `SandwichBlockRenderer`: the layers of the sandwich, drawn as items.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let layers = util::be_layers(event.entity.nbt());
        if layers.is_empty() {
            return;
        }
        let facing = property(&host.block_states(), event.state, "facing")
            .and_then(|facing| direction_of(&facing))
            .map(direction_to_y_rot)
            .unwrap_or(0.0);
        let draw = &mut *event.draw;
        draw.push();
        draw.translate([0.5, 1.0 / 64.0, 0.5]);
        draw.scale([0.5, 0.5, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0 - facing, [0.0, 0.0, 0.0]);
        render_sandwich(host, draw, &layers, block_seed(event.pos));
        draw.pop();
    }
}

/// `Direction.toYRot`: the yaw a direction faces.
pub fn direction_to_y_rot(direction: Direction) -> f32 {
    match direction {
        Direction::South => 0.0,
        Direction::West => 90.0,
        Direction::North => 180.0,
        Direction::East => 270.0,
        _ => 0.0,
    }
}

fn direction_of(name: &str) -> Option<Direction> {
    Some(match name {
        "north" => Direction::North,
        "south" => Direction::South,
        "east" => Direction::East,
        "west" => Direction::West,
        "up" => Direction::Up,
        "down" => Direction::Down,
        _ => return None,
    })
}

/// `Mirror.getRotation(facing).rotate(facing)`: the facing after mirroring.
/// LeftRight mirrors north and south, FrontBack east and west.
pub fn mirrored_facing(mirror: StructureMirror, facing: &str) -> String {
    let mirrored = match mirror {
        StructureMirror::None => facing,
        StructureMirror::LeftRight => match facing {
            "north" => "south",
            "south" => "north",
            other => other,
        },
        StructureMirror::FrontBack => match facing {
            "east" => "west",
            "west" => "east",
            other => other,
        },
        _ => facing,
    };
    mirrored.to_owned()
}

/// `BlockPos.asLong`, the seed of a block entity's random layer tilts.
pub fn block_seed(pos: [i32; 3]) -> i64 {
    let x = i64::from(pos[0] & 0x3FF_FFFF) << 38;
    let z = i64::from(pos[2] & 0x3FF_FFFF) << 12;
    let y = i64::from(pos[1] & 0xFFF);
    x | z | y
}

/// `SandwichItemRenderer.renderSandwich` for a block entity: each layer drawn in turn,
/// shifted down by its height.
fn render_sandwich(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    layers: &[Layer],
    seed: i64,
) {
    draw.push();
    draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0, 0.0, 0.0]);
    draw.rotate_about([0.0, 0.0, 1.0], 180.0, [0.0, 0.0, 0.0]);
    let mut random = LegacyRandomSource::new(seed);
    let table = crate::ingredients::table();
    for (slot, layer) in layers.iter().enumerate() {
        draw.push();
        if !crate::tags::item_in_tag(&layer.id(), ids::SANDWICH_BREAD) {
            let tilt = random.next_float() * 40.0 - 20.0;
            draw.rotate_about([0.0, 0.0, 1.0], tilt, [0.0, 0.0, 0.0]);
        }
        if let Some(stack) = layer.to_stack(host) {
            let ingredient = table.of(host, &stack);
            let display = match &ingredient {
                Some(ingredient) => ingredient.display_item(host, &stack),
                None => stack.clone(),
            };
            let render_as_item = ingredient
                .as_ref()
                .is_none_or(|ingredient| ingredient.render_as_item);
            if !render_as_item {
                draw.rotate_about([0.0, 0.0, 1.0], 180.0, [0.0, 0.0, 0.0]);
                draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0, 0.0, 0.0]);
                draw.translate([0.0, 0.5 - 1.0 / 32.0, 0.0]);
            }
            draw.scale([1.0, 1.0, 0.99]);
            let _ = draw.item(
                &display,
                ItemDisplayContext::Fixed,
                None,
                (seed as i32).wrapping_add(slot as i32),
            );
        }
        draw.pop();
        let height = table
            .entry(&layer.id())
            .map_or(1, |ingredient| ingredient.height());
        draw.translate([0.0, 0.0, -(height as f32) / 16.0]);
    }
    draw.pop();
}

// ---------------------------------------------------------------- shared helpers

/// `SandwichBlock.getSizeFromSandwich`: `min(32, max(2, height)) + 1`, halved.
pub fn size_from_height(total_height: i32) -> i32 {
    (total_height.clamp(2, 32) + 1) / 2
}

/// `Direction.fromYRot`: the horizontal direction a yaw looks along.
pub fn horizontal_direction_for_yaw(yaw: f32) -> &'static str {
    let index = ((yaw as f64 / 90.0 + 0.5).floor() as i64).rem_euclid(4);
    // Direction.BY_2D_DATA: 0 south, 1 west, 2 north, 3 east.
    match index {
        0 => "south",
        1 => "west",
        2 => "north",
        _ => "east",
    }
}

fn placement_facing(context: &PlacementContext) -> &'static str {
    match context.source {
        PlacementSource::Player { yaw, .. } => horizontal_direction_for_yaw(yaw),
        // `UseOnContext.getHorizontalDirection` is NORTH without a player, whatever
        // direction a dispenser faces.
        _ => "north",
    }
}

/// `BlockPos` as the array the level API takes.
fn pos_of(pos: BlockPos) -> [i32; 3] {
    [pos.x, pos.y, pos.z]
}

/// The serialized property `name` of `state`.
fn property(states: &BlockStates<'_>, state: BlockState, name: &str) -> Option<String> {
    states
        .metadata()?
        .property(state, name)
        .ok()
        .flatten()
        .map(str::to_owned)
}

/// `state` with one property changed.
fn with_property(
    states: &BlockStates<'_>,
    state: BlockState,
    name: &str,
    value: &str,
) -> Option<BlockState> {
    states.metadata()?.with(state, name, value).ok()
}

/// The state of the block `id`, at its default properties.
fn state_of(states: &BlockStates<'_>, id: &str) -> Option<BlockState> {
    let metadata = states.metadata()?;
    let block = metadata.key(id)?;
    metadata.default_state(block).ok()
}

/// The fluid of `minecraft:water`, for waterlogging.
fn water_fluid(states: &BlockStates<'_>) -> Option<FluidKey> {
    let state = state_of(states, "minecraft:water")?;
    state.fluid_state(states).map(|fluid| fluid.fluid)
}

/// `Block.canSupportCenter(level, pos.below(), UP)`: the block below holds the sandwich up.
pub fn supported(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    let floor = [pos[0], pos[1] - 1, pos[2]];
    level.block_face_sturdy(floor, BlockFace::Up, SupportType::Center) == Some(true)
}

/// Whether the block at `pos` is in the sandwiching-stations block tag.
pub fn station_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    let Ok(tag) = Identifier::parse(ids::SANDWICHING_STATIONS) else {
        return false;
    };
    let Some(key) = host.tags().key(&tag) else {
        return false;
    };
    host.tags().block_in_tag(state.block(), key.typed()) == Some(true)
}

// ---------------------------------------------------------------- sandwich block

pub struct SandwichBlock {
    /// The sandwich item the block is, for pick-block.
    pub item: ItemKey,
}

#[mod_api::sunrise_part]
impl BlockPart for SandwichBlock {
    fn state_for_placement(
        &self,
        level: LevelSide<'_>,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let level = match level {
            LevelSide::Server(host) => host,
            LevelSide::Client(host) => host,
        };
        let states = level.block_states();
        let facing = placement_facing(event.context);
        let waterlogged = water_fluid(&states).is_some_and(|water| event.fluid.fluid == water);
        let state = with_property(&states, event.state, "facing", facing)?;
        let state = with_property(
            &states,
            state,
            "waterlogged",
            if waterlogged { "true" } else { "false" },
        )?;
        Some(Some(state))
    }

    fn can_survive(&self, level: LevelSide<'_>, event: &mut CanSurviveEvent) -> Option<bool> {
        let level = match level {
            LevelSide::Server(host) => host,
            LevelSide::Client(host) => host,
        };
        Some(supported(level, pos_of(event.pos)))
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let pos = pos_of(event.pos);
        let waterlogged = {
            let states = level.block_states();
            property(&states, event.state, "waterlogged").as_deref() == Some("true")
        };
        if waterlogged {
            level.schedule_fluid_tick(pos, "minecraft:water", 5);
        }
        if event.direction == Direction::Down && !supported(level, pos) {
            // Upstream returns air, even for a waterlogged block.
            return state_of(&level.block_states(), "minecraft:air");
        }
        None
    }

    fn rotate(&self, context: &dyn WorldgenHost, event: &mut RotateEvent<'_>) {
        let Some(facing) = context.state_property(event.state, "facing") else {
            return;
        };
        let rotated = match event.rotation {
            StructureRotation::None => facing,
            StructureRotation::Clockwise90 => match facing.as_str() {
                "north" => "east",
                "east" => "south",
                "south" => "west",
                _ => "north",
            }
            .to_owned(),
            StructureRotation::Clockwise180 => match facing.as_str() {
                "north" => "south",
                "south" => "north",
                "east" => "west",
                _ => "east",
            }
            .to_owned(),
            _ => match facing.as_str() {
                "north" => "west",
                "west" => "south",
                "south" => "east",
                _ => "north",
            }
            .to_owned(),
        };
        if let Some(state) = context.state_with_property(event.state, "facing", &rotated) {
            *event.rotated = state;
        }
    }

    fn mirror(&self, context: &dyn WorldgenHost, event: &mut MirrorEvent<'_>) {
        let Some(facing) = context.state_property(event.state, "facing") else {
            return;
        };
        let mirrored = mirrored_facing(event.mirror, &facing);
        if let Some(state) = context.state_with_property(event.state, "facing", &mirrored) {
            *event.mirrored = state;
        }
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let pos = click.pos;
        let below = [pos[0], pos[1] - 1, pos[2]];
        if !station_at(&*host, level, below) {
            return None;
        }
        let stack = click.stack?;
        use_item_on_sandwich(host, level, pos, click.player_entity_id, click.hand, stack)
    }

    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let pos = click.pos;
        let below = [pos[0], pos[1] - 1, pos[2]];
        if !station_at(&*host, level, below) {
            return None;
        }
        let player = host
            .living(host.entity(click.player_entity_id as u32)?)?
            .player(&*host)?;
        Some(use_without_item_sandwich(host, level, pos, player))
    }

    /// `SandwichBlock.getCloneItemStack`: the sandwich item with the block entity's contents.
    fn clone_item_stack(
        &self,
        host: &dyn Host,
        event: &mut CloneItemStackEvent<'_>,
    ) -> Option<ItemStack> {
        if event.block != SANDWICH {
            return None;
        }
        let level = host.level(event.dimension.key().id())?;
        let pos = pos_of(event.pos);
        let entity = host.block_entity(level, pos)?;
        let layers = util::be_layers(&entity.data(host)?);
        if layers.is_empty() {
            return None;
        }
        let stack = ItemStack::new(self.item, 1)?;
        Some(crate::foods::apply(
            &contents::with_layers(&stack, &layers),
            &crate::foods::of_layers(host, &layers),
        ))
    }

    /// The sandwich's sound type is wool at pitch 1.5 (`ModSoundTypes.SANDWICH_SOUND_TYPE`).
    fn sound_type(&self, level: LevelSide<'_>, event: &mut SoundTypeEvent<'_>) {
        let level = match level {
            LevelSide::Server(host) => host,
            LevelSide::Client(host) => host,
        };
        if level.block_states().metadata().is_some() {
            event.sound.volume = 1.0;
            event.sound.pitch = 1.5;
        }
    }

    /// `SandwichBlock.setPlacedBy`'s later half: a placed sandwich block takes the item's
    /// contents and its size.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else {
            return;
        };
        let layers = contents::layers(stack);
        if layers.is_empty() {
            return;
        }
        write_layers(host, event.level, event.pos, &layers);
        set_size(host, event.level, event.pos, &layers);
    }
}

/// `SandwichBlock.getDrops`: the block drops its contents as one sandwich stack.
pub fn on_block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
    let states = level.block_states();
    let Some(block) = states
        .metadata()
        .and_then(|metadata| metadata.key(SANDWICH))
    else {
        return Flow::Continue;
    };
    if event.state.block() != block {
        return Flow::Continue;
    }
    let layers = event
        .block_entity
        .and_then(|entity| level.block_entity_data(entity))
        .or_else(|| event.block_entity_data.cloned())
        .map(|data| util::be_layers(&data))
        .unwrap_or_default();
    // The block's own drop is the sandwich item without contents; replace it.
    if let Some(item) = SANDWICH_ITEM.get() {
        event.drops.retain(|drop| {
            drop.stack()
                .map(|stack| stack.item() != *item)
                .unwrap_or(true)
        });
    }
    let Some(stack) = sandwich_item_without_food(&layers) else {
        return Flow::Continue;
    };
    let pos = pos_of(event.pos);
    let _ = event.drops.push(ItemDrop::new(
        stack,
        [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ],
        [0.0, 0.0, 0.0],
        10,
    ));
    Flow::Continue
}

/// The sandwich item key, kept from registration for contexts without a host.
static SANDWICH_ITEM: std::sync::OnceLock<ItemKey> = std::sync::OnceLock::new();

/// The sandwich block entity type, kept from registration.
static SANDWICH_BE_TYPE: std::sync::OnceLock<BlockEntityTypeKey> = std::sync::OnceLock::new();

/// Whether the block entity `entity` is a sandwich block entity.
fn is_sandwich_entity(host: &dyn Host, entity: BlockEntityRef) -> bool {
    SANDWICH_BE_TYPE
        .get()
        .is_some_and(|kind| entity.kind(host) == Some(*kind))
}

/// The sandwich item of `layers` without baking its food, for a context with no item defaults.
fn sandwich_item_without_food(layers: &[Layer]) -> Option<ItemStack> {
    if layers.is_empty() {
        return None;
    }
    let key = *SANDWICH_ITEM.get()?;
    ItemStack::new(key, 1).map(|stack| contents::with_layers(&stack, layers))
}

// ---------------------------------------------------------------- interactions

/// `SandwichBlockEntity#useItemOn`, returning what the block answers.
fn use_item_on_sandwich(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    player_entity_id: i32,
    hand: Hand,
    held: &ItemStack,
) -> Option<InteractionResult> {
    let entity = host.block_entity(level, pos)?;
    let player = host
        .living(host.entity(player_entity_id as u32)?)?
        .player(&*host)?;
    let data = entity.data(&*host)?;
    let layers = util::be_layers(&data);

    if !ingredients::can_add_to_sandwich(&*host, held) {
        return Some(InteractionResult::Consume);
    }

    let to_add: Vec<ItemStack> = if held.item().id(&*host) == Some(ids::SANDWICH_ITEM) {
        contents::get(&*host, held)
    } else {
        vec![held.clone()]
    };

    let total: i32 = contents::total_height_of_layers(&layers)
        + to_add
            .iter()
            .map(|item| ingredients::get(&*host, item).height())
            .sum::<i32>();
    if total > crate::config::values().maximum_sandwich_height {
        let _ = player.action_bar(
            host,
            Text::translate(format!("{}.message.full_sandwich", ids::NAMESPACE), vec![]),
        );
        return Some(InteractionResult::Success);
    }

    let added_layers: Vec<Layer> = to_add
        .iter()
        .filter_map(|item| item.to_nbt(&*host))
        .map(Layer::new)
        .collect();
    let next = contents::concat_layers(&layers, &added_layers)?;
    util::be_set_layers(host, entity, &next).ok()?;
    update_size(host, level, pos, &next);
    play_ingredient_sound(host, level, pos, held, 1.0);
    shrink_held_item(host, player, hand, held);
    Some(InteractionResult::Success)
}

/// `SandwichBlockEntity#useWithoutItem`.
fn use_without_item_sandwich(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    player: PlayerRef,
) -> InteractionResult {
    let Some(entity) = host.block_entity(level, pos) else {
        return InteractionResult::Consume;
    };
    let Some(data) = entity.data(&*host) else {
        return InteractionResult::Consume;
    };
    let layers = util::be_layers(&data);
    let Some(last) = layers.last().cloned() else {
        return InteractionResult::Consume;
    };
    let Some(stack) = last.to_stack(&*host) else {
        return InteractionResult::Consume;
    };

    play_ingredient_sound(host, level, pos, &stack, 1.2);

    let next = contents::drop_last(&layers);
    if util::be_set_layers(host, entity, &next).is_err() {
        return InteractionResult::Consume;
    }

    let creative = player.is_creative(&*host).unwrap_or(false);
    let food = ingredients::food_of(&*host, &stack);
    if food.using_converts_to.is_none() && !creative {
        let height = contents::total_height_of_layers(&next);
        let y = f64::from(pos[1]) + 0.2f64.max(f64::from(height) * (1.0 / 32.0) - 0.2);
        let _ = level.spawn_item(
            host,
            f64::from(pos[0]) + 0.5,
            y,
            f64::from(pos[2]) + 0.5,
            stack,
            5,
        );
    }

    update_size(host, level, pos, &next);
    InteractionResult::Consume
}

/// Sets the block's `size` property from the contents, removing the block when empty.
fn update_size(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], layers: &[Layer]) {
    if layers.is_empty() {
        let _ = level.remove_block(host, pos, false);
        return;
    }
    let size = size_from_height(contents::total_height_of_layers(layers));
    let _ = level.set_block_property(
        host,
        pos,
        "size",
        &size.to_string(),
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    );
}

/// Writes the layers into the block entity's payload.
fn write_layers(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], layers: &[Layer]) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let mut data = Compound::new();
    data.insert(SANDWICH_KEY.into(), util::layers_to_tag(layers));
    let _ = entity.merge_data(host, data);
    let _ = entity.sync(host);
}

fn set_size(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], layers: &[Layer]) {
    if layers.is_empty() {
        return;
    }
    let size = size_from_height(contents::total_height_of_layers(layers));
    let _ = level.set_block_property(
        host,
        pos,
        "size",
        &size.to_string(),
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    );
}

fn play_ingredient_sound(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: &ItemStack,
    pitch: f32,
) {
    let sound = ingredients::sound_of(&*host, stack);
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    let (sound, volume, pitch) = crate::sounds::resolve(&sound, pitch);
    level.play_sound(host, sound, at, SoundSource::Blocks, volume, pitch, None);
}

/// `SandwichBlockEntity#shrinkHeldItem`: one from the hand, its container back in the hand or
/// the inventory.
fn shrink_held_item(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, held: &ItemStack) {
    if player.is_creative(&*host).unwrap_or(false) {
        return;
    }
    let container = ingredients::food_of(&*host, held).using_converts_to;
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let remaining = held.clone().shrink(1);
    let _ = living.set_hand_item(host, hand, remaining.clone());
    let Some(Tag::Compound(nbt)) = container else {
        return;
    };
    let Some(stack) = ItemStack::from_nbt(&*host, &nbt) else {
        return;
    };
    match remaining {
        None => {
            let _ = living.set_hand_item(host, hand, Some(stack));
        }
        Some(_) => {
            // A full inventory drops the container, as the player's own drop does.
            if let Ok(Some(overflow)) = player.give_stack(host, stack) {
                let _ = player.drop_stack(host, overflow, false);
            }
        }
    }
}

// ---------------------------------------------------------------- sandwiching station

pub struct SandwichingStation;

#[mod_api::sunrise_part]
impl BlockPart for SandwichingStation {
    /// `BlockEventHandler#onRightClickBlock`: a click on the station while a sandwich block
    /// stands above it reaches that block entity, with either hand.
    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let player = host
            .living(host.entity(click.player_entity_id as u32)?)?
            .player(&*host)?;
        if player.entity().is_shift_key_down(&*host) == Some(true) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let above = [click.pos[0], click.pos[1] + 1, click.pos[2]];
        if host
            .block_entity(level, above)
            .is_some_and(|entity| is_sandwich_entity(&*host, entity))
        {
            let stack = click.stack?;
            return use_item_on_sandwich(
                host,
                level,
                above,
                click.player_entity_id,
                click.hand,
                stack,
            );
        }
        let stack = click.stack?;
        Some(try_place_sandwich(
            host, level, click.pos, player, click.hand, stack,
        ))
    }

    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let player = host
            .living(host.entity(click.player_entity_id as u32)?)?
            .player(&*host)?;
        if player.entity().is_shift_key_down(&*host) == Some(true) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let above = [click.pos[0], click.pos[1] + 1, click.pos[2]];
        if !host
            .block_entity(level, above)
            .is_some_and(|entity| is_sandwich_entity(&*host, entity))
        {
            return None;
        }
        Some(use_without_item_sandwich(host, level, above, player))
    }
}

// ---------------------------------------------------------------- placement from bread

/// `BlockEventHandler#tryPlaceSandwich`: the sandwich block placed above a station from the
/// held bread or sandwich. Returns what the click answers.
pub fn try_place_sandwich(
    host: &mut dyn ServerHost,
    level: LevelRef,
    station_pos: [i32; 3],
    player: PlayerRef,
    hand: Hand,
    held: &ItemStack,
) -> InteractionResult {
    let mut to_place = held.clone();
    if to_place.set_count(1).is_err() {
        return InteractionResult::Pass;
    }
    if !ingredients::can_add_to_sandwich(&*host, &to_place) {
        return InteractionResult::Pass;
    }
    let is_bread = crate::tags::item_key_in_tag(&*host, to_place.item(), ids::SANDWICH_BREAD);
    if to_place.item().id(&*host) != Some(ids::SANDWICH_ITEM) && !is_bread {
        let _ = player.action_bar(
            host,
            Text::translate(format!("{}.message.bottom_bread", ids::NAMESPACE), vec![]),
        );
        return InteractionResult::Success;
    }

    let mut items = vec![to_place.clone()];
    if to_place.item().id(&*host) == Some(ids::SANDWICH_ITEM) {
        items = contents::get(&*host, &to_place);
    }
    let Some(sandwich) = contents::of(&*host, &items) else {
        return InteractionResult::Fail;
    };

    let destination = [station_pos[0], station_pos[1] + 1, station_pos[2]];
    let result = place_sandwich(host, level, destination, player, &sandwich);
    if result.consumes_action()
        && !player.is_creative(&*host).unwrap_or(false)
        && let Some(living) = host.living(player.entity())
    {
        // One from the real hand stack, not from the single-item copy above.
        let _ = living.set_hand_item(host, hand, held.clone().shrink(1));
    }
    result
}

/// `SandwichItem#place` for the block above the station: writes the block and its
/// contents, then plays the placement sound.
#[allow(clippy::needless_update)] // the SDK type may gain fields
pub fn place_sandwich(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    player: PlayerRef,
    sandwich: &ItemStack,
) -> InteractionResult {
    let layers = contents::layers(sandwich);
    if layers.is_empty() {
        return InteractionResult::Fail;
    }
    let Some(current) = level.block_state(host, pos) else {
        return InteractionResult::Fail;
    };
    let is_replaceable = host.block_states().replaceable(current).unwrap_or(false);
    if !is_replaceable {
        return InteractionResult::Fail;
    }
    // `BlockPlaceContext.canPlace` runs the player's own placement rule, then the game
    // checks the rest of the placement.
    if player.may_use_item_at(host, pos, BlockFace::Up, sandwich) != Some(true) {
        return InteractionResult::Fail;
    }
    // `BlockItem.getPlacementState` refuses a state that cannot survive there.
    if level.block_face_sturdy(
        host,
        [pos[0], pos[1] - 1, pos[2]],
        BlockFace::Up,
        SupportType::Center,
    ) != Some(true)
    {
        return InteractionResult::Fail;
    }
    let Some(block) = host.block_key(SANDWICH) else {
        return InteractionResult::Fail;
    };
    let Some(base) = host.block_state_default(block) else {
        return InteractionResult::Fail;
    };
    let facing = player
        .entity()
        .direction(host)
        .filter(|direction| matches!(*direction, "north" | "south" | "east" | "west"))
        .unwrap_or("north");
    let states = host.block_states();
    let waterlogged = level
        .fluid_state(host, pos)
        .is_some_and(|fluid| Some(fluid.fluid) == water_fluid(&states));
    let Some(state) = with_property(&states, base, "facing", facing) else {
        return InteractionResult::Fail;
    };
    let Some(state) = with_property(
        &states,
        state,
        "waterlogged",
        if waterlogged { "true" } else { "false" },
    ) else {
        return InteractionResult::Fail;
    };
    let size = size_from_height(contents::total_height_of_layers(&layers));
    let Some(state) = with_property(&states, state, "size", &size.to_string()) else {
        return InteractionResult::Fail;
    };
    if player
        .place_block(host, level, pos, state, BlockFace::Up, true)
        .is_err()
    {
        return InteractionResult::Fail;
    }
    write_layers(host, level, pos, &layers);
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    // The sandwich sound type is wool at pitch 1.5; `BlockItem.place` then uses
    // volume (1 + 1) / 2 and pitch 1.5 * 0.8.
    level.play_sound(
        host,
        "minecraft:block.wool.place",
        at,
        SoundSource::Blocks,
        1.0,
        1.2,
        None,
    );
    level.game_event(
        host,
        "minecraft:block_place",
        at,
        GameEventContext {
            source_entity: Some(player.entity()),
            affected_state: Some(state),
            ..Default::default()
        },
    );
    InteractionResult::SuccessServer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_grows_half_a_block_per_two_pixels() {
        assert_eq!(size_from_height(0), 1);
        assert_eq!(size_from_height(1), 1);
        assert_eq!(size_from_height(2), 1);
        assert_eq!(size_from_height(3), 2);
        assert_eq!(size_from_height(31), 16);
        assert_eq!(size_from_height(32), 16);
        assert_eq!(size_from_height(1000), 16);
    }

    #[test]
    fn directions_have_vanillas_yaw() {
        assert_eq!(direction_to_y_rot(Direction::South), 0.0);
        assert_eq!(direction_to_y_rot(Direction::West), 90.0);
        assert_eq!(direction_to_y_rot(Direction::North), 180.0);
        assert_eq!(direction_to_y_rot(Direction::East), 270.0);
        // The renderer turns by 180 - toYRot, so north draws unturned.
        assert_eq!(180.0 - direction_to_y_rot(Direction::North), 0.0);
    }

    #[test]
    fn the_block_seed_is_block_pos_as_long() {
        assert_eq!(block_seed([0, 0, 0]), 0);
        assert_eq!(block_seed([1, 0, 0]), 1i64 << 38);
        assert_eq!(block_seed([0, 0, 1]), 1i64 << 12);
        assert_eq!(block_seed([0, 1, 0]), 1);
        // Negative coordinates keep their low 26 and 12 bits.
        assert_eq!(block_seed([-1, 0, 0]), (0x3FF_FFFFi64) << 38);
        assert_eq!(block_seed([0, -1, 0]), 0xFFFi64);
    }

    #[test]
    fn yaw_to_direction_matches_direction_from_y_rot() {
        assert_eq!(horizontal_direction_for_yaw(0.0), "south");
        assert_eq!(horizontal_direction_for_yaw(90.0), "west");
        assert_eq!(horizontal_direction_for_yaw(180.0), "north");
        assert_eq!(horizontal_direction_for_yaw(-90.0), "east");
        assert_eq!(horizontal_direction_for_yaw(360.0), "south");
        assert_eq!(horizontal_direction_for_yaw(44.0), "south");
        assert_eq!(horizontal_direction_for_yaw(46.0), "west");
    }

    #[test]
    fn mirroring_flips_the_axis_vanilla_mirrors() {
        // Mirror.LEFT_RIGHT inverts the Z axis: north and south swap.
        assert_eq!(
            mirrored_facing(StructureMirror::LeftRight, "north"),
            "south"
        );
        assert_eq!(
            mirrored_facing(StructureMirror::LeftRight, "south"),
            "north"
        );
        assert_eq!(mirrored_facing(StructureMirror::LeftRight, "east"), "east");
        // Mirror.FRONT_BACK inverts the X axis: east and west swap.
        assert_eq!(mirrored_facing(StructureMirror::FrontBack, "east"), "west");
        assert_eq!(mirrored_facing(StructureMirror::FrontBack, "west"), "east");
        assert_eq!(
            mirrored_facing(StructureMirror::FrontBack, "north"),
            "north"
        );
        assert_eq!(mirrored_facing(StructureMirror::None, "north"), "north");
    }
}
