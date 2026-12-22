//! A machine as a click, an arm or a tick reaches it, and what they all do to one.

use mod_api::{
    BlockEntityRef, BlockMetadata as _, BlockState, Compound, HostBlockStates, Hand, HostTransaction, Identifier, ItemStack, LevelRef, PlayerRef,
    ServerHost, SoundSource, Tag,
};

pub struct Machine<'a> {
    pub host: &'a mut dyn ServerHost,
    pub level: LevelRef,
    pub pos: [i32; 3],
}

impl Machine<'_> {
    pub fn entity(&self) -> Option<BlockEntityRef> {
        self.host.block_entity(self.level, self.pos)
    }

    pub fn data(&self) -> Option<Compound> {
        self.entity()?.data(&*self.host)
    }

    pub fn slot(&self, slot: u32) -> Option<ItemStack> {
        self.entity()?.item_slot(&*self.host, slot).ok().flatten()
    }

    /// Writes one slot, with `data` beside it, or neither.
    pub fn set_slot(&mut self, slot: u32, stack: Option<ItemStack>, data: Compound) -> bool {
        let Some(entity) = self.entity() else {
            return false;
        };
        let done = self.host.transaction(|host, tx| -> Result<(), ()> {
            if entity.set_item_slot(host, tx, slot, stack) != Ok(true) {
                return Err(());
            }
            if !data.is_empty() && entity.merge_data_quiet(host, data).is_err() {
                return Err(());
            }
            Ok(())
        });
        if done.is_ok() {
            let _ = entity.set_changed(self.host);
        }
        done.is_ok()
    }

    /// Writes data and sends it to the clients.
    pub fn merge<const N: usize>(&mut self, entries: [(&str, Tag); N]) -> bool {
        let data = entries.into_iter().map(|(key, tag)| (key.into(), tag)).collect();
        self.entity()
            .is_some_and(|entity| entity.merge_data(self.host, data).is_ok())
    }

    /// A sound at the machine, its volume and pitch each a base and a random part.
    pub fn sound(&mut self, id: &str, volume: [f32; 2], pitch: [f32; 2]) {
        let mut dice = Dice::new(self.host, self.level);
        let volume = volume[0] + dice.unit() * volume[1];
        let pitch = pitch[0] + dice.unit() * pitch[1];
        let at = center(self.pos);
        self.level
            .play_sound(self.host, id, at, SoundSource::Blocks, volume, pitch, None);
    }
}

pub fn center([x, y, z]: [i32; 3]) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5]
}

/// A run of random numbers seeded by the level's, for work that reads the world as it draws.
pub struct Dice(u64);

impl Dice {
    pub fn new(host: &mut dyn ServerHost, level: LevelRef) -> Self {
        let seed = level.with_random(host, |random| random.next_long()).unwrap_or(0);
        Self(seed as u64)
    }

    #[cfg(test)]
    pub fn seeded(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number below `bound`.
    pub fn below(&mut self, bound: u32) -> u32 {
        (self.next() % u64::from(bound.max(1))) as u32
    }

    /// A number from 0 up to 1.
    pub fn unit(&mut self) -> f32 {
        self.below(1 << 24) as f32 / (1 << 24) as f32
    }
}

/// The default state of a block.
pub fn new_block(host: &dyn ServerHost, id: &str) -> Option<BlockState> {
    let key = host.block_key(id)?;
    host.block_states().default_state(key).ok()
}

pub fn new_stack(host: &dyn ServerHost, id: &str) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, 1)
}

pub fn item_id(host: &dyn mod_api::Host, stack: &ItemStack) -> String {
    stack.item().id(host).unwrap_or_default().to_owned()
}

/// One of `stack`.
pub fn one(stack: &ItemStack) -> Option<ItemStack> {
    let mut one = stack.clone();
    one.set_count(1).ok()?;
    Some(one)
}

/// `ItemStack.transmuteCopy`: one of item `id` with `stack`'s components.
pub fn transmuted(host: &dyn ServerHost, stack: &ItemStack, id: &str) -> Option<ItemStack> {
    let mut out = new_stack(host, id)?;
    if let Some(components) = stack.components() {
        out.apply_components(components.as_nbt()).ok()?;
    }
    Some(out)
}

/// Gives a player a stack; what has no room falls at the block.
pub fn give(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], to: PlayerRef, stack: ItemStack) {
    let left = match to.give_stack(host, stack.clone()) {
        Ok(left) => left,
        Err(_) => Some(stack),
    };
    if let Some(left) = left {
        let _ = level.pop_resource(host, pos, left);
    }
}

pub fn held(host: &dyn ServerHost, player: PlayerRef, hand: Hand) -> Option<ItemStack> {
    host.living(player.entity())?
        .with_hand_item(host, hand, |stack| stack.project())
        .flatten()
}

/// Takes `count` of what a player holds; `true` when they had it, or need not give it.
#[must_use]
pub fn take_held(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, count: u32) -> bool {
    if player.has_infinite_materials(&*host) == Some(true) {
        return true;
    }
    let Some(stack) = held(&*host, player, hand).filter(|stack| stack.count() >= count) else {
        return false;
    };
    host.living(player.entity())
        .is_some_and(|living| living.set_hand_item(host, hand, stack.shrink(count)) == Ok(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dice_stay_in_their_bounds() {
        let mut dice = Dice::seeded(7);
        let mut seen = [false; 6];
        for _ in 0..200 {
            seen[dice.below(6) as usize] = true;
            assert!((0.0..1.0).contains(&dice.unit()));
        }
        assert_eq!(seen, [true; 6]);
        assert_eq!(dice.below(0), 0);
    }
}
