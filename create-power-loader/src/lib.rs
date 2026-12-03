//! Create: Power Loader native mod for Sunrise, compatible with `create-sunrise`.

mod engine;

use engine::{chunk_load_radius, loaded_chunks};
use mod_api::{
    self, BlockChangedEvent, Flow, Hand, Hooks, HostSide, InteractionResult, LevelHost, LevelRef,
    LevelTickPostEvent, RightClickBlockEvent, ServerHost, ServerStoppedEvent, Tag, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static LOADERS: RefCell<HashMap<(String, [i32; 3]), (String, Vec<[i32; 2]>)>> =
        RefCell::new(HashMap::new());
}

#[derive(Default)]
struct PowerLoader;

#[mod_api::sunrise_mod]
impl Hooks for PowerLoader {
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        LOADERS.with_borrow_mut(HashMap::clear);
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let old_l = level
            .state_block(event.old)
            .is_some_and(|n| n.starts_with("create_power_loader:") && n.ends_with("_chunk_loader"));
        let new_l = level
            .state_block(event.new)
            .filter(|n| n.starts_with("create_power_loader:") && n.ends_with("_chunk_loader"))
            .map(str::to_owned);
        if old_l && new_l.is_none() {
            LOADERS.with_borrow_mut(|m| {
                m.remove(&(dim, pos));
            });
        } else if let Some(bid) = new_l {
            LOADERS.with_borrow_mut(|m| {
                m.entry((dim, pos)).or_insert_with(|| (bid, Vec::new()));
            });
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let Some(level) = host.level(&dim) else {
            return;
        };
        let entries: Vec<([i32; 3], String)> = LOADERS.with_borrow(|m| {
            m.iter()
                .filter(|((d, _), _)| d == &dim)
                .map(|((_, p), (bid, _))| (*p, bid.clone()))
                .collect()
        });
        for (pos, bid) in entries {
            let rpm = sample_adjacent_create_rpm(host, level, pos);
            let want = chunk_load_radius(&bid, rpm)
                .map(|r| loaded_chunks(pos, r))
                .unwrap_or_default();
            LOADERS.with_borrow_mut(|m| {
                if let Some((_, cur)) = m.get_mut(&(dim.clone(), pos)) {
                    *cur = want;
                }
            });
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Flow::Continue;
        };
        let block_id = state.block().id(&*host).map(str::to_owned).unwrap_or_default();
        if !block_id.starts_with("create_power_loader:") {
            return Flow::Continue;
        }
        let rpm = sample_adjacent_create_rpm(host, level, click.pos);
        let msg = match chunk_load_radius(&block_id, rpm) {
            Some(r) => {
                let side = r * 2 + 1;
                format!("Power Loader active: {side}x{side} chunks at {rpm:.1} RPM")
            }
            None => format!("Power Loader idle (needs >= 16 RPM, currently {rpm:.1} RPM)"),
        };
        let _ = player.tell(host, Text::literal(msg));
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }
}

fn sample_adjacent_create_rpm(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    let mut best = 0.0_f32;
    for [dx, dy, dz] in [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ] {
        let nb = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if let Some(tag) = host.block_entity(level, nb).and_then(|be| be.data(host)) {
            if let Some(Tag::Float(theory_bits)) = tag.get(&"Theory".into()) {
                best = best.max(f32::from_bits(*theory_bits).abs());
            } else if let Some(Tag::List(speeds)) = tag.get(&"Speeds".into()) {
                if let Some(Tag::Float(s_bits)) = speeds.first() {
                    best = best.max(f32::from_bits(*s_bits).abs());
                }
            }
        }
    }
    best
}
