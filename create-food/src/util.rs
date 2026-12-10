//! Small helpers shared by the block behaviours: reading and writing state
//! properties, resolving items, spawning drops and feeding a player.

use mod_api::{
    BlockMetadata, BlockState, BlockUpdateFlags, Compound, Hand, Host, HostBlockStates,
    Identifier, ItemKey, ItemStack, JavaString, LevelHost, LevelRef, PlayerRef, ServerHost, Tag,
};

/// The value of property `name` in `state`, as the block metadata spells it.
pub fn prop(host: &dyn Host, state: BlockState, name: &str) -> Option<String> {
    let facts = host.block_states();
    state
        .property(&facts, name)
        .ok()
        .flatten()
        .map(str::to_owned)
}

/// The value of property `name` in `state`, parsed as the stack size (0 when absent).
pub fn stack_size(host: &dyn Host, state: BlockState) -> i32 {
    prop(host, state, "stack_size")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Writes property `name` on the block at `pos`, preserving its block entity.
pub fn set_prop(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    name: &str,
    value: &str,
) -> bool {
    level
        .set_block_property(
            host,
            pos,
            name,
            value,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}

/// The registry id of a held stack's item.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    stack.item().id(host).map(str::to_owned)
}

/// Resolves `id` (`createfood:toast`) to an item key.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    let id = Identifier::parse(id).ok()?;
    host.item_key(&id)
}

/// A one-item stack of `id`, or none when the item is not in this game.
pub fn stack_of(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count)
}

/// Whether `stack` is in item tag `tag` (`stack.is(TagKey)`); a missing tag is false.
pub fn in_tag(host: &dyn Host, stack: &ItemStack, tag: &str) -> bool {
    let Ok(id) = Identifier::parse(tag) else {
        return false;
    };
    let Some(key) = host.tags().key(&id) else {
        return false;
    };
    host.tags().is_in_tag(stack.item(), key.typed()) == Some(true)
}

/// Drops `stack` at the middle of the block at `pos`, with upstream's
/// `ItemSpawns` motion away from the player.
pub fn drop_at_block(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: ItemStack,
    facing: [i32; 2],
) {
    let (x, y, z) = (
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.3,
        f64::from(pos[2]) + 0.5,
    );
    let motion = [f64::from(facing[0]) * 0.15, 0.05, f64::from(facing[1]) * 0.15];
    let _ = level.spawn_item_with_motion(host, x, y, z, stack, motion, 10);
}

/// The horizontal step of a facing property value, pointing away from it.
pub fn step_back(facing: &str) -> [i32; 2] {
    match facing {
        "north" => [0, 1],
        "south" => [0, -1],
        "west" => [1, 0],
        "east" => [-1, 0],
        _ => [0, 1],
    }
}

/// Whether a hand item is consumed in this game mode: upstream's
/// `if (!player.isCreative()) stack.shrink(...)` never consumes in creative.
pub fn consumes_item(game_mode: Option<mod_api::GameMode>) -> bool {
    game_mode != Some(mod_api::GameMode::Creative)
}

/// Shrinks the clicked hand unless the player is in creative, as the display
/// and empty-container blocks do.
pub fn shrink_hand_unless_creative(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
    count: u32,
) {
    if consumes_item(player.game_mode(&*host)) {
        shrink_hand(host, player, hand, stack, count);
    }
}

/// Shrinks the stack in the player's clicked hand by `count`, writing it back.
pub fn shrink_hand(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
    count: u32,
) {
    let slot = if hand == Hand::Off {
        // Vanilla's offhand slot number.
        40u32
    } else {
        match player.selected_slot(host) {
            Some(slot) => slot as u32,
            None => return,
        }
    };
    let Some(shrunk) = stack.clone().shrink(count) else {
        let _ = player.set_inventory_slot(host, slot, None);
        return;
    };
    let _ = player.set_inventory_slot(host, slot, Some(shrunk));
}

/// Gives `stack` to `player`, dropping what does not fit at their feet.
pub fn give(host: &mut dyn ServerHost, player: PlayerRef, stack: ItemStack) {
    let _ = player.give_stack(host, stack);
}

/// Feeds a player one serving of `stack` and runs its declared consume effects,
/// as `FoodProperties` + `EffectFood.applyEatEffects` do when eating from a block.
pub fn eat(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) {
    let living = mod_api::LivingRef::new(player.entity());
    if let Some(Tag::Compound(food)) = host.item_default_component(stack.item(), "minecraft:food") {
        let nutrition = int_field(&food, "nutrition").unwrap_or(0);
        let saturation = float_field(&food, "saturation").unwrap_or(0.0);
        // The component stores saturation, while `FoodData.eat` takes the
        // modifier; upstream passes FoodProperties.saturationModifier.
        let modifier = if nutrition > 0 {
            saturation / (2.0 * nutrition as f32)
        } else {
            0.0
        };
        let _ = player.feed(host, nutrition, modifier);
    }
    // Apply every declared consume effect, one at a time, as consuming does.
    for index in 0..64 {
        match living.apply_consume_effect(host, stack, index) {
            Ok(Some(_)) => {}
            _ => break,
        }
    }
}

fn field<'a>(tag: &'a Compound, key: &str) -> Option<&'a Tag> {
    tag.get(&JavaString::from(key))
}

fn int_field(tag: &Compound, key: &str) -> Option<i32> {
    match field(tag, key) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Long(v)) => i32::try_from(*v).ok(),
        _ => None,
    }
}

fn float_field(tag: &Compound, key: &str) -> Option<f32> {
    match field(tag, key) {
        Some(Tag::Float(v)) => Some(f32::from_bits(*v)),
        Some(Tag::Double(v)) => Some(f64::from_bits(*v) as f32),
        Some(Tag::Int(v)) => Some(*v as f32),
        _ => None,
    }
}

/// Whether a `update_shape` notice takes the block away: only a lost floor
/// counts, as upstream's `facing == Direction.DOWN && !canSurvive`.
pub fn support_lost(direction: mod_api::Direction, survives: bool) -> bool {
    direction == mod_api::Direction::Down && !survives
}

/// Whether the block below `pos` supports it, upstream's
/// `level.getBlockState(pos.below()).isSolid()`. The hook's level view need not
/// expose states, so when the state or its solidity can't be read this asks
/// whether the top face is sturdy instead (a torch is not, a slab is).
pub fn supported_below(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    let below = [pos[0], pos[1] - 1, pos[2]];
    if let Some(state) = level.block_state(below)
        && let Some(solid) = level.block_states().is_solid(state)
    {
        return solid;
    }
    level
        .block_face_sturdy(below, mod_api::BlockFace::Up, mod_api::SupportType::Rigid)
        .unwrap_or(true)
}

/// The air state, `Blocks.AIR.defaultBlockState()`, from the level's block
/// metadata: an `update_shape` answer must be a real state, and the neighbour
/// that changed need not be air (a slab can replace the floor).
pub fn air_state(level: &dyn LevelHost) -> Option<BlockState> {
    let facts = level.block_states();
    let air = BlockMetadata::key(&facts, "minecraft:air")?;
    BlockMetadata::default_state(&facts, air).ok()
}

#[cfg(test)]
mod tests {
    use super::{consumes_item, support_lost};

    #[test]
    fn only_a_lost_floor_takes_the_block_away() {
        use mod_api::Direction;
        assert!(support_lost(Direction::Down, false));
        assert!(!support_lost(Direction::Down, true));
        for direction in [
            Direction::Up,
            Direction::North,
            Direction::South,
            Direction::East,
            Direction::West,
        ] {
            assert!(!support_lost(direction, false), "{direction:?}");
            assert!(!support_lost(direction, true), "{direction:?}");
        }
    }

    #[test]
    fn creative_keeps_the_hand_item() {
        assert!(!consumes_item(Some(mod_api::GameMode::Creative)));
        assert!(consumes_item(Some(mod_api::GameMode::Survival)));
        assert!(consumes_item(Some(mod_api::GameMode::Adventure)));
        assert!(consumes_item(None));
    }
}
