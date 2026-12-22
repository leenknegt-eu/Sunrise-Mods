//! Food on display: plates, small plates, bowls, large bowls and bottles.
//!
//! Upstream's `FoodBlock` (and its subclasses `PlateBlock`, `SmallPlateBlock`,
//! `BowlBlock`, `BowlFoodBlock`, `LargeBowlFoodBlock`, `BottleFoodBlock`,
//! `PlateFoodBlock`) is a block with a `facing` and a `stack_size` (1..12):
//! right-clicking with the displayed item adds one serving, right-clicking it
//! empty takes one back, shift-right-click takes all, and a wrench takes the
//! whole block when it is full. Each family then names the empty container it
//! leaves behind when its last serving goes.

use crate::{convert, util};
use mod_api::{
    BlockPart, BlockUpdateFlags, ClientHost, Host, HostBlockStates, HostSide, InteractionResult, ItemStack,
    LevelRef, Registrar, ServerHost, SoundSource, UseItemOnEvent,
    UseWithoutItemEvent,
};

/// Upstream's `DisplayRegistry.DisplayType`, as behaviour cares about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayKind {
    Plate,
    SmallPlate,
    Bowl,
    LargeBowl,
    Bottle,
    BowlFood,
    PlateFood,
}

/// One display block's behaviour.
pub struct DisplayPart {
    pub item: &'static str,
    pub kind: DisplayKind,
    pub max_stack: u8,
    pub particle: Option<mod_api::ParticleKey>,
}

/// What an interaction does, decided before either side runs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Add one serving of the displayed item.
    AddOne,
    /// Wrench the whole block: drop its block item and remove it.
    Pickup,
    /// Take one serving back.
    RemoveOne,
    /// Shift-click: take every serving back.
    RemoveAll,
}

/// `StackedDisplayBlock.addItem` / `FoodBlock.useItemOn` for the held item:
/// a wrench picks a full block up, the displayed item adds a serving, and
/// anything else is left to the item.
pub fn item_action(wrench: bool, same_item: bool, stack: i32, max_stack: u8) -> Option<Action> {
    if wrench {
        return (stack >= i32::from(max_stack)).then_some(Action::Pickup);
    }
    same_item.then_some(Action::AddOne)
}

/// `FoodBlock.useWithoutItem`: empty hand, shift takes all, otherwise one.
pub fn hand_action(sneaking: bool) -> Action {
    if sneaking { Action::RemoveAll } else { Action::RemoveOne }
}

/// The glass shape an emptied bottle keeps, `BottleVessel.forBlockName`.
/// First match wins, so milkshakes are caught before the chocolate-milk rule.
pub fn vessel_for_block(path: &str) -> &'static str {
    if path.contains("_trifle_bottle") {
        return "jar";
    }
    if path.contains("milkshake") || path.contains("custard") || path.contains("creme_brulee") {
        return "goblet";
    }
    if path.contains("cream_frosting")
        || path.contains("molasses")
        || path.contains("condensed_milk")
        || path.contains("sour_cream")
        || path.contains("vegetable_oil")
        || path.contains("vinegar")
        || path.contains("yogurt")
    {
        return "tall";
    }
    if path.contains("sugar_cane_juice") {
        return "standard";
    }
    if path.contains("_juice_bottle") || path.contains("builders_tea") {
        return "juice";
    }
    if path.contains("chocolate_bottle")
        || path.contains("chocolate_milk")
        || path.contains("fruit_smoothie")
    {
        return "mug";
    }
    "standard"
}

/// The block an emptied display leaves behind, or `None` to remove it.
/// `eaten` selects `handleLastItemEaten`'s behaviour over `handleLastItemRemoved`'s.
pub fn empty_form(kind: DisplayKind, eaten: bool) -> Option<&'static str> {
    match kind {
        // The container families hold their base block either way
        // (`ContainerFoodBlock.handleLastItemRemoved`).
        DisplayKind::Plate => Some("createfood:plate_block"),
        DisplayKind::SmallPlate => Some("createfood:small_plate_block"),
        DisplayKind::Bowl => Some("createfood:bowl_block"),
        // The food-display families leave their container only when eaten
        // (`handleLastItemEaten`); taken back by hand, the block just goes.
        DisplayKind::LargeBowl => eaten.then_some("createfood:large_bowl_block"),
        DisplayKind::Bottle => eaten.then_some("createfood:bottle_block"),
        DisplayKind::BowlFood => eaten.then_some("createfood:bowl_block"),
        DisplayKind::PlateFood => eaten.then_some("createfood:plate_block"),
    }
}

/// Registers one display block. `particles` resolves the mod's two particle
/// kinds once, so a thousand parts share them.
pub fn register(
    r: &mut dyn Registrar,
    def: &crate::content_data::DisplayDef,
    particles: &Particles,
) {
    let particle = match def.particle {
        Some("smoke") => Some(particles.smoke),
        Some("snowflake") => Some(particles.snowflake),
        _ => None,
    };
    let key = r.block_key(def.block);
    r.block_part(
        key,
        DisplayPart {
            item: def.item,
            kind: def.kind,
            max_stack: def.max_stack,
            particle,
        },
    );
}

/// The particle kinds the display blocks animate.
pub struct Particles {
    pub smoke: mod_api::ParticleKey,
    pub snowflake: mod_api::ParticleKey,
}

impl Particles {
    pub fn request(r: &mut dyn Registrar) -> Self {
        Self {
            smoke: r.particle_key("minecraft:white_smoke"),
            snowflake: r.particle_key("minecraft:snowflake"),
        }
    }
}

impl DisplayPart {
    fn item_key(&self, host: &dyn Host) -> Option<mod_api::ItemKey> {
        util::item_key(host, self.item)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for DisplayPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let product = match host {
            HostSide::Client(host) => {
                let facts = host.block_states();
                let state = event.state;
                let cur = state
                    .property(&facts, "stack_size")
                    .ok()
                    .flatten()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let same = self
                    .item_key(host)
                    .is_some_and(|key| key == stack.item());
                let wrench = util::in_tag(host, stack, "c:tools/wrench");
                match item_action(wrench, same, cur, self.max_stack) {
                    Some(Action::AddOne) if cur < i32::from(self.max_stack) => {
                        InteractionResult::Success
                    }
                    Some(Action::Pickup) => InteractionResult::Success,
                    Some(_) => InteractionResult::Fail,
                    None => {
                        let works = !wrench
                            && ItemStack::new(self.item_key(host)?, 1)
                                .is_some_and(|shown| convert::would_transform(host, click, shown, cur));
                        if works {
                            InteractionResult::Success
                        } else {
                            InteractionResult::Pass
                        }
                    }
                }
            }
            HostSide::Server(host) => {
                let level = host.level(click.dimension.key().id())?;
                let facts = host.block_states();
                let cur = event
                    .state
                    .property(&facts, "stack_size")
                    .ok()
                    .flatten()
                    .and_then(|v| v.parse::<i32>().ok())
                    .unwrap_or(0);
                let same = self.item_key(host).is_some_and(|key| key == stack.item());
                let wrench = util::in_tag(host, stack, "c:tools/wrench");
                match item_action(wrench, same, cur, self.max_stack) {
                    Some(Action::AddOne) => {
                        if cur >= i32::from(self.max_stack) {
                            return Some(InteractionResult::Fail);
                        }
                        util::set_prop(host, level, click.pos, "stack_size", &(cur + 1).to_string());
                        let Some(player) = host.player(click.player) else {
                            return Some(InteractionResult::Success);
                        };
                        util::shrink_hand_unless_creative(host, player, click.hand, stack, 1);
                        level.play_sound(
                            host,
                            "minecraft:block.item_frame.add_item",
                            centre(click.pos),
                            SoundSource::Blocks,
                            1.0,
                            1.0,
                            None,
                        );
                        return Some(InteractionResult::Success);
                    }
                    Some(Action::Pickup) => {
                        let block = event.state.block();
                        if let Some(item) = host.block_item(block) {
                            let stack = ItemStack::of(item);
                            let facing = facing(host, event.state);
                            util::drop_at_block(
                                host,
                                level,
                                click.pos,
                                stack,
                                util::step_back(&facing),
                            );
                        }
                        level.remove_block(host, click.pos, false);
                        level.play_sound(
                            host,
                            "minecraft:block.item_frame.remove_item",
                            centre(click.pos),
                            SoundSource::Blocks,
                            1.0,
                            0.8,
                            None,
                        );
                        return Some(InteractionResult::Success);
                    }
                    Some(_) => return Some(InteractionResult::Fail),
                    None => {
                        let done = !wrench
                            && ItemStack::new(self.item_key(host)?, 1).is_some_and(|shown| {
                                convert::transform(host, click, event.state, self.kind, shown, cur)
                            });
                        return Some(if done {
                            InteractionResult::Success
                        } else {
                            InteractionResult::Pass
                        });
                    }
                }
            }
        };
        Some(product)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let sneaking = match &host {
            HostSide::Client(host) => host
                .player(click.player)
                .and_then(|p| p.entity().is_shift_key_down(*host))
                == Some(true),
            HostSide::Server(host) => host
                .player(click.player)
                .and_then(|p| p.entity().is_shift_key_down(*host))
                == Some(true),
        };
        let action = hand_action(sneaking);
        // The displayed item in the offhand is added, not taken back.
        let offhand_adds = |host: &dyn Host| {
            !sneaking
                && util::stack_size(host, event.state) < i32::from(self.max_stack)
                && host
                    .player(click.player)
                    .and_then(|player| convert::in_offhand(host, player))
                    .is_some_and(|held| self.item_key(host) == Some(held.item()))
        };
        match host {
            HostSide::Client(host) if offhand_adds(&*host) => Some(InteractionResult::Pass),
            HostSide::Client(_) => Some(InteractionResult::Success),
            HostSide::Server(host) => {
                if offhand_adds(&*host) {
                    return Some(InteractionResult::Pass);
                }
                let level = host.level(click.dimension.key().id())?;
                let facts = host.block_states();
                let cur = event
                    .state
                    .property(&facts, "stack_size")
                    .ok()
                    .flatten()
                    .and_then(|v| v.parse::<i32>().ok())
                    .unwrap_or(1);
                let count = match action {
                    Action::RemoveAll => cur,
                    _ => 1,
                };
                let item = self.item_key(host)?;
                let Some(stack) = ItemStack::new(item, u32::try_from(count).unwrap_or(1)) else {
                    return Some(InteractionResult::Success);
                };
                let facing = facing(host, event.state);
                util::drop_at_block(host, level, click.pos, stack, util::step_back(&facing));
                if cur > count {
                    util::set_prop(
                        host,
                        level,
                        click.pos,
                        "stack_size",
                        &(cur - count).to_string(),
                    );
                } else {
                    revert(host, level, click.pos, event.state, self.kind, false, &facing);
                }
                level.play_sound(
                    host,
                    "minecraft:block.item_frame.remove_item",
                    centre(click.pos),
                    SoundSource::Blocks,
                    0.8,
                    0.8,
                    None,
                );
                Some(InteractionResult::Success)
            }
        }
    }

    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut mod_api::AnimateTickEvent<'_>) {
        let Some(key) = self.particle else {
            return;
        };
        let random = &mut *event.random;
        if random.next_int_bound(5) != 0 {
            return;
        }
        let pos = event.pos;
        let y = f64::from(pos.y)
            + match self.kind {
                DisplayKind::Bottle => 0.5,
                _ => 7.5 / 16.0,
            };
        let at = [
            f64::from(pos.x) + 0.5 + (random.next_double() - 0.5) * 0.25,
            y,
            f64::from(pos.z) + 0.5 + (random.next_double() - 0.5) * 0.25,
        ];
        let options = mod_api::ParticleOptions::simple(key);
        let _ = host.add_particle(&options, at, [0.0, 0.02, 0.0]);
    }

    fn analog_output(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::AnalogOutputEvent,
    ) {
        if let Some(cur) = state_prop(level.block_states(), event.state, "stack_size")
            .and_then(|v| v.parse::<i32>().ok())
        {
            event.output = cur.min(15);
        }
    }
}

/// Sets the block at `pos` to the empty container, keeping facing (and a
/// bottle's glass shape), or removes it.
pub fn revert(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: mod_api::BlockState,
    kind: DisplayKind,
    eaten: bool,
    facing: &str,
) {
    let Some(form) = empty_form(kind, eaten) else {
        level.remove_block(host, pos, false);
        return;
    };
    let Some(block) = host.block_key(form) else {
        level.remove_block(host, pos, false);
        return;
    };
    let Some(empty) = host.block_state_default(block) else {
        level.remove_block(host, pos, false);
        return;
    };
    let facts = host.block_states();
    let mut next = empty;
    if let Ok(Some(_)) = next.property(&facts, "facing")
        && let Ok(with) = next.with(&facts, "facing", facing)
    {
        next = with;
    }
    if kind == DisplayKind::Bottle
        && let Some(path) = state.block().id(host)
        && let Ok(Some(_)) = next.property(&facts, "vessel")
        && let Ok(with) = next.with(&facts, "vessel", vessel_for_block(path))
    {
        next = with;
    }
    let _ = level.set_block(
        host,
        pos,
        next,
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    );
}

/// The block's `facing` value, north when absent.
pub fn facing(host: &dyn Host, state: mod_api::BlockState) -> String {
    util::prop(host, state, "facing").unwrap_or_else(|| "north".to_owned())
}

fn centre(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

fn state_prop(facts: mod_api::BlockStates<'_>, state: mod_api::BlockState, name: &str) -> Option<String> {
    state
        .property(&facts, name)
        .ok()
        .flatten()
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrench_only_takes_a_full_block() {
        assert_eq!(item_action(true, false, 12, 12), Some(Action::Pickup));
        assert_eq!(item_action(true, false, 11, 12), None);
        assert_eq!(item_action(true, true, 12, 12), Some(Action::Pickup));
    }

    #[test]
    fn the_displayed_item_adds_a_serving() {
        assert_eq!(item_action(false, true, 1, 6), Some(Action::AddOne));
        assert_eq!(item_action(false, false, 1, 6), None);
    }

    #[test]
    fn shift_takes_everything() {
        assert_eq!(hand_action(true), Action::RemoveAll);
        assert_eq!(hand_action(false), Action::RemoveOne);
    }

    #[test]
    fn emptied_containers_keep_their_form() {
        assert_eq!(empty_form(DisplayKind::Plate, false), Some("createfood:plate_block"));
        assert_eq!(empty_form(DisplayKind::BowlFood, true), Some("createfood:bowl_block"));
        assert_eq!(empty_form(DisplayKind::BowlFood, false), None);
        assert_eq!(empty_form(DisplayKind::Bottle, true), Some("createfood:bottle_block"));
        assert_eq!(empty_form(DisplayKind::Bottle, false), None);
        assert_eq!(empty_form(DisplayKind::PlateFood, true), Some("createfood:plate_block"));
        assert_eq!(empty_form(DisplayKind::PlateFood, false), None);
    }

    #[test]
    fn vessel_names_follow_the_drink() {
        assert_eq!(vessel_for_block("cream_pie_filling_bottle"), "standard");
        assert_eq!(vessel_for_block("apple_trifle_bottle"), "jar");
        assert_eq!(vessel_for_block("chocolate_milkshake_bottle"), "goblet");
        assert_eq!(vessel_for_block("chocolate_milk_bottle"), "mug");
        assert_eq!(vessel_for_block("apple_juice_bottle"), "juice");
        assert_eq!(vessel_for_block("sugar_cane_juice_bottle"), "standard");
        assert_eq!(vessel_for_block("tomato_sauce_bottle"), "standard");
    }
}
