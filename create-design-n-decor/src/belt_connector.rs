//! `dndecor:belt_connector` item: connects two aligned `create:shaft` blocks with `dndecor:belt`.

use crate::engine::{Axis3, plan_belt_layout};
use crate::held;
use mod_api::{
    BlockKey, BlockState, BlockUpdateFlags, ClientHost, Compound, Hand, HostBlockStates, HostSide,
    InteractionResult, ItemPart, ItemStack, PlayerRef, Registrar, ServerHost, SoundSource, Tag,
    UseOnEvent,
};
use std::sync::OnceLock;

const CONNECTOR_ID: &str = "dndecor:belt_connector";
const BELT_ID: &str = "dndecor:belt";
const CREATE_SHAFT_ID: &str = "create:shaft";
const FIRST_SHAFT_KEY: &str = "dndecor:belt_first_shaft";

static BELT_BLOCK: OnceLock<BlockKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = BELT_BLOCK.set(r.block_key(BELT_ID));
    let key = r.item_key(CONNECTOR_ID);
    r.item_part(key, BeltConnectorPart);
}

struct BeltConnectorPart;

#[mod_api::sunrise_part]
impl ItemPart for BeltConnectorPart {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(host) => predict(host, event),
            HostSide::Server(host) => use_on_server(host, event),
        }
    }
}

fn predict(host: &mut dyn ClientHost, event: &UseOnEvent<'_>) -> Option<InteractionResult> {
    let player = host.player(event.player)?;
    if player.entity().is_shift_key_down(&*host) == Some(true) {
        return Some(InteractionResult::Success);
    }
    let level = host.level(host.dimension())?;
    let state = level.block_state(&*host, event.pos)?;
    let is_shaft = shaft_axis_from_state(&*host, state).is_some();
    Some(if is_shaft {
        InteractionResult::Success
    } else {
        InteractionResult::Fail
    })
}

fn use_on_server(host: &mut dyn ServerHost, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
    let player = host.player(event.player)?;
    let dim = player.dimension(&*host)?.to_string();
    let level = host.level(&dim)?;
    let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
    let hand = event.hand;

    if sneaking {
        set_first_shaft(host, player, hand, None);
        return Some(InteractionResult::Success);
    }

    let pos = event.pos;
    let state = level.block_state(&*host, pos)?;
    if shaft_axis_from_state(&*host, state).is_none() {
        return Some(InteractionResult::Fail);
    }

    let Some(first) = read_first_shaft(event.stack) else {
        set_first_shaft(host, player, hand, Some(pos));
        return Some(InteractionResult::Success);
    };

    if first == pos {
        return Some(InteractionResult::Success);
    }

    let layout = {
        let h = &*host;
        plan_belt_layout(
            first,
            pos,
            |p| level.block_state(h, p).and_then(|s| shaft_axis_from_state(h, s)),
            |p| {
                level
                    .block_state(h, p)
                    .and_then(|s| h.block_states().replaceable(s))
                    .unwrap_or(false)
            },
        )
    };

    let Some(segments) = layout else {
        set_first_shaft(host, player, hand, None);
        return Some(InteractionResult::Fail);
    };

    let belt_key = *BELT_BLOCK.get()?;
    let Some(base_belt) = host.block_state_default(belt_key) else {
        return Some(InteractionResult::Fail);
    };

    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    for seg in &segments {
        let seg_state = {
            let m = host.block_states();
            base_belt
                .with(&m, "facing", seg.facing)
                .ok()
                .and_then(|s| s.with(&m, "slope", seg.slope).ok())
                .and_then(|s| s.with(&m, "part", seg.part).ok())
                .and_then(|s| s.with(&m, "casing", "false").ok())
        };
        let Some(seg_state) = seg_state else {
            return Some(InteractionResult::Fail);
        };
        let _ = level.set_block(host, seg.pos, seg_state, flags);
    }

    let mid = segments[segments.len() / 2].pos;
    level.play_sound(
        host,
        "minecraft:block.wool.place",
        [
            f64::from(mid[0]) + 0.5,
            f64::from(mid[1]) + 0.5,
            f64::from(mid[2]) + 0.5,
        ],
        SoundSource::Blocks,
        0.5,
        1.0,
        None,
    );

    let _ = held::use_one(host, player, hand);
    set_first_shaft(host, player, hand, None);
    Some(InteractionResult::Success)
}

fn shaft_axis_from_state(host: &dyn mod_api::Host, state: BlockState) -> Option<Axis3> {
    if state.block().id(host) != Some(CREATE_SHAFT_ID) {
        return None;
    }
    let m = host.block_states();
    let axis = state.property(&m, "axis").ok().flatten()?;
    Axis3::from_str(axis)
}

fn read_first_shaft(stack: &ItemStack) -> Option<[i32; 3]> {
    let Some(Tag::Compound(custom)) = stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    else {
        return None;
    };
    match custom.get(&FIRST_SHAFT_KEY.into())? {
        Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

fn set_first_shaft(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    pos: Option<[i32; 3]>,
) {
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let Some(Some(mut s)) = living.with_hand_item(&*host, hand, |v| v.project()) else {
        return;
    };
    let mut custom = match s
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(existing)) => existing.clone(),
        _ => Compound::new(),
    };
    match pos {
        Some(p) => {
            custom.insert(FIRST_SHAFT_KEY.into(), Tag::IntArray(p.to_vec()));
        }
        None => {
            custom.remove(&FIRST_SHAFT_KEY.into());
        }
    }
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(custom))]);
    let _ = s.apply_components(&patch);
    let _ = living.set_hand_item(host, hand, Some(s));
}
