//! The filter slot of the smart hopper and the fluid hatch (`FilteringBehaviour`): the click that
//! sets or clears it, the filter compiled once by `create::api::filter`, and the filter's item
//! drawn on the block.
//!
//! The filter is kept in the block entity's saved data as a list of no or one stack, so that
//! merging a new one replaces the old one whole. Clients are sent the same key.

use mod_api::{
    BlockEntityRef, BlockEntitySubmitEvent, ClientHost, Compound, Direction, FluidStack, Hand,
    Host, ItemDisplayContext, ItemKey, ItemStack, LevelRef, PlayerRef, PreRemoveSideEffectsEvent,
    ServerHost, SoundSource, Tag,
};
use std::cell::RefCell;
use std::rc::Rc;

#[cfg(not(test))]
use create::api::filter::CompiledFilter;
#[cfg(test)]
use fake::CompiledFilter;

/// The key of the filter in the block entity's data, saved and sent to clients.
pub const FILTER: &str = "Filter";

/// A saved filter, compiled.
struct Kept {
    tag: Compound,
    /// None: the saved stack can't be read any more (its item is gone).
    filter: Option<Read>,
}

struct Read {
    compiled: CompiledFilter,
    item: ItemKey,
    /// The filter item itself, which comes back when the slot is changed or the block goes. None
    /// for a plain item, of which the slot only keeps a copy.
    returned: Option<ItemStack>,
}

thread_local! {
    /// Every filter this server thread compiled, by its saved stack.
    static COMPILED: RefCell<Vec<Rc<Kept>>> = const { RefCell::new(Vec::new()) };
}

/// The filter of one block, ready to test.
#[derive(Clone)]
pub struct Filter(Option<Rc<Kept>>);

/// The saved filter stack, None for an empty slot.
pub fn saved(nbt: &Compound) -> Option<&Compound> {
    match nbt.get(&FILTER.into()) {
        Some(Tag::List(list)) => match list.first() {
            Some(Tag::Compound(stack)) if !stack.is_empty() => Some(stack),
            _ => None,
        },
        _ => None,
    }
}

/// The filter's key as it is saved and sent.
pub fn tag_of(stack: Option<Compound>) -> Tag {
    Tag::List(stack.map(Tag::Compound).into_iter().collect())
}

fn known(tag: &Compound) -> Option<Rc<Kept>> {
    COMPILED.with_borrow(|all| all.iter().find(|kept| kept.tag == *tag).cloned())
}

/// The filter in `nbt`, compiled the first time it is seen.
pub fn read(host: &dyn Host, nbt: &Compound) -> Filter {
    let Some(tag) = saved(nbt) else {
        return Filter(None);
    };
    if let Some(kept) = known(tag) {
        return Filter(Some(kept));
    }
    let filter = ItemStack::from_nbt(host, tag).map(|stack| {
        let compiled = CompiledFilter::compile(host, &stack);
        Read {
            item: stack.item(),
            returned: compiled.is_filter_item().then_some(stack),
            compiled,
        }
    });
    let kept = Rc::new(Kept {
        tag: tag.clone(),
        filter,
    });
    COMPILED.with_borrow_mut(|all| all.push(kept.clone()));
    Filter(Some(kept))
}

impl Filter {
    /// Whether an item passes. No filter passes everything; one that can't be read, nothing.
    pub fn passes(&self, host: &dyn Host, stack: &ItemStack) -> bool {
        self.0.as_ref().is_none_or(|kept| {
            kept.filter
                .as_ref()
                .is_some_and(|read| read.compiled.test(host, stack))
        })
    }

    /// Whether a fluid passes, as [`Filter::passes`].
    pub fn passes_fluid(&self, host: &dyn Host, fluid: &FluidStack) -> bool {
        self.0.as_ref().is_none_or(|kept| {
            kept.filter
                .as_ref()
                .is_some_and(|read| read.compiled.test_fluid(host, fluid))
        })
    }
}

/// Whether an item passes, asked where there is no host (`can_place_item`). A plain item's filter
/// answers by the item; one of Create's filter items can't be asked there, and answers no.
pub fn passes_unhosted(nbt: &Compound, item: ItemKey) -> bool {
    let Some(tag) = saved(nbt) else {
        return true;
    };
    known(tag).is_some_and(|kept| {
        kept.filter
            .as_ref()
            .is_some_and(|read| read.returned.is_none() && read.item == item)
    })
}

/// The filter item a removed block gives back (`FilteringBehaviour.destroy`).
pub fn drop_filter(event: &mut PreRemoveSideEffectsEvent<'_>) {
    let returned = saved(event.entity.nbt())
        .and_then(known)
        .and_then(|kept| kept.filter.as_ref()?.returned.clone());
    if let Some(stack) = returned {
        let _ = event.effects.drop_slot(Some(stack));
    }
}

/// Whether the held item leaves the slot alone (`FilteringBehaviour.canShortInteract`, and the
/// clipboard, which copies settings).
pub fn keeps_filter(host: &dyn Host, held: Option<&ItemStack>) -> bool {
    held.is_some_and(|stack| {
        crate::is_wrench(host, stack)
            || matches!(
                stack.item().id(host),
                Some("create:mechanical_arm" | "create:clipboard")
            )
    })
}

/// Sets the slot to a copy of the held stack, or clears it with an empty hand
/// (`FilteringBehaviour.onShortInteract`). A filter item leaves the hand, outside creative, and
/// the one the slot held comes back.
pub fn click(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    entity: BlockEntityRef,
    hand: Hand,
    held: Option<&ItemStack>,
) -> bool {
    let creative = player.is_creative(&*host) == Some(true);
    let before = entity.data(&*host).unwrap_or_default();
    let old = read(&*host, &before)
        .0
        .and_then(|kept| kept.filter.as_ref()?.returned.clone());
    let stack = held.map(|stack| {
        let mut one = stack.clone();
        let _ = one.set_count(1);
        one
    });
    let tag = stack.as_ref().and_then(|stack| stack.to_nbt(&*host));
    if stack.is_some() && tag.is_none() {
        return false;
    }
    let after = Compound::from([(FILTER.into(), tag_of(tag))]);
    let taken = read(&*host, &after)
        .0
        .is_some_and(|kept| kept.filter.as_ref().is_some_and(|read| read.returned.is_some()));
    if taken
        && !creative
        && let (Some(held), Some(living)) = (held, host.living(player.entity()))
        && living.set_hand_item(host, hand, held.clone().shrink(1)) != Ok(true)
    {
        return false;
    }
    if entity.merge_data(host, after).is_err() {
        return false;
    }
    if let Some(old) = old {
        let has = player.with_inventory(&*host, |slots| {
            slots
                .iter()
                .any(|(_, stack)| stack.project().is_some_and(|s| s.is_stackable_with(&old)))
        }) == Some(true);
        if (!creative || !has)
            && let Ok(Some(rest)) = player.give_stack(host, old)
            && let Some([x, y, z]) = player.entity().position(&*host)
        {
            let _ = level.spawn_item(host, x, y, z, rest, 0);
        }
    }
    if let Some(pos) = entity.position(&*host) {
        level.play_sound(
            host,
            "minecraft:entity.item_frame.add_item",
            pos.map(|v| f64::from(v) + 0.5),
            SoundSource::Blocks,
            0.25,
            0.1,
            None,
        );
    }
    true
}

/// Where a filter slot is on its block, and how far from it a click still counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub at: [f64; 3],
    pub reach: f64,
    /// Turned about y, then tipped about x, as its item is drawn.
    pub yaw: f32,
    pub tip: f32,
    pub scale: f32,
}

/// `AngleHelper.horizontalAngle`: the turn about y that takes south to `facing`.
pub fn horizontal_angle(facing: Direction) -> f32 {
    match facing {
        Direction::East => 90.0,
        Direction::North => 180.0,
        Direction::West => 270.0,
        _ => 0.0,
    }
}

/// A point given in pixels on the south side, turned to `facing` about the block's middle.
fn turned(px: [f64; 3], facing: Direction) -> [f64; 3] {
    let [x, y, z] = px.map(|v| v / 16.0 - 0.5);
    let (sin, cos) = match facing {
        Direction::East => (1.0, 0.0),
        Direction::North => (0.0, -1.0),
        Direction::West => (-1.0, 0.0),
        _ => (0.0, 1.0),
    };
    [x * cos + z * sin + 0.5, y + 0.5, z * cos - x * sin + 0.5]
}

/// The smart hopper's slot on side `side` (`SmartHopperFilterSlotPositioning`): it has one on each
/// of its four sides, all showing the same filter.
pub fn hopper_slot(side: Direction) -> Option<Slot> {
    if matches!(side, Direction::Up | Direction::Down) {
        return None;
    }
    Some(Slot {
        at: turned([8.0, 13.0, 15.5], side),
        reach: 0.25,
        // `ValueBoxTransform.Sided.rotate`: a sided slot's item faces back into the block.
        yaw: horizontal_angle(side) + 180.0,
        tip: 0.0,
        scale: 0.5,
    })
}

/// The fluid hatch's slot (`HatchFilterSlot`), tipped back with the hatch's lid.
pub fn hatch_slot(facing: Direction) -> Slot {
    Slot {
        at: turned([8.0, 5.15, 9.5], facing),
        reach: 0.5 * 0.965 / 2.0,
        yaw: horizontal_angle(facing),
        tip: -45.0,
        scale: 0.5 * 0.965,
    }
}

impl Slot {
    /// Whether a click at `local`, in the block, is on the slot. A tipped slot is tested an
    /// eighth of a block lower than it is drawn (`HatchFilterSlot.testHit`).
    pub fn hit(&self, local: [f64; 3]) -> bool {
        let lower = if self.tip == 0.0 { 0.0 } else { 0.125 };
        let away = [
            local[0] - self.at[0],
            local[1] - (self.at[1] - lower),
            local[2] - self.at[2],
        ];
        away.iter().map(|v| v * v).sum::<f64>().sqrt() < self.reach
    }
}

/// Draws the filter's item on each of `slots` (`ValueBoxRenderer.renderItemIntoValueBox`: a flat
/// item at half size, pushed back a little).
pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>, slots: &[Slot]) {
    let Some(stack) = saved(event.entity.nbt()).and_then(|tag| ItemStack::from_nbt(host, tag))
    else {
        return;
    };
    let solid = host.item_uses_block_light(&stack, ItemDisplayContext::Fixed);
    let draw = &mut *event.draw;
    for slot in slots {
        let scale = slot.scale * (if solid { 1.0 } else { 0.5 } + 1.0 / 64.0);
        draw.push();
        draw.translate(slot.at.map(|v| v as f32));
        draw.rotate_about([0.0, 1.0, 0.0], slot.yaw, [0.0; 3]);
        if slot.tip != 0.0 {
            draw.rotate_about([1.0, 0.0, 0.0], slot.tip, [0.0; 3]);
        }
        draw.scale([scale; 3]);
        if !solid {
            draw.translate([0.0, 0.0, -0.15]);
        }
        draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
    draw.keep();
}

/// Create isn't linked into the unit tests: a filter there passes its own item, and
/// `create:filter` passes stone alone.
#[cfg(test)]
mod fake {
    use mod_api::{FluidStack, Host, ItemStack};

    pub struct CompiledFilter(ItemStack, bool);

    impl CompiledFilter {
        pub fn compile(host: &dyn Host, stack: &ItemStack) -> Self {
            Self(stack.clone(), stack.item().id(host) == Some("create:filter"))
        }
        pub fn is_filter_item(&self) -> bool {
            self.1
        }
        pub fn test(&self, host: &dyn Host, stack: &ItemStack) -> bool {
            if self.1 {
                stack.item().id(host) == Some("minecraft:stone")
            } else {
                self.0.same_item(stack)
            }
        }
        pub fn test_fluid(&self, host: &dyn Host, fluid: &FluidStack) -> bool {
            let id = fluid.fluid.key().and_then(|key| {
                ["minecraft:water", "minecraft:lava"]
                    .into_iter()
                    .find(|id| host.fluid_key(id) == Some(key))
            });
            self.0.item().id(host) == id.map(|id| format!("{id}_bucket")).as_deref()
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    pub fn resolve_test_items(host: &mut FakeHost) {
        // Each call replaces the whole table, which every test shares.
        let all = [
            "minecraft:stone",
            "minecraft:dirt",
            "create:filter",
            "minecraft:bucket",
            "minecraft:water_bucket",
            "minecraft:lava_bucket",
            "minecraft:iron_ingot",
            "create:iron_sheet",
            "minecraft:iron_nugget",
        ]
        .map(|id| mod_api::Identifier::parse(id).unwrap());
        host.registries.resolve_items(all).unwrap();
    }

    pub fn stack(host: &mut FakeHost, id: &str, count: u32) -> ItemStack {
        resolve_test_items(host);
        let id = mod_api::Identifier::parse(id).unwrap();
        ItemStack::new(host.item_key(&id).unwrap(), count).unwrap()
    }

    pub fn with_filter(host: &FakeHost, stack: &ItemStack) -> Compound {
        Compound::from([(FILTER.into(), tag_of(stack.to_nbt(host)))])
    }

    #[test]
    fn a_filter_passes_its_item_and_none_passes_all() {
        let mut host = FakeHost::new();
        let stone = stack(&mut host, "minecraft:stone", 1);
        let dirt = stack(&mut host, "minecraft:dirt", 1);
        let none = read(&host, &Compound::new());
        assert!(none.passes(&host, &stone) && none.passes(&host, &dirt));
        let cleared = Compound::from([(FILTER.into(), tag_of(None))]);
        assert!(read(&host, &cleared).passes(&host, &dirt));

        let nbt = with_filter(&host, &stone);
        assert!(read(&host, &nbt).passes(&host, &stone));
        assert!(!read(&host, &nbt).passes(&host, &dirt));
        assert!(passes_unhosted(&nbt, stone.item()));
        assert!(!passes_unhosted(&nbt, dirt.item()));
        assert!(passes_unhosted(&cleared, dirt.item()));
    }

    #[test]
    fn a_filter_item_is_not_taken_for_a_plain_one_without_a_host() {
        let mut host = FakeHost::new();
        let list = stack(&mut host, "create:filter", 1);
        let stone = stack(&mut host, "minecraft:stone", 1);
        let nbt = with_filter(&host, &list);
        assert!(read(&host, &nbt).passes(&host, &stone));
        assert!(!passes_unhosted(&nbt, stone.item()));
        assert!(!passes_unhosted(&nbt, list.item()));
    }

    #[test]
    fn a_filter_that_cannot_be_read_passes_nothing() {
        let mut host = FakeHost::new();
        let stone = stack(&mut host, "minecraft:stone", 1);
        let gone = Compound::from([("id".into(), Tag::String("other:gone".into()))]);
        let nbt = Compound::from([(FILTER.into(), tag_of(Some(gone)))]);
        assert!(!read(&host, &nbt).passes(&host, &stone));
        assert!(!passes_unhosted(&nbt, stone.item()));
    }

    #[test]
    fn the_hopper_takes_clicks_on_the_plate_of_every_side() {
        for (side, at) in [
            (Direction::South, [0.5, 13.0 / 16.0, 1.0]),
            (Direction::North, [0.5, 13.0 / 16.0, 0.0]),
            (Direction::East, [1.0, 13.0 / 16.0, 0.5]),
            (Direction::West, [0.0, 13.0 / 16.0, 0.5]),
        ] {
            let slot = hopper_slot(side).unwrap();
            assert!(slot.hit(at), "{side:?}");
            assert!(!slot.hit([at[0], 0.3, at[2]]), "{side:?}: the funnel");
        }
        assert_eq!(hopper_slot(Direction::Up), None);
        assert_eq!(hopper_slot(Direction::Down), None);
    }

    #[test]
    fn the_hatch_takes_clicks_on_its_lid_only() {
        // Facing north it hangs on the block to the north: its lid is south of it.
        let slot = hatch_slot(Direction::North);
        assert!((slot.at[2] - (1.0 - 9.5 / 16.0)).abs() < 1e-9);
        assert!(slot.hit([0.5, 0.25, 0.45]));
        assert!(!slot.hit([0.5, 0.9, 0.12]));
        assert!(!slot.hit([0.1, 0.2, 0.4]));
        let east = hatch_slot(Direction::East);
        assert!((east.at[0] - 9.5 / 16.0).abs() < 1e-9);
    }
}
