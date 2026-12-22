//! The inventory bridge's two filter slots (`SidedFilteringBehaviour`): the click that sets or
//! clears one, the filter compiled once by `create::api::filter`, and the filter's item drawn on
//! the block.
//!
//! A filter is kept in the block entity's saved data as a list of no or one stack, so that
//! merging a new one replaces the old one whole. Clients are sent the same key.

use mod_api::{
    BlockEntityRef, BlockEntitySubmitEvent, ClientHost, Compound, Hand,
    Host, ItemDisplayContext, ItemStack, LevelRef, PlayerRef, PreRemoveSideEffectsEvent,
    ServerHost, SoundSource, Tag,
};
use std::cell::RefCell;
use std::rc::Rc;

#[cfg(not(test))]
use create::api::filter::CompiledFilter;
#[cfg(test)]
use fake::CompiledFilter;

/// A saved filter, compiled.
struct Kept {
    tag: Compound,
    /// None: the saved stack can't be read any more (its item is gone).
    filter: Option<Read>,
}

struct Read {
    compiled: CompiledFilter,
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
pub fn saved<'a>(nbt: &'a Compound, key: &str) -> Option<&'a Compound> {
    match nbt.get(&key.into()) {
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

/// The filter under `key` in `nbt`, compiled the first time it is seen.
pub fn read(host: &dyn Host, nbt: &Compound, key: &str) -> Filter {
    let Some(tag) = saved(nbt, key) else {
        return Filter(None);
    };
    if let Some(kept) = known(tag) {
        return Filter(Some(kept));
    }
    let filter = ItemStack::from_nbt(host, tag).map(|stack| {
        let compiled = CompiledFilter::compile(host, &stack);
        Read {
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

    /// Whether the slot is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }
}

/// The filter item a removed block gives back (`FilteringBehaviour.destroy`).
pub fn drop_filter(event: &mut PreRemoveSideEffectsEvent<'_>, key: &str) {
    let returned = saved(event.entity.nbt(), key)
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
        stack.item().id(host).is_some_and(|id| {
            crate::clicks::is_wrench(id)
                || matches!(id, "create:mechanical_arm" | "create:clipboard")
        })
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
    key: &str,
    hand: Hand,
    held: Option<&ItemStack>,
) -> bool {
    let creative = player.is_creative(&*host) == Some(true);
    let before = entity.data(&*host).unwrap_or_default();
    let old = read(&*host, &before, key)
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
    let after = Compound::from([(key.into(), tag_of(tag))]);
    let taken = read(&*host, &after, key)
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
            slots.iter().any(|(_, stack)| stack.project().is_some_and(|s| s.is_stackable_with(&old)))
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

/// Where a filter slot is on its block, and how its item is turned: about y, then x, then z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub at: [f64; 3],
    pub yaw: f32,
    pub tip: f32,
    pub roll: f32,
}

impl Slot {
    /// Whether a click at `local`, in the block, is on the slot (`ValueBoxTransform.testHit`).
    pub fn hit(&self, local: [f64; 3]) -> bool {
        let away: f64 = (0..3).map(|i| (local[i] - self.at[i]).powi(2)).sum();
        away.sqrt() < 0.25
    }
}

/// Draws the item of the filter under `key` on `slot` (`ValueBoxRenderer.renderItemIntoValueBox`:
/// a flat item at half size, pushed back a little). True when there is one.
pub fn draw(
    host: &dyn ClientHost,
    event: &mut BlockEntitySubmitEvent<'_>,
    key: &str,
    slot: Slot,
) -> bool {
    let Some(stack) = saved(event.entity.nbt(), key).and_then(|tag| ItemStack::from_nbt(host, tag))
    else {
        return false;
    };
    let solid = host.item_uses_block_light(&stack, ItemDisplayContext::Fixed);
    let draw = &mut *event.draw;
    let scale = 0.5 * (if solid { 1.0 } else { 0.5 } + 1.0 / 64.0);
    draw.push();
    draw.translate(slot.at.map(|v| v as f32));
    draw.rotate_about([0.0, 1.0, 0.0], slot.yaw, [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], slot.tip, [0.0; 3]);
    draw.rotate_about([0.0, 0.0, 1.0], slot.roll, [0.0; 3]);
    draw.scale([scale; 3]);
    if !solid {
        draw.translate([0.0, 0.0, -0.15]);
    }
    draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
    draw.pop();
    true
}

/// Create isn't linked into the unit tests: a filter there passes its own item, and
/// `create:filter` passes stone alone.
#[cfg(test)]
mod fake {
    use mod_api::{Host, ItemStack};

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
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use mod_api::testing::FakeHost;

    pub fn stack(host: &mut FakeHost, id: &str, count: u32) -> ItemStack {
        // Each call replaces the whole table, which every test shares.
        let all = ["minecraft:stone", "minecraft:dirt", "create:filter"]
            .map(|id| mod_api::Identifier::parse(id).unwrap());
        host.registries.resolve_items(all).unwrap();
        let key = (host as &dyn mod_api::Host).item_key(&mod_api::Identifier::parse(id).unwrap());
        ItemStack::new(key.unwrap(), count).unwrap()
    }

    pub fn with_filter(host: &FakeHost, key: &str, stack: &ItemStack) -> Compound {
        Compound::from([(key.into(), tag_of(stack.to_nbt(host)))])
    }

    #[test]
    fn a_filter_passes_its_item_and_none_passes_all() {
        let mut host = FakeHost::new();
        let stone = stack(&mut host, "minecraft:stone", 1);
        let dirt = stack(&mut host, "minecraft:dirt", 1);
        let none = read(&host, &Compound::new(), "Filter");
        assert!(none.is_empty() && none.passes(&host, &stone));
        let cleared = Compound::from([("Filter".into(), tag_of(None))]);
        assert!(read(&host, &cleared, "Filter").is_empty());

        let nbt = with_filter(&host, "Filter", &stone);
        let filter = read(&host, &nbt, "Filter");
        assert!(filter.passes(&host, &stone) && !filter.passes(&host, &dirt));
        assert!(read(&host, &nbt, "Other").is_empty());
        let list = stack(&mut host, "create:filter", 1);
        let nbt = with_filter(&host, "Filter", &list);
        assert!(read(&host, &nbt, "Filter").passes(&host, &stone));
    }

    #[test]
    fn a_filter_that_cannot_be_read_passes_nothing() {
        let mut host = FakeHost::new();
        let stone = stack(&mut host, "minecraft:stone", 1);
        let gone = Compound::from([("id".into(), Tag::String("other:gone".into()))]);
        let nbt = Compound::from([("Filter".into(), tag_of(Some(gone)))]);
        assert!(!read(&host, &nbt, "Filter").passes(&host, &stone));
    }
}
