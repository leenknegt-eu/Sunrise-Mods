//! Pure Rust rules for Create Utilities (owner-scoped wireless Void Chest, Battery, Tank, Motor,
//! L-Shaped Gearbox orientation, and 3-item Frequency keys).

use mod_api::Direction;
use std::collections::{HashMap, HashSet};

pub const CHANNELS: usize = 16;
/// Void Battery wireless channel capacity (FE), matching upstream default (200,000 FE).
pub const VOID_BATTERY_CAPACITY: u64 = 200_000;
/// Void Tank wireless channel capacity (mB, 32 buckets).
pub const VOID_TANK_CAPACITY_MB: u32 = 32_000;

/// Channel identifier: either a legacy wrench-cycled index (`0..16`) or a 3-item frequency tuple.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChannelKey {
    Indexed(u8),
    Frequency([String; 3]),
}

impl Default for ChannelKey {
    fn default() -> Self {
        Self::Indexed(0)
    }
}

impl ChannelKey {
    pub fn display_label(&self) -> String {
        match self {
            Self::Indexed(i) => format!("#{i}"),
            Self::Frequency([a, b, c]) => {
                fn short(s: &str) -> &str {
                    if s.is_empty() {
                        "-"
                    } else {
                        s.split_once(':').map_or(s, |(_, p)| p)
                    }
                }
                format!("[{}, {}, {}]", short(a), short(b), short(c))
            }
        }
    }

    pub fn from_frequency(slots: [String; 3]) -> Self {
        if slots.iter().all(|s| s.is_empty()) {
            Self::Indexed(0)
        } else {
            Self::Frequency(slots)
        }
    }

    pub fn as_frequency(&self) -> [String; 3] {
        match self {
            Self::Frequency(s) => s.clone(),
            Self::Indexed(_) => [String::new(), String::new(), String::new()],
        }
    }
}

/// Every wireless pool is keyed by `(Option<OwnerUuid>, ChannelKey)` so private channels cannot
/// be hijacked by public blocks or other players.
pub type ScopedChannel = (Option<u128>, ChannelKey);

/// Whether `item` is a bucket of a fluid, not of a mob, milk or powder snow: those hold no fluid
/// a tank could store, and emptying one into a tank would delete it.
pub fn is_fluid_bucket(item: &str) -> bool {
    item.ends_with("_bucket")
        && !matches!(
            item,
            "minecraft:bucket"
                | "minecraft:milk_bucket"
                | "minecraft:powder_snow_bucket"
                | "minecraft:cod_bucket"
                | "minecraft:salmon_bucket"
                | "minecraft:pufferfish_bucket"
                | "minecraft:tropical_fish_bucket"
                | "minecraft:axolotl_bucket"
                | "minecraft:tadpole_bucket"
        )
}

/// Stored fluid in a wireless Void Tank channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FluidSlot {
    /// Bucket item ID representing the fluid (e.g. `minecraft:water_bucket`).
    pub bucket_item: String,
    pub amount_mb: u32,
}

impl FluidSlot {
    /// Fluid registry ID corresponding to `bucket_item` (e.g. `minecraft:water`).
    pub fn fluid_id(&self) -> Option<&str> {
        if self.amount_mb == 0 || self.bucket_item.is_empty() {
            return None;
        }
        Some(self.bucket_item.trim_end_matches("_bucket"))
    }

    pub fn set_from_fluid(&mut self, fluid_id: Option<&str>, amount_mb: u32) {
        let clamped = amount_mb.min(VOID_TANK_CAPACITY_MB);
        match fluid_id {
            Some(fid) if clamped > 0 && fid != "minecraft:empty" => {
                self.bucket_item = if fid.ends_with("_bucket") {
                    fid.to_owned()
                } else {
                    format!("{fid}_bucket")
                };
                self.amount_mb = clamped;
            }
            _ => {
                self.bucket_item.clear();
                self.amount_mb = 0;
            }
        }
    }

    pub fn insert_bucket(&mut self, bucket_item: &str) -> bool {
        if !is_fluid_bucket(bucket_item) {
            return false;
        }
        if self.amount_mb == 0 || self.bucket_item.is_empty() {
            self.bucket_item = bucket_item.to_owned();
            self.amount_mb = 1000;
            true
        } else if self.bucket_item == bucket_item && self.amount_mb + 1000 <= VOID_TANK_CAPACITY_MB
        {
            self.amount_mb += 1000;
            true
        } else {
            false
        }
    }

    pub fn extract_bucket(&mut self) -> Option<String> {
        if self.amount_mb < 1000 || self.bucket_item.is_empty() {
            return None;
        }
        self.amount_mb -= 1000;
        let out = self.bucket_item.clone();
        if self.amount_mb == 0 {
            self.bucket_item.clear();
        }
        Some(out)
    }
}

#[derive(Debug, Clone, Default)]
pub struct MotorChannel {
    pub rpm: f32,
    pub driver: Option<(String, [i32; 3])>,
    pub sender_avail_su: f32,
    pub receiver_demand_su: HashMap<(String, [i32; 3]), f32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MotorSyncResult {
    pub out_rpm: f32,
    pub out_cap: f32,
    pub sender_impact: f32,
    pub needs_refresh: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MotorCache {
    pub out_rpm: f32,
    pub out_cap: f32,
    pub sender_impact: f32,
}

/// Which channel + owner each void block has, plus owner-scoped wireless pools.
#[derive(Debug, Default)]
pub struct VoidNetwork {
    pub block_channel: HashMap<(String, [i32; 3]), ChannelKey>,
    /// Optional private owner UUID for a placed Void block (set via sneak+wrench).
    pub block_owner: HashMap<(String, [i32; 3]), u128>,
    /// Tracked placed Void Battery positions per dimension for tick sync with Sunrise `ENERGY`.
    pub batteries: HashMap<(String, [i32; 3]), u64>,
    /// Tracked placed Void Tank positions per dimension `(last_fluid_id, last_amount_mb)` for `FLUIDS` sync.
    pub tanks: HashMap<(String, [i32; 3]), (Option<String>, u32)>,
    /// Tracked placed Void Motor positions per dimension -> last published kinetic outputs/impact.
    pub motors: HashMap<(String, [i32; 3]), MotorCache>,
    /// Motors loaded from disk whose `OutRpm` / `SenderImpact` NBT must be refreshed on first tick.
    pub motor_needs_reset: HashSet<(String, [i32; 3])>,
    /// Shared wireless energy per `(Option<owner>, channel)`.
    pub battery_energy: HashMap<ScopedChannel, u64>,
    /// Shared wireless fluid per `(Option<owner>, channel)`.
    pub tank_fluids: HashMap<ScopedChannel, FluidSlot>,
    /// Shared wireless rotational state per `(Option<owner>, channel)`.
    pub motor_channels: HashMap<ScopedChannel, MotorChannel>,
}

impl VoidNetwork {
    pub fn channel_of(&self, dim: &str, pos: [i32; 3]) -> ChannelKey {
        self.block_channel
            .get(&(dim.to_owned(), pos))
            .cloned()
            .unwrap_or_default()
    }

    pub fn owner_of(&self, dim: &str, pos: [i32; 3]) -> Option<u128> {
        self.block_owner.get(&(dim.to_owned(), pos)).copied()
    }

    pub fn scoped_channel_of(&self, dim: &str, pos: [i32; 3]) -> ScopedChannel {
        (self.owner_of(dim, pos), self.channel_of(dim, pos))
    }

    pub fn cycle_channel_key(&mut self, dim: &str, pos: [i32; 3]) -> ChannelKey {
        let key = (dim.to_owned(), pos);
        let next = match self.block_channel.get(&key) {
            Some(ChannelKey::Indexed(i)) => ChannelKey::Indexed((i + 1) % (CHANNELS as u8)),
            Some(ChannelKey::Frequency(_)) => ChannelKey::Indexed(0),
            None => ChannelKey::Indexed(1),
        };
        self.block_channel.insert(key, next.clone());
        next
    }

    /// Toggle private ownership for `player_uuid` on the Void block at `(dim, pos)`.
    /// Returns `Some(true)` if now private to `player_uuid`, `Some(false)` if now public, `None` if owned by someone else.
    pub fn toggle_owner(&mut self, dim: &str, pos: [i32; 3], player_uuid: u128) -> Option<bool> {
        let key = (dim.to_owned(), pos);
        match self.block_owner.get(&key).copied() {
            Some(owner) if owner == player_uuid => {
                self.block_owner.remove(&key);
                Some(false)
            }
            Some(_) => None,
            None => {
                self.block_owner.insert(key, player_uuid);
                Some(true)
            }
        }
    }

    pub fn can_access(&self, dim: &str, pos: [i32; 3], player_uuid: u128) -> bool {
        self.block_owner
            .get(&(dim.to_owned(), pos))
            .is_none_or(|&owner| owner == player_uuid)
    }

    /// Apply a delta observed on a placed Void Battery's local Sunrise `ENERGY` buffer to its scoped channel.
    pub fn sync_battery(&mut self, dim: &str, pos: [i32; 3], local_buffer: u64) -> u64 {
        let ch = self.scoped_channel_of(dim, pos);
        let key = (dim.to_owned(), pos);
        let pool = self.battery_energy.get(&ch).copied().unwrap_or(0);
        let prev = self.batteries.get(&key).copied().unwrap_or(pool);
        let delta = (local_buffer as i128) - (prev as i128);
        let next_ch = ((pool as i128) + delta).clamp(0, VOID_BATTERY_CAPACITY as i128) as u64;
        if next_ch == 0 {
            self.battery_energy.remove(&ch);
        } else {
            self.battery_energy.insert(ch, next_ch);
        }
        self.batteries.insert(key, next_ch);
        next_ch
    }

    /// Safely switch a Void Battery's channel or frequency without carrying over the old channel's
    /// local FE buffer into the new channel. Commits `local_buffer` to the old channel first, then
    /// returns the new channel's energy so the caller updates the live `ENERGY` buffer immediately.
    pub fn switch_battery_channel(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        local_buffer: u64,
        next_key: ChannelKey,
    ) -> u64 {
        self.sync_battery(dim, pos, local_buffer);
        self.block_channel.insert((dim.to_owned(), pos), next_key);
        let new_ch = self.scoped_channel_of(dim, pos);
        let new_fe = self.battery_energy.get(&new_ch).copied().unwrap_or(0);
        self.batteries.insert((dim.to_owned(), pos), new_fe);
        new_fe
    }

    /// Safely switch a Void Battery's owner (`None <-> Some(uuid)`) without FE duplication.
    pub fn toggle_battery_owner(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        local_buffer: u64,
        player_uuid: u128,
    ) -> Option<(bool, u64)> {
        self.sync_battery(dim, pos, local_buffer);
        let private = self.toggle_owner(dim, pos, player_uuid)?;
        let new_ch = self.scoped_channel_of(dim, pos);
        let new_fe = self.battery_energy.get(&new_ch).copied().unwrap_or(0);
        self.batteries.insert((dim.to_owned(), pos), new_fe);
        Some((private, new_fe))
    }

    /// Apply a delta observed on a placed Void Tank's local Sunrise `FLUIDS` tank to its scoped channel.
    pub fn sync_tank(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        local_fluid: Option<String>,
        local_mb: u32,
    ) -> (Option<String>, u32) {
        let ch = self.scoped_channel_of(dim, pos);
        let key = (dim.to_owned(), pos);
        let cur_slot = self.tank_fluids.entry(ch.clone()).or_default();
        let prev = self.tanks.get(&key).cloned().unwrap_or_else(|| {
            (
                cur_slot.fluid_id().map(str::to_owned),
                cur_slot.amount_mb,
            )
        });
        if (local_fluid.as_deref(), local_mb) != (prev.0.as_deref(), prev.1) {
            let cur_fluid = cur_slot.fluid_id().map(str::to_owned);
            let cur_mb = cur_slot.amount_mb;
            if cur_mb == 0 || cur_fluid == local_fluid || local_mb < prev.1 {
                let delta = (local_mb as i64) - (prev.1 as i64);
                let next_mb = ((cur_mb as i64) + delta).clamp(0, VOID_TANK_CAPACITY_MB as i64) as u32;
                let next_fluid = if next_mb == 0 {
                    None
                } else {
                    local_fluid.or(cur_fluid)
                };
                cur_slot.set_from_fluid(next_fluid.as_deref(), next_mb);
            }
        }
        let synced = (
            cur_slot.fluid_id().map(str::to_owned),
            cur_slot.amount_mb,
        );
        if cur_slot.amount_mb == 0 {
            self.tank_fluids.remove(&ch);
        }
        self.tanks.insert(key, synced.clone());
        synced
    }

    /// Safely switch a Void Tank's channel or frequency without duplicating the old channel's fluid.
    pub fn switch_tank_channel(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        local_fluid: Option<String>,
        local_mb: u32,
        next_key: ChannelKey,
    ) -> (Option<String>, u32) {
        self.sync_tank(dim, pos, local_fluid, local_mb);
        self.block_channel.insert((dim.to_owned(), pos), next_key);
        let new_ch = self.scoped_channel_of(dim, pos);
        let synced = self
            .tank_fluids
            .get(&new_ch)
            .map(|s| (s.fluid_id().map(str::to_owned), s.amount_mb))
            .unwrap_or((None, 0));
        self.tanks.insert((dim.to_owned(), pos), synced.clone());
        synced
    }

    /// Safely switch a Void Tank's owner (`None <-> Some(uuid)`) without fluid duplication.
    pub fn toggle_tank_owner(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        local_fluid: Option<String>,
        local_mb: u32,
        player_uuid: u128,
    ) -> Option<(bool, (Option<String>, u32))> {
        self.sync_tank(dim, pos, local_fluid, local_mb);
        let private = self.toggle_owner(dim, pos, player_uuid)?;
        let new_ch = self.scoped_channel_of(dim, pos);
        let synced = self
            .tank_fluids
            .get(&new_ch)
            .map(|s| (s.fluid_id().map(str::to_owned), s.amount_mb))
            .unwrap_or((None, 0));
        self.tanks.insert((dim.to_owned(), pos), synced.clone());
        Some((private, synced))
    }

    /// Update a Void Motor's input/output role and stress coupling on its scoped channel.
    pub fn sync_motor(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        observed_input_rpm: f32,
        theoretical_input_rpm: f32,
        sender_avail_su: f32,
        receiver_applied_su: f32,
    ) -> MotorSyncResult {
        let ch = self.scoped_channel_of(dim, pos);
        let key = (dim.to_owned(), pos);
        let prev = self.motors.get(&key).copied().unwrap_or_default();
        let force_reset = self.motor_needs_reset.remove(&key);

        let entry = self.motor_channels.entry(ch.clone()).or_default();
        let is_driver = entry.driver.as_ref() == Some(&key);
        let has_other_driver = entry.driver.is_some() && !is_driver;

        if is_driver {
            if theoretical_input_rpm.abs() < 0.5 {
                entry.driver = None;
                entry.rpm = 0.0;
                entry.sender_avail_su = 0.0;
            } else {
                entry.rpm = observed_input_rpm;
                entry.sender_avail_su = sender_avail_su.max(0.0);
            }
        } else if !has_other_driver
            && theoretical_input_rpm.abs() >= 0.5
            && prev.out_rpm.abs() < 0.5
        {
            entry.driver = Some(key.clone());
            entry.rpm = observed_input_rpm;
            entry.sender_avail_su = sender_avail_su.max(0.0);
            entry.receiver_demand_su.remove(&key);
        }

        let is_now_driver = entry.driver.as_ref() == Some(&key);
        let (desired_out, desired_cap, desired_impact) = if is_now_driver {
            let total_demand_su: f32 = entry.receiver_demand_su.values().sum();
            let impact = if theoretical_input_rpm.abs() >= 0.5 && total_demand_su > 0.0 {
                total_demand_su / theoretical_input_rpm.abs()
            } else {
                0.0
            };
            (0.0, 0.0, impact)
        } else {
            let out_rpm = entry.rpm;
            if out_rpm.abs() >= 0.5 {
                entry
                    .receiver_demand_su
                    .insert(key.clone(), receiver_applied_su.max(0.0));
                let cap = entry.sender_avail_su / out_rpm.abs();
                (out_rpm, cap, 0.0)
            } else {
                // Keep demand while sender is overstressed (`driver.is_some()`), clear when no driver.
                if entry.driver.is_none() {
                    entry.receiver_demand_su.remove(&key);
                } else {
                    entry
                        .receiver_demand_su
                        .insert(key.clone(), receiver_applied_su.max(0.0));
                }
                (0.0, 0.0, 0.0)
            }
        };

        let changed = force_reset
            || (desired_out - prev.out_rpm).abs() > 0.25
            || (desired_cap - prev.out_cap).abs() > 0.25
            || (desired_impact - prev.sender_impact).abs() > 0.25;

        let next_cache = MotorCache {
            out_rpm: desired_out,
            out_cap: desired_cap,
            sender_impact: desired_impact,
        };
        self.motors.insert(key, next_cache);

        MotorSyncResult {
            out_rpm: desired_out,
            out_cap: desired_cap,
            sender_impact: desired_impact,
            needs_refresh: changed,
        }
    }

    pub fn remove_motor(&mut self, dim: &str, pos: [i32; 3]) {
        let key = (dim.to_owned(), pos);
        self.motors.remove(&key);
        self.motor_needs_reset.remove(&key);
        for entry in self.motor_channels.values_mut() {
            if entry.driver.as_ref() == Some(&key) {
                entry.driver = None;
                entry.rpm = 0.0;
                entry.sender_avail_su = 0.0;
            }
            entry.receiver_demand_su.remove(&key);
        }
    }

    pub fn clear(&mut self) {
        self.block_channel.clear();
        self.block_owner.clear();
        self.batteries.clear();
        self.tanks.clear();
        self.motors.clear();
        self.motor_needs_reset.clear();
        self.battery_energy.clear();
        self.tank_fluids.clear();
        self.motor_channels.clear();
    }
}

/// Maps `LShapedGearboxBlock`'s primary `facing` + local `facing_2` (`up`/`down`/`east`/`west`)
/// to the world-space second shaft `Direction` perpendicular to `facing`.
pub fn lshaped_second_face(facing: Direction, facing_2: &str) -> Direction {
    match facing_2 {
        "up" => Direction::Up,
        "down" => Direction::Down,
        "east" => match facing {
            Direction::North => Direction::East,
            Direction::East => Direction::South,
            Direction::South => Direction::West,
            _ => Direction::North,
        },
        "west" => match facing {
            Direction::North => Direction::West,
            Direction::East => Direction::North,
            Direction::South => Direction::East,
            _ => Direction::South,
        },
        _ => Direction::Down,
    }
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

pub fn cycle_lshaped_facing_2(facing_2: &str) -> &'static str {
    match facing_2 {
        "down" => "west",
        "west" => "up",
        "up" => "east",
        _ => "down",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_cycles_through_sixteen_channels() {
        let mut net = VoidNetwork::default();
        let pos = [0, 64, 0];
        assert_eq!(net.channel_of("minecraft:overworld", pos), ChannelKey::Indexed(0));
        for _ in 0..15 {
            net.cycle_channel_key("minecraft:overworld", pos);
        }
        assert_eq!(
            net.channel_of("minecraft:overworld", pos),
            ChannelKey::Indexed(15)
        );
        assert_eq!(
            net.cycle_channel_key("minecraft:overworld", pos),
            ChannelKey::Indexed(0)
        );
        assert_eq!(
            net.channel_of("minecraft:the_nether", pos),
            ChannelKey::Indexed(0)
        );
    }

    #[test]
    fn only_fluid_buckets_fill_a_tank() {
        let mut slot = FluidSlot::default();
        for no in [
            "minecraft:bucket",
            "minecraft:milk_bucket",
            "minecraft:cod_bucket",
            "minecraft:axolotl_bucket",
            "minecraft:powder_snow_bucket",
        ] {
            assert!(!slot.insert_bucket(no), "{no}");
        }
        assert_eq!(slot, FluidSlot::default());
        assert!(slot.insert_bucket("minecraft:lava_bucket"));
        assert!(!slot.insert_bucket("minecraft:water_bucket"));
    }

    #[test]
    fn placing_a_fresh_battery_or_tank_keeps_the_channel_pool() {
        let dim = "minecraft:overworld";
        let mut net = VoidNetwork::default();
        // The channel holds 150,000 FE and 20,000 mB of water, placed from elsewhere.
        net.battery_energy.insert((None, ChannelKey::Indexed(0)), 150_000);
        net.tank_fluids.insert(
            (None, ChannelKey::Indexed(0)),
            FluidSlot {
                bucket_item: "minecraft:water_bucket".into(),
                amount_mb: 20_000,
            },
        );
        // A new block starts empty (what `block_changed` records), then syncs once.
        let (b, t) = ([5, 64, 5], [6, 64, 5]);
        net.batteries.insert((dim.to_owned(), b), 0);
        net.tanks.insert((dim.to_owned(), t), (None, 0));
        assert_eq!(net.sync_battery(dim, b, 0), 150_000);
        assert_eq!(
            net.battery_energy.get(&(None, ChannelKey::Indexed(0))).copied(),
            Some(150_000)
        );
        let (fluid, mb) = net.sync_tank(dim, t, None, 0);
        assert_eq!((fluid.as_deref(), mb), (Some("minecraft:water"), 20_000));
        // Its live buffer now holds the pool; a second sync with those contents changes nothing.
        assert_eq!(net.sync_battery(dim, b, 150_000), 150_000);
    }

    #[test]
    fn zero_fe_and_fluid_duplication_on_channel_switch() {
        let mut net = VoidNetwork::default();
        let pos = [0, 64, 0];
        // Charge channel 0 battery to 200,000 FE
        assert_eq!(
            net.sync_battery("minecraft:overworld", pos, 200_000),
            200_000
        );
        // Switch battery to channel 1: local buffer MUST drop to 0 (new channel's amount)
        let after_switch = net.switch_battery_channel(
            "minecraft:overworld",
            pos,
            200_000,
            ChannelKey::Indexed(1),
        );
        assert_eq!(after_switch, 0);
        // Channel 0 keeps 200,000 FE, channel 1 stays 0 FE!
        assert_eq!(
            net.battery_energy.get(&(None, ChannelKey::Indexed(0))).copied(),
            Some(200_000)
        );
        assert_eq!(
            net.battery_energy.get(&(None, ChannelKey::Indexed(1))).copied(),
            None
        );

        // Next tick with synced local buffer (0 FE) does NOT invent 200,000 FE in channel 1
        assert_eq!(net.sync_battery("minecraft:overworld", pos, after_switch), 0);
        assert_eq!(
            net.battery_energy.get(&(None, ChannelKey::Indexed(1))).copied(),
            None
        );

        // Same test for Void Tank: 32,000 mB water on channel 0 -> switch to channel 1
        let tank_pos = [2, 64, 0];
        let (f, mb) = net.sync_tank(
            "minecraft:overworld",
            tank_pos,
            Some("minecraft:water".into()),
            32_000,
        );
        assert_eq!((f.as_deref(), mb), (Some("minecraft:water"), 32_000));
        let (new_f, new_mb) = net.switch_tank_channel(
            "minecraft:overworld",
            tank_pos,
            Some("minecraft:water".into()),
            32_000,
            ChannelKey::Indexed(1),
        );
        assert_eq!((new_f, new_mb), (None, 0));
        assert_eq!(
            net.tank_fluids
                .get(&(None, ChannelKey::Indexed(0)))
                .map(|s| s.amount_mb),
            Some(32_000)
        );
        assert!(
            !net.tank_fluids
                .contains_key(&(None, ChannelKey::Indexed(1)))
        );
    }

    #[test]
    fn private_channels_are_scoped_by_owner_uuid() {
        let mut net = VoidNetwork::default();
        let p1_bat = [0, 64, 0];
        let p2_bat = [10, 64, 0];
        let pub_bat = [20, 64, 0];

        // Player 1 locks battery on channel 0 and inserts 50,000 FE
        assert_eq!(net.toggle_owner("minecraft:overworld", p1_bat, 111), Some(true));
        assert_eq!(net.sync_battery("minecraft:overworld", p1_bat, 50_000), 50_000);

        // Player 2 locks their battery on channel 0 -> sees 0 FE, NOT Player 1's 50,000 FE
        assert_eq!(net.toggle_owner("minecraft:overworld", p2_bat, 222), Some(true));
        assert_eq!(net.sync_battery("minecraft:overworld", p2_bat, 0), 0);

        // Public battery on channel 0 -> sees 0 FE, NOT Player 1's 50,000 FE
        assert_eq!(net.sync_battery("minecraft:overworld", pub_bat, 0), 0);

        // Player 2 cannot hijack or toggle Player 1's block
        assert!(!net.can_access("minecraft:overworld", p1_bat, 222));
        assert_eq!(net.toggle_owner("minecraft:overworld", p1_bat, 222), None);
    }

    #[test]
    fn void_motor_transmits_rpm_and_couples_stress_across_dimensions() {
        let mut net = VoidNetwork::default();
        let sender = [0, 64, 0];
        let receiver = [10, 64, 10];
        // Sender receives 16 RPM from a network with 256 SU available
        let s1 = net.sync_motor("minecraft:overworld", sender, 16.0, 16.0, 256.0, 0.0);
        assert_eq!(s1.out_rpm, 0.0);

        // Receiver on channel 0 starts turning at 16 RPM with 16 SU/RPM capacity, and reports 64 SU demand
        let r1 = net.sync_motor("minecraft:the_nether", receiver, 0.0, 0.0, 0.0, 64.0);
        assert!(r1.needs_refresh);
        assert_eq!(r1.out_rpm, 16.0);
        assert_eq!(r1.out_cap, 16.0);

        // Next tick sender receives matching 4.0 SU/RPM impact (4 * 16 = 64 SU)
        let s2 = net.sync_motor("minecraft:overworld", sender, 16.0, 16.0, 256.0, 0.0);
        assert!(s2.needs_refresh);
        assert_eq!(s2.sender_impact, 4.0);

        // Sender broken -> receiver drops back to 0 RPM and needs refresh
        net.remove_motor("minecraft:overworld", sender);
        let r2 = net.sync_motor("minecraft:the_nether", receiver, 0.0, 0.0, 0.0, 64.0);
        assert!(r2.needs_refresh);
        assert_eq!(r2.out_rpm, 0.0);
    }

    #[test]
    fn lshaped_gearbox_second_face_is_always_perpendicular() {
        for f in [
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
        ] {
            for f2 in ["up", "down", "east", "west"] {
                let w2 = lshaped_second_face(f, f2);
                assert_ne!(w2, f);
                let opposite = match f {
                    Direction::North => Direction::South,
                    Direction::South => Direction::North,
                    Direction::East => Direction::West,
                    _ => Direction::East,
                };
                assert_ne!(w2, opposite);
            }
        }
        assert_eq!(lshaped_second_face(Direction::East, "west"), Direction::North);
        assert_eq!(lshaped_second_face(Direction::East, "east"), Direction::South);
    }
}
