//! The track switches' block entity, which holds the way a switch is set, and its display source.
//! A switch steers no train: Create's track API has no switch.
//!
//! Earlier versions gave a switch no block entity and kept its direction in the port's own file,
//! `railways/switches.nbt`. Each such switch gets its block entity, and its direction moves there,
//! once its chunk has loaded or as it is first used. Until then the file keeps the direction.

use crate::engine::SwitchDirection;
use crate::{old_blocks, saved};
use mod_api::{
    BlockEntityEvent, BlockEntityPart, BlockEntityUpdateTagEvent, BlockPart, Compound, LevelRef,
    LevelSide, Registrar, ServerHost, Tag,
};
use std::cell::RefCell;
use std::collections::HashMap;

/// The two switches; each block's entity type has the block's id, as upstream's.
pub const BLOCKS: [&str; 2] = [
    "railways:track_switch_andesite",
    "railways:track_switch_brass",
];

/// The list of an earlier version's file, and the direction in each of its entries.
const OLD_KEY: &str = "Switches";
const OLD_DIRECTION: &str = "Dir";

/// The directions an earlier version saved that are not in their block entities yet.
#[derive(Debug, Default, PartialEq)]
struct Old(HashMap<(String, [i32; 3]), SwitchDirection>);

impl Old {
    fn read(data: &Compound) -> Self {
        Self(
            saved::entries(data, OLD_KEY)
                .into_iter()
                .filter_map(|c| {
                    let direction = SwitchDirection::from_old(saved::int(c, OLD_DIRECTION));
                    Some((saved::place(c)?, direction))
                })
                .collect(),
        )
    }

    /// As it was read, so that a switch in a chunk not loaded since keeps its direction.
    fn write(&self, data: &mut Compound) {
        if self.0.is_empty() {
            return;
        }
        let list = saved::list(self.0.iter().map(|((dimension, pos), direction)| {
            let mut c = saved::at(dimension, *pos);
            saved::put(&mut c, OLD_DIRECTION, Tag::Int(direction.as_old()));
            c
        }));
        saved::put(data, OLD_KEY, list);
    }

    fn take(&mut self, dimension: &str, pos: [i32; 3]) -> Option<SwitchDirection> {
        if self.0.is_empty() {
            return None;
        }
        self.0.remove(&(dimension.to_owned(), pos))
    }
}

thread_local! {
    static OLD: RefCell<Old> = RefCell::new(Old::default());
}

/// Reads the directions an earlier version left in the port's file.
pub fn read_old(data: &Compound) {
    OLD.set(Old::read(data));
}

/// Keeps those not moved yet in the file.
pub fn write_old(data: &mut Compound) {
    OLD.with_borrow(|old| old.write(data));
}

pub fn forget() {
    OLD.take();
}

/// The switch at `pos` is gone, and its saved direction with it.
pub fn removed(dimension: &str, pos: [i32; 3]) {
    OLD.with_borrow_mut(|old| old.take(dimension, pos));
}

/// Gives the switches of an earlier version in a loaded chunk their block entities.
pub fn upgrade_chunk(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, chunk: [i32; 2]) {
    for pos in old_blocks::find(&*host, level, chunk, &BLOCKS) {
        upgrade(host, level, dimension, pos);
    }
}

/// Gives the switch at `pos` its block entity if an earlier version placed it, set the way that
/// version saved: straight without an entry, as it was then.
pub fn upgrade(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, pos: [i32; 3]) {
    if host.block_entity(level, pos).is_some() {
        return;
    }
    // Taken first: placing the block anew tells `removed`.
    let old = OLD.with_borrow_mut(|old| old.take(dimension, pos));
    let given = old_blocks::give_entity(host, level, pos);
    if let Some(direction) = old
        && !(given && set(host, level, pos, direction))
    {
        OLD.with_borrow_mut(|old| old.0.insert((dimension.to_owned(), pos), direction));
    }
}

pub fn register(r: &mut dyn Registrar) {
    for block in BLOCKS {
        let path = block.trim_start_matches("railways:");
        let kind = r.block_entity_type(path).blocks(&[block]).build();
        if let Err(e) = r.block_entity_part(&kind, SwitchPart) {
            log::error!("{block}: its block entity was refused: {e:?}");
        }
    }
    #[cfg(not(test))]
    register_sources();
}

/// `SwitchDisplaySource`, one id for each block.
#[cfg(not(test))]
fn register_sources() {
    use create::api::display::{DisplaySource, SourceQuery, register_source};

    fn text(query: &SourceQuery<'_>) -> Vec<String> {
        direction(query.host, query.level, query.pos)
            .map(|direction| direction.label().to_owned())
            .into_iter()
            .collect()
    }
    for (block, id) in [
        (BLOCKS[0], "railways:track_switch_andesite_source"),
        (BLOCKS[1], "railways:track_switch_brass_source"),
    ] {
        if let Err(e) = register_source(block, DisplaySource::new(id, "Switch State", text)) {
            log::error!("{block} is not a display source: {e:?}");
        }
    }
}

/// The way the switch at `pos` is set, `None` when it can't be read.
pub fn direction(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<SwitchDirection> {
    let entity = host.block_entity(level, pos)?;
    SwitchDirection::read(&entity.data(host)?)
}

/// Set the switch at `pos` and tell the display links reading it.
pub fn set(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    direction: SwitchDirection,
) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let mut data = Compound::new();
    direction.write(&mut data);
    let set = entity.merge_data(host, data).is_ok();
    #[cfg(not(test))]
    create::api::display::notify_source_changed(host, level, pos);
    set
}

struct SwitchPart;

#[mod_api::sunrise_part]
impl BlockPart for SwitchPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for SwitchPart {
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut data = Compound::new();
        SwitchDirection::Straight.write(&mut data);
        Some(data)
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        SwitchDirection::read(event.entity.nbt())?.write(&mut tag);
        Some(tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SwitchDirection::{Left, Right, Straight};

    const OVERWORLD: &str = "minecraft:overworld";

    /// `railways/switches.nbt` as the version before the block entity wrote it.
    fn old_file() -> Compound {
        let switch = |dimension: &str, pos: [i32; 3], direction: i32| {
            Tag::Compound(Compound::from([
                ("Dim".into(), Tag::String(dimension.into())),
                ("Pos".into(), Tag::IntArray(pos.to_vec())),
                ("Dir".into(), Tag::Int(direction)),
            ]))
        };
        let switches = vec![
            switch(OVERWORLD, [1, 64, -2], 1),
            switch("minecraft:the_nether", [1, 64, -2], 2),
            switch(OVERWORLD, [500, 70, 500], 0),
        ];
        Compound::from([
            ("Switches".into(), Tag::List(switches.into())),
            ("Copycats".into(), Tag::List(Vec::new().into())),
        ])
    }

    #[test]
    fn directions_saved_by_an_earlier_version_are_read_from_its_file() {
        let path = std::env::temp_dir()
            .join(format!("railways_old_switches_{}", std::process::id()))
            .join("switches.nbt");
        saved::write_file(&path, old_file()).unwrap();
        let data = saved::read_file(&path).unwrap().unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();

        let mut old = Old::read(&data);
        assert_eq!(old.take(OVERWORLD, [1, 64, -2]), Some(Left));
        assert_eq!(old.take("minecraft:the_nether", [1, 64, -2]), Some(Right));
        assert_eq!(old.take(OVERWORLD, [500, 70, 500]), Some(Straight));
        // Each moves once.
        assert_eq!(old, Old::default());
    }

    #[test]
    fn a_saved_world_keeps_the_directions_not_moved_yet() {
        read_old(&old_file());
        // One moved or broken.
        removed(OVERWORLD, [1, 64, -2]);
        let mut file = Compound::new();
        write_old(&mut file);
        let mut old = Old::read(&file);
        assert_eq!(old.0.len(), 2);
        assert_eq!(old.take("minecraft:the_nether", [1, 64, -2]), Some(Right));
        forget();
        let mut file = Compound::new();
        write_old(&mut file);
        assert!(file.is_empty());
    }
}
