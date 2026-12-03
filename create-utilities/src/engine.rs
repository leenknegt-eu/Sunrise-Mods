//! Pure Rust rules for Create Utilities (no game types, unit-tested directly).

use std::collections::HashMap;

/// Frequency-linked Void Network state shared across Void Motors, Void Chests, Void Tanks, and Void Batteries.
#[derive(Debug, Default)]
pub struct VoidNetwork {
    pub block_channel: HashMap<(String, [i32; 3]), u8>,
    pub channel_rpm: HashMap<u8, f32>,
    pub channel_items: HashMap<u8, Vec<(String, u32)>>,
}

impl VoidNetwork {
    pub fn channel_of(&self, dim: &str, pos: [i32; 3]) -> u8 {
        self.block_channel
            .get(&(dim.to_owned(), pos))
            .copied()
            .unwrap_or(0)
    }

    pub fn cycle_channel(&mut self, dim: &str, pos: [i32; 3]) -> u8 {
        let entry = self.block_channel.entry((dim.to_owned(), pos)).or_insert(0);
        *entry = (*entry + 1) % 16;
        *entry
    }

    pub fn store_item(&mut self, channel: u8, item_id: &str, count: u32) {
        let list = self.channel_items.entry(channel).or_default();
        if let Some((_, c)) = list.iter_mut().find(|(id, _)| id == item_id) {
            *c = c.saturating_add(count);
        } else {
            list.push((item_id.to_owned(), count));
        }
    }

    pub fn take_item(&mut self, channel: u8) -> Option<(String, u32)> {
        // A stack at a time: the rest stays.
        let list = self.channel_items.get_mut(&channel)?;
        let (id, count) = list.last_mut()?;
        let taken = (*count).min(64);
        let out = (id.clone(), taken);
        *count -= taken;
        if *count == 0 {
            list.pop();
        }
        Some(out)
    }

    pub fn clear(&mut self) {
        self.block_channel.clear();
        self.channel_rpm.clear();
        self.channel_items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_void_chests_by_frequency_channel_across_dimensions() {
        let mut net = VoidNetwork::default();
        let ch = net.cycle_channel("minecraft:overworld", [0, 64, 0]);
        assert_eq!(ch, 1);
        net.store_item(ch, "minecraft:diamond", 4);
        assert_eq!(net.take_item(1), Some(("minecraft:diamond".to_owned(), 4)));
        assert_eq!(net.take_item(1), None);
    }
}
