//! Create: Connected Item Silos (real 20-slot Sunrise `ModContainer` compatible with hoppers and
//! Create funnels/chutes/arms) and Copycat blocks (real client-side material rendering via
//! `BlockEntityPart::block_entity_submit` + wrench extraction + break refunds).

use crate::{held, saved};
use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockPart, ClientHost,
    Compound, Direction, HostBlockStates, HostSide, InteractionResult, LevelRef, ModContainer,
    PlayerRef, Registrar, ServerHost, SoundSource, Tag, Text, UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::HashMap;

pub const ITEM_SILO: &str = "create_connected:item_silo";
const SILO_SLOTS: usize = 20;
const MATERIAL_TAG: &str = "Material";
const OVER: f32 = 1.0 / 512.0;

pub const CONNECTED_COPYCATS: [&str; 9] = [
    "create_connected:copycat_block",
    "create_connected:copycat_slab",
    "create_connected:copycat_beam",
    "create_connected:copycat_vertical_step",
    "create_connected:copycat_stairs",
    "create_connected:copycat_fence",
    "create_connected:copycat_fence_gate",
    "create_connected:copycat_wall",
    "create_connected:copycat_board",
];

thread_local! {
    static COPYCATS: RefCell<HashMap<(String, [i32; 3]), String>> = RefCell::new(HashMap::new());
    static DROPS: RefCell<Vec<(String, [i32; 3], String)>> = const { RefCell::new(Vec::new()) };
}

pub fn is_copycat(block_id: &str) -> bool {
    CONNECTED_COPYCATS.contains(&block_id)
}

pub fn register(r: &mut dyn Registrar) {
    // 1. Item Silo: 20-slot ModContainer (matches Create Item Vault per-block capacity).
    let silo_key = r.block_key(ITEM_SILO);
    let every: Vec<usize> = (0..SILO_SLOTS).collect();
    r.block_container(
        &silo_key,
        ModContainer {
            slots: SILO_SLOTS,
            faces: std::array::from_fn(|_| every.clone()),
            inputs: every.clone(),
            outputs: every,
            insert_rules: Vec::new(),
            menu: None,
        },
    );
    r.block_part(silo_key, SiloPart);
    let _ = r.block_entity_type("item_silo").blocks(&[ITEM_SILO]).build();
    // `ItemSiloMountedStorageType`: its items stay in reach on a contraption.
    #[cfg(not(test))]
    if let Err(error) = create::api::contraptions::register_simple_storage(r, ITEM_SILO) {
        log::error!("the item silo was refused as a contraption's storage: {error}");
    }

    // 2. Copycat blocks: BlockEntity with client material renderer.
    let cc_be = r
        .block_entity_type("copycat")
        .blocks(&CONNECTED_COPYCATS)
        .build();
    let _ = r.block_entity_part(&cc_be, ConnectedCopycatPart);
}

pub fn clear() {
    COPYCATS.with_borrow_mut(HashMap::clear);
    DROPS.with_borrow_mut(Vec::clear);
}

/// Keeps the material a block entity has when the saved list has none for it.
fn adopt(dim: String, pos: [i32; 3], material: String) {
    if !material.is_empty() {
        COPYCATS.with_borrow_mut(|m| {
            m.entry((dim, pos)).or_insert(material);
        });
    }
}

pub fn on_block_removed(dim: &str, pos: [i32; 3]) {
    if let Some(mat) = COPYCATS.with_borrow_mut(|m| m.remove(&(dim.to_owned(), pos))) {
        DROPS.with_borrow_mut(|d| d.push((dim.to_owned(), pos, mat)));
    }
}

pub fn flush_drops(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let gone =
        DROPS.with_borrow_mut(|d| d.extract_if(.., |(at, ..)| at == dim).collect::<Vec<_>>());
    for (_, pos, mat) in gone {
        held::drop_at(host, level, pos, &mat, 1);
    }
}

/// Apply a held block item to a Create: Connected copycat, or extract with wrench.
pub fn handle_copycat_click(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    player: PlayerRef,
    hand: mod_api::Hand,
    held_id: Option<&str>,
) -> bool {
    let center = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    if held_id.is_some_and(crate::clicks::is_wrench) {
        if let Some(mat) = COPYCATS.with_borrow_mut(|m| m.remove(&(dim.to_owned(), pos))) {
            sync_material(host, level, pos, "");
            if player.is_creative(&*host) != Some(true)
                && let Some(stack) = held::stack(&*host, &mat, 1)
            {
                let _ = player.give_stack(host, stack);
            }
            level.play_sound(
                host,
                "minecraft:block.stone.break",
                center,
                SoundSource::Blocks,
                0.7,
                1.1,
                None,
            );
            return true;
        }
        return false;
    }
    if let Some(item_id) = held_id
        && !item_id.starts_with("create_connected:copycat_")
        && host.block_key(item_id).is_some()
        && COPYCATS.with_borrow(|m| !m.contains_key(&(dim.to_owned(), pos)))
    {
        if !held::use_one(host, player, hand) {
            return false;
        }
        COPYCATS.with_borrow_mut(|m| m.insert((dim.to_owned(), pos), item_id.to_owned()));
        sync_material(host, level, pos, item_id);
        level.play_sound(
            host,
            "minecraft:block.stone.place",
            center,
            SoundSource::Blocks,
            0.75,
            1.0,
            None,
        );
        return true;
    }
    false
}

fn sync_material(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], material: &str) {
    if let Some(be) = host.block_entity(level, pos) {
        let data = Compound::from([(MATERIAL_TAG.into(), Tag::String(material.into()))]);
        let _ = be.merge_data(host, data);
    }
}

pub fn write_saved(data: &mut Compound) {
    COPYCATS.with_borrow(|m| {
        let list = saved::list(m.iter().map(|((dim, pos), mat)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Material", Tag::String(mat.as_str().into()));
            c
        }));
        saved::put(data, "Copycats", list);
    });
}

pub fn read_saved(data: &Compound) {
    COPYCATS.with_borrow_mut(|m| {
        for c in saved::entries(data, "Copycats") {
            if let (Some(place), Some(mat)) = (saved::place(c), saved::text(c, "Material")) {
                m.insert(place, mat);
            }
        }
    });
}

struct SiloPart;

#[mod_api::sunrise_part]
impl BlockPart for SiloPart {
    fn has_analog_output(
        &self,
        _level: &dyn mod_api::LevelHost,
        event: &mut mod_api::HasAnalogOutputEvent,
    ) {
        event.output = true;
    }

    fn analog_output(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::AnalogOutputEvent,
    ) {
        if let Some(signal) = level.container_signal([event.pos.x, event.pos.y, event.pos.z]) {
            event.output = signal;
        }
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let be = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        let mut total_items = 0u32;
        let mut used_slots = 0u32;
        for slot in 0..SILO_SLOTS as u32 {
            if let Ok(Some(s)) = be.item_slot(&*host, slot) {
                total_items += s.count();
                used_slots += 1;
            }
        }
        let _ = player.action_bar(
            host,
            Text::translate(
                "create_connected.sunrise.item_silo.status",
                vec![
                    Text::literal(total_items.to_string()),
                    Text::literal(used_slots.to_string()),
                    Text::literal(SILO_SLOTS.to_string()),
                ],
            ),
        );
        Some(InteractionResult::Success)
    }
}

struct ConnectedCopycatPart;

#[mod_api::sunrise_part]
impl BlockPart for ConnectedCopycatPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for ConnectedCopycatPart {
    /// A copycat set down by a contraption, or pasted with its data, brings its material.
    fn block_entity_tick(&self, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        let Some((level, pos, material)) = event.subject.with_view(|view| {
            let material = match view.nbt().get(&MATERIAL_TAG.into()) {
                Some(Tag::String(s)) => s.to_string_lossy(),
                _ => String::new(),
            };
            (view.level(), view.position(), material)
        }) else {
            return;
        };
        let host = event.subject.host();
        if let Some(dim) = level.dimension().id(&*host).map(str::to_owned) {
            adopt(dim, pos, material);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let material = event.entity.nbt().get(&MATERIAL_TAG.into())?.clone();
        Some(Compound::from([(MATERIAL_TAG.into(), material)]))
    }

    fn block_entity_submit(
        &self,
        host: &dyn ClientHost,
        event: &mut BlockEntitySubmitEvent<'_>,
    ) {
        let text = match event.entity.nbt().get(&MATERIAL_TAG.into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => return,
        };
        if text.is_empty() {
            return;
        }
        let Some(material) = host.block_state_id(&text) else {
            return;
        };
        let Some(Some(sprites)) = host.block_sprites(&[material]).pop() else {
            return;
        };
        let outline: Vec<[f64; 6]> = event
            .state
            .outline(&host.block_states())
            .map(<[_]>::to_vec)
            .unwrap_or_default();
        if outline.is_empty() {
            return;
        }
        let draw = &mut *event.draw;
        for b in &outline {
            let from = [b[0] as f32 - OVER, b[1] as f32 - OVER, b[2] as f32 - OVER];
            let to = [b[3] as f32 + OVER, b[4] as f32 + OVER, b[5] as f32 + OVER];
            for side in Direction::ALL {
                for face in &sprites.sides[side as usize] {
                    if face.inset != 0.0 {
                        continue;
                    }
                    let Some((corners, uv)) = face.quad_on(side, from, to) else {
                        continue;
                    };
                    let tint = if face.tint_index >= 0 {
                        host.block_tint_color(material, face.tint_index, event.pos)
                            .unwrap_or(0xFF_FFFF)
                    } else {
                        0xFF_FFFF
                    };
                    draw.quad(&face.texture, corners, uv, tint & 0xFF_FFFF);
                }
            }
        }
        draw.keep();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The material was only known by place, so it was gone once a contraption moved the block.
    #[test]
    fn a_copycat_keeps_the_material_its_block_entity_brings() {
        clear();
        adopt("a:b".into(), [1, 2, 3], String::new());
        assert!(COPYCATS.with_borrow(HashMap::is_empty));
        adopt("a:b".into(), [1, 2, 3], "minecraft:stone".into());
        adopt("a:b".into(), [1, 2, 3], "minecraft:dirt".into());
        let mut saved = Compound::new();
        write_saved(&mut saved);
        clear();
        read_saved(&saved);
        on_block_removed("a:b", [1, 2, 3]);
        let drops = DROPS.with_borrow(Clone::clone);
        assert_eq!(drops, [("a:b".to_owned(), [1, 2, 3], "minecraft:stone".to_owned())]);
        clear();
    }
}
