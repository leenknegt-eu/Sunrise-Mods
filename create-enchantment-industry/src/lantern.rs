//! The Experience Lantern (`ExperienceLanternBlockEntity`): takes the experience of players and
//! orbs touching it, draws orbs near it, and shines with what it holds.

use crate::hatch::points;
use crate::{goggles, legacy, machine, tank};
use mod_api::{
    BlockEntityTickEvent, BlockUpdateFlags, HostBlockStates, LevelRef, PlayerRef, ServerHost,
};
use std::ops::ControlFlow;

pub const LANTERN: &str = "create_enchantment_industry:experience_lantern";
pub const CAPACITY: u32 = 1000;
/// `experienceLanternDrainRate`.
const RATE: u32 = 50;
/// `experienceLanternPullRadius`.
const RADIUS: f64 = 10.0;
/// `experienceLanternPullForceMultiplier`.
const FORCE: f64 = 0.075;

/// The light of a lantern holding `amount`.
pub fn light(amount: u32) -> u32 {
    (amount.min(CAPACITY) as f32 / CAPACITY as f32 * 15.0) as u32
}

/// What each of `players` gives when `room` mB are free.
pub fn shares(players: &[u32], room: u32) -> Vec<u32> {
    let mut room = room;
    players
        .iter()
        .map(|has| {
            let gives = (*has).min(RATE).min(room);
            room -= gives;
            gives
        })
        .collect()
}

/// The push an orb at `orb` gets towards the lantern; none for one already fast.
pub fn pull(orb: [f64; 3], moving: [f64; 3], center: [f64; 3]) -> Option<[f64; 3]> {
    let length = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let to = [0, 1, 2].map(|i| center[i] - orb[i]);
    let distance = length(to);
    if length(moving) > 0.5 || distance < 1e-4 {
        return None;
    }
    // A unit vector times force / distance.
    Some([0, 1, 2].map(|i| moving[i] + to[i] / distance * FORCE / distance))
}

fn around(pos: [i32; 3], by: f64) -> [[f64; 3]; 2] {
    [
        pos.map(|c| f64::from(c) - by),
        pos.map(|c| f64::from(c) + 1.0 + by),
    ]
}

fn players(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<(PlayerRef, u32)> {
    let [min, max] = around(pos, 0.5);
    let mut found = Vec::new();
    let _ = level.visit_entities_in(host, min, max, &mut |entity| {
        if entity.is_alive(host) == Some(true)
            && let Some(player) = host.living(entity).and_then(|living| living.player(host))
            && player.is_spectator(host) != Some(true)
            && let Some(experience) = player.experience(host)
        {
            found.push((player, points(experience.level, experience.progress)));
        }
        ControlFlow::Continue(())
    });
    found
}

/// `drainExp`: how much the lantern holds after it.
fn drain(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], mut amount: u32) -> u32 {
    let players = players(&*host, level, pos);
    let has: Vec<u32> = players.iter().map(|(_, points)| *points).collect();
    let shares = shares(&has, CAPACITY.saturating_sub(amount));
    for ((player, _), share) in players.into_iter().zip(shares) {
        if share > 0 && player.give_experience_points(host, -(share as i32)) {
            amount += share;
        }
    }
    let [min, max] = around(pos, 0.5);
    let mut orbs = Vec::new();
    let _ = level.visit_experience_orbs(&*host, min, max, &mut |orb| {
        orbs.push(orb);
        ControlFlow::Continue(())
    });
    for orb in orbs {
        let value = orb.value(&*host).unwrap_or(0).max(0) as u32;
        let room = CAPACITY.saturating_sub(amount);
        if value <= room {
            if orb.entity().discard(host) {
                amount += value;
            }
        } else {
            if room > 0 && orb.set_value(host, (value - room) as i32).is_ok() {
                amount += room;
            }
            break;
        }
    }
    amount
}

fn pull_orbs(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let [min, max] = around(pos, 0.5 + RADIUS);
    let center = machine::center(pos);
    let mut pushes = Vec::new();
    let _ = level.visit_experience_orbs(&*host, min, max, &mut |orb| {
        let orb = orb.entity();
        if let (Some(at), Some(moving)) = (orb.position(&*host), orb.delta_movement(&*host))
            && let Some(moving) = pull(at, moving, center)
        {
            pushes.push((orb, moving));
        }
        ControlFlow::Continue(())
    });
    for (orb, moving) in pushes {
        let _ = orb.set_delta_movement(host, moving);
    }
}

pub fn tick(event: &mut BlockEntityTickEvent<'_>) {
    let Some((level, pos, state, mut data)) = event
        .subject
        .with_view(|v| (v.level(), v.position(), v.state(), v.nbt().clone()))
    else {
        return;
    };
    let held = tank::experience(&data, 0);
    let mut amount = held.unwrap_or(0);
    if held.is_some()
        && let Some(old) = legacy::take(level.dimension_id(), pos, amount, false)
    {
        amount = old;
    }
    let host = event.subject.host();
    if held.is_some() && level.game_time(&*host).is_some_and(|time| time % 10 == 0) {
        amount = drain(host, level, pos, amount);
    }
    pull_orbs(host, level, pos);
    if held.is_some_and(|held| held != amount) {
        let fluids = tank::experience_list(&[amount]);
        data.insert("fluids".into(), fluids.clone());
        event.subject.with_view(|mut v| v.set_nbt("fluids".into(), Some(fluids)));
    }
    let host = event.subject.host();
    let shines = {
        let facts = host.block_states();
        let want = light(tank::read(&data, 0).1).to_string();
        let shows = state.property(&facts, "light").ok().flatten();
        (shows != Some(want.as_str()))
            .then(|| state.with(&facts, "light", &want).ok())
            .flatten()
    };
    if let Some(state) = shines {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let _ = level.set_block(host, pos, state, flags);
    }
    goggles::sync(host, level, pos, &data);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lantern_shines_with_what_it_holds() {
        assert_eq!([0, 66, 67, 500, 1000, 8000].map(light), [0, 0, 1, 7, 15, 15]);
    }

    #[test]
    fn players_give_at_most_the_rate_and_no_more_than_fits() {
        assert_eq!(shares(&[1000, 20, 0, 1000], 1000), [50, 20, 0, 50]);
        assert_eq!(shares(&[1000, 1000], 60), [50, 10]);
        assert_eq!(shares(&[1000], 0), [0]);
    }

    #[test]
    fn a_slow_orb_is_drawn_in_harder_the_nearer_it_is() {
        let center = [0.5, 0.5, 0.5];
        let near = pull([1.5, 0.5, 0.5], [0.0; 3], center).unwrap();
        let far = pull([5.5, 0.5, 0.5], [0.0; 3], center).unwrap();
        assert!((near[0] + 0.075).abs() < 1e-9 && near[1] == 0.0);
        assert!((far[0] + 0.015).abs() < 1e-9);
        assert_eq!(pull([5.5, 0.5, 0.5], [0.6, 0.0, 0.0], center), None);
        assert_eq!(pull(center, [0.0; 3], center), None, "no way to push it");
    }
}
