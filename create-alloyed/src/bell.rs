//! The Bronze Bell: a note-block-like instrument.
//!
//! Upstream's `BronzeBellBlock` is a plain block with `powered` and `note`
//! (0..24) states: clicking its side rings it, redstone rings it, a projectile
//! rings it, and a wrench cycles the note. The sound is the mod's own
//! `alloyed:bronze_bell`, pitched as vanilla's note block pitches a note. Here
//! `note` is an enum of the same 25 values, so the shipped blockstate still
//! names every state as `note=<n>`.

use mod_api::{
    BlockPart, BlockUpdateFlags, ClientHost, Host, HostBlockStates, HostSide, InteractionResult,
    LevelRef, LevelWriteHost, NeighborChangedEvent, ParticleKey, ParticleOptions, Registrar,
    ServerHost, SoundSource, TagMembers, UseItemOnEvent, UseWithoutItemEvent,
};
use std::sync::OnceLock;

pub const BLOCK: &str = "alloyed:bronze_bell";
/// The highest note, `BlockStateProperties.NOTE`'s 24.
pub const MAX_NOTE: i32 = 24;
/// The wrench tag upstream tests (`c:tools/wrench`).
const WRENCH_TAG: &str = "c:tools/wrench";

static NOTE_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = NOTE_PARTICLE.set(r.particle_key("minecraft:note"));
    let key = r.block_key(BLOCK);
    r.block_part(key, BellPart);
}

/// `BlockNoteBlock.getPitch`-style pitch: `2^((note - 12) / 12)`.
pub fn pitch(note: i32) -> f32 {
    2f32.powf((note - 12) as f32 / 12.0)
}

/// `NoteBlock`'s cycle: 0..24, then back to 0.
pub fn next_note(note: i32) -> i32 {
    if note >= MAX_NOTE { 0 } else { note + 1 }
}

/// `BronzeBellBlock.isProperHit`: a hit on a side, not the top or bottom.
pub fn proper_hit(face: [i32; 3]) -> bool {
    face[1] == 0
}

/// `AlloyedUtil.isWrench`: if the wrench tag has entries, the stack must be in
/// it; an empty (or missing) tag makes every item a wrench.
pub fn is_wrench(tag: TagMembers<mod_api::ItemKey>, in_tag: bool) -> bool {
    match tag {
        TagMembers::Members(list) if list.is_empty() => true,
        TagMembers::Missing => true,
        _ => in_tag,
    }
}

/// The bell state's `note`.
pub fn note_of_state(state: mod_api::BlockState, host: &dyn Host) -> i32 {
    let facts = host.block_states();
    state
        .property(&facts, "note")
        .ok()
        .flatten()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

/// `BronzeBellBlock.attemptToRing` + `triggerEvent`: the bell's own sound at
/// the note's pitch, five blocks loud, as a record.
pub fn ring(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], note: i32) {
    level.play_sound(
        host,
        "alloyed:bronze_bell",
        center(pos),
        SoundSource::Records,
        5.0,
        pitch(note),
        None,
    );
}

/// `playNote`: the note particle above the bell, on the client.
fn play_note(host: &mut dyn ClientHost, pos: [i32; 3], note: i32) {
    let Some(particle) = NOTE_PARTICLE.get() else {
        return;
    };
    let options = ParticleOptions::simple(*particle);
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 1.2,
        f64::from(pos[2]) + 0.5,
    ];
    let _ = host.add_particle(&options, at, [f64::from(note) / 24.0, 0.0, 0.0]);
}

struct BellPart;

/// The wrench answer: whether the held stack counts as a wrench here.
fn wrench(host: &dyn Host, stack: &mod_api::ItemStack) -> bool {
    #[cfg(not(test))]
    if create::api::wrench::is_wrench_stack(host, stack) {
        return true;
    }
    let Ok(id) = mod_api::Identifier::parse(WRENCH_TAG) else {
        return true;
    };
    let Some(key) = host.tags().key(&id) else {
        return true;
    };
    let key = key.typed();
    let members = host.tags().items(key);
    let in_tag = host.tags().is_in_tag(stack.item(), key) == Some(true);
    is_wrench(members, in_tag)
}

#[mod_api::sunrise_part]
impl BlockPart for BellPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let proper = proper_hit(click.hit.face);
        let note = note_of_state(event.state, host_of(&host));
        match host {
            HostSide::Client(host) => {
                if proper {
                    play_note(&mut *host, click.pos, note);
                }
                Some(if proper {
                    InteractionResult::SuccessServer
                } else {
                    InteractionResult::TryWithEmptyHand
                })
            }
            HostSide::Server(host) => {
                let mut note = note;
                if proper
                    && let Some(stack) = click.stack
                    && wrench(&*host, stack)
                {
                    note = next_note(note);
                    let level = host.level(click.dimension.key().id())?;
                    let _ = level.set_block_property(
                        host,
                        click.pos,
                        "note",
                        &note.to_string(),
                        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                    );
                }
                if proper {
                    let level = host.level(click.dimension.key().id())?;
                    ring(host, level, click.pos, note);
                    Some(InteractionResult::SuccessServer)
                } else {
                    Some(InteractionResult::TryWithEmptyHand)
                }
            }
        }
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let proper = proper_hit(click.hit.face);
        let note = note_of_state(event.state, host_of(&host));
        match host {
            HostSide::Client(host) => {
                if proper {
                    play_note(&mut *host, click.pos, note);
                }
                Some(if proper {
                    InteractionResult::SuccessServer
                } else {
                    InteractionResult::Pass
                })
            }
            HostSide::Server(host) => {
                if proper {
                    let level = host.level(click.dimension.key().id())?;
                    ring(host, level, click.pos, note);
                    Some(InteractionResult::SuccessServer)
                } else {
                    Some(InteractionResult::Pass)
                }
            }
        }
    }

    /// `BronzeBellBlock.neighborChanged`: a rising redstone edge rings it and
    /// sets `powered`.
    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(powered) = level.has_neighbor_signal(pos) else {
            return;
        };
        let facts = level.block_states();
        let was = event
            .state
            .property(&facts, "powered")
            .ok()
            .flatten()
            == Some("true");
        if powered == was {
            return;
        }
        let note = event
            .state
            .property(&facts, "note")
            .ok()
            .flatten()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        let _ = level.set_block_property(
            pos,
            "powered",
            if powered { "true" } else { "false" },
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
        if powered {
            level.play_sound(
                "alloyed:bronze_bell",
                center(pos),
                SoundSource::Records,
                5.0,
                pitch(note),
            );
        }
    }
}

fn host_of<'a>(side: &'a HostSide<'_>) -> &'a dyn Host {
    match side {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pitch_follows_the_note() {
        assert_eq!(pitch(12), 1.0);
        assert_eq!(pitch(0), 0.5);
        assert_eq!(pitch(24), 2.0);
    }

    #[test]
    fn notes_cycle_through_zero_to_twenty_four() {
        assert_eq!(next_note(0), 1);
        assert_eq!(next_note(23), 24);
        assert_eq!(next_note(24), 0);
    }

    #[test]
    fn only_a_side_hit_rings() {
        assert!(proper_hit([1, 0, 0]));
        assert!(proper_hit([0, 0, -1]));
        assert!(!proper_hit([0, 1, 0]));
        assert!(!proper_hit([0, -1, 0]));
    }

    #[test]
    fn an_empty_wrench_tag_makes_any_item_a_wrench() {
        let empty: TagMembers<mod_api::ItemKey> = TagMembers::Members(Vec::new());
        assert!(is_wrench(empty, false));
        assert!(is_wrench(TagMembers::Missing, false));
        let one: TagMembers<mod_api::ItemKey> = TagMembers::Members(Vec::new());
        assert!(is_wrench(one, false));
        assert!(!is_wrench(TagMembers::Unavailable, false));
    }
}
