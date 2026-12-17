//! The mod's block entities: their state table, NBT, ticks and registration.
//!
//! Upstream's block entities extend Create's `KineticBlockEntity` and keep their
//! connections in fields. Here the connection payload lives in a per-thread
//! table keyed by dimension and position, saved through the block entity's own
//! payload, and the kinetic side is declared to Create with
//! `create::api::kinetics::register_part`.

use crate::state::{Stored, TubeKind, TubeState, read_path, read_tube, write_path, write_tube};
use mod_api::{
    BlockEntityDataReceivedEvent, BlockEntityLoadAdditionalEvent, BlockEntityPart,
    BlockEntitySaveAdditionalEvent, BlockEntityTickEvent, BlockEntityUpdateTagEvent, Compound,
    Direction, Host, HostBlockStates, HostSide, LevelHost, LevelRef, Registrar, ServerHost, Tag,
};
use std::cell::RefCell;
use std::collections::HashMap;

type Key = (String, [i32; 3]);

thread_local! {
    static SERVER: RefCell<HashMap<Key, Stored>> = RefCell::new(HashMap::new());
    static CLIENT: RefCell<HashMap<Key, Stored>> = RefCell::new(HashMap::new());
    /// Dimension name by the stable hash of its game key, so hooks that lend no
    /// `Host` to name a dimension can still tell one from another.
    static DIMENSION_NAMES: RefCell<HashMap<u64, String>> = RefCell::new(HashMap::new());
}

/// A stable hash of a game dimension key (its `Hash` implementation).
pub fn dimension_hash(dimension: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::hash::DefaultHasher::new();
    dimension.hash(&mut hasher);
    hasher.finish()
}

fn record_dimension(dimension: impl std::hash::Hash, name: &str) {
    DIMENSION_NAMES.with_borrow_mut(|names| {
        names.insert(dimension_hash(dimension), name.to_owned());
    });
}

fn key(dimension: &str, pos: [i32; 3]) -> Key {
    (dimension.to_owned(), pos)
}

/// Run `f` on the server-side state at the position.
pub fn with_server<R>(
    dimension: &str,
    pos: [i32; 3],
    f: impl FnOnce(&mut Stored) -> R,
) -> Option<R> {
    SERVER.with_borrow_mut(|map| map.get_mut(&key(dimension, pos)).map(f))
}

/// Run `f` on the client-side copy at the position.
pub fn with_client<R>(
    dimension: &str,
    pos: [i32; 3],
    f: impl FnOnce(&mut Stored) -> R,
) -> Option<R> {
    CLIENT.with_borrow_mut(|map| map.get_mut(&key(dimension, pos)).map(f))
}

/// Read a copy of the server-side tube state.
pub fn server_tube(dimension: &str, pos: [i32; 3]) -> Option<TubeState> {
    with_server(dimension, pos, |stored| stored.as_tube().cloned()).flatten()
}

/// Read a copy of the client-side tube state.
pub fn client_tube(dimension: &str, pos: [i32; 3]) -> Option<TubeState> {
    with_client(dimension, pos, |stored| stored.as_tube().cloned()).flatten()
}

/// Insert or replace the server-side state.
pub fn put_server(dimension: &str, pos: [i32; 3], stored: Stored) {
    SERVER.with_borrow_mut(|map| {
        map.insert(key(dimension, pos), stored);
    });
}

/// Insert or replace the client-side state.
pub fn put_client(dimension: &str, pos: [i32; 3], stored: Stored) {
    CLIENT.with_borrow_mut(|map| {
        map.insert(key(dimension, pos), stored);
    });
}

/// Ensure a server entry exists, creating the default for `kind`.
pub fn ensure_server(dimension: &str, pos: [i32; 3], kind: TubeKind) -> bool {
    SERVER.with_borrow_mut(|map| {
        let entry = map
            .entry(key(dimension, pos))
            .or_insert_with(|| default_stored(kind));
        entry.kind() == kind
    })
}

/// Ensure a client entry exists, creating the default for `kind`.
pub fn ensure_client(dimension: &str, pos: [i32; 3], kind: TubeKind) -> bool {
    CLIENT.with_borrow_mut(|map| {
        let entry = map
            .entry(key(dimension, pos))
            .or_insert_with(|| default_stored(kind));
        entry.kind() == kind
    })
}

fn default_stored(kind: TubeKind) -> Stored {
    match kind {
        TubeKind::Path => Stored::Path(Default::default()),
        other => Stored::Tube(TubeState::new(other)),
    }
}

/// Forget one position on both sides (a block was removed or its chunk unloaded).
pub fn forget(dimension: &str, pos: [i32; 3]) {
    SERVER.with_borrow_mut(|map| {
        map.remove(&key(dimension, pos));
    });
    CLIENT.with_borrow_mut(|map| {
        map.remove(&key(dimension, pos));
    });
    crate::client_render::forget(dimension, pos);
}

/// Forget everything, as a server stop does.
pub fn clear_all() {
    SERVER.with_borrow_mut(HashMap::clear);
    CLIENT.with_borrow_mut(HashMap::clear);
    DIMENSION_NAMES.with_borrow_mut(HashMap::clear);
    crate::client_render::clear();
}

/// The dimension name of a level, borrowed from the host's registry.
pub fn dimension_name(level: LevelRef, host: &dyn Host) -> Option<String> {
    let name = level.dimension().id(host).map(str::to_owned)?;
    record_dimension(level.dimension(), &name);
    Some(name)
}

/// A block state property as a string.
pub fn property(state: mod_api::BlockState, host: &dyn Host, name: &str) -> Option<String> {
    let facts = host.block_states();
    state
        .property(&facts, name)
        .ok()
        .flatten()
        .map(str::to_owned)
}

/// The block entity types that carry kinetic parts.
pub struct Kinds {
    pub entrance: mod_api::BlockEntityTypeKey,
    pub accelerator: mod_api::BlockEntityTypeKey,
    pub junction: mod_api::BlockEntityTypeKey,
}

/// Register the five block entity types and attach their part.
pub fn register(r: &mut dyn Registrar) -> Kinds {
    let mut entrance = None;
    let mut accelerator = None;
    let mut junction = None;
    for (id, block) in [
        ("hypertube", "create_hypertube:hypertube"),
        ("hypertube_entrance", "create_hypertube:hypertube_entrance"),
        (
            "hypertube_accelerator",
            "create_hypertube:hypertube_accelerator",
        ),
        ("hypertube_junction", "create_hypertube:hypertube_junction"),
        ("tube_path", "create_hypertube:tube_path"),
    ] {
        let kind = r.block_entity_type(id).blocks(&[block]).build();
        match id {
            "hypertube_entrance" => entrance = Some(kind),
            "hypertube_accelerator" => accelerator = Some(kind),
            "hypertube_junction" => junction = Some(kind),
            _ => {}
        }
        if let Err(error) = r.block_entity_part(&kind, DataPart) {
            log::error!("create_hypertube: block entity part for {id} refused: {error:?}");
        }
        if id != "tube_path"
            && let Err(error) = r.block_entity_part(&kind, TickPart)
        {
            log::error!("create_hypertube: tick part for {id} refused: {error:?}");
        }
    }
    Kinds {
        entrance: entrance.expect("entrance type registered"),
        accelerator: accelerator.expect("accelerator type registered"),
        junction: junction.expect("junction type registered"),
    }
}

/// The data part attached to every block entity type of the mod.
struct DataPart;

/// The tick part attached to the four tube block entities (not the filler).
struct TickPart;

#[mod_api::sunrise_part]
impl mod_api::BlockPart for TickPart {}

#[mod_api::sunrise_part]
impl mod_api::BlockPart for DataPart {
    fn collision_shape(
        &self,
        _context: &dyn mod_api::LoopContext,
        event: &mut mod_api::CollisionShapeEvent,
    ) {
        // A traveller passes through tube blocks (upstream's EntityCollisionContext
        // check on the travel tag).
        if let Some(entity) = event.query.entity()
            && crate::travel_runtime::is_travelling(entity)
        {
            *event.shape = Some(mod_api::VoxelShape::empty());
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for TickPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, state, kind)) = event.subject.with_view(|view| {
            (
                view.position(),
                view.level(),
                view.state(),
                TubeKind::from_block_entity_id(view.id()),
            )
        }) else {
            return;
        };
        let Some(kind) = kind else {
            return;
        };
        let Some(dimension) = dimension_name(level, &*event.subject.host()) else {
            return;
        };
        // A state lost by a cross-dimension removal is rebuilt from the payload.
        if SERVER.with_borrow(|map| !map.contains_key(&key(&dimension, pos)))
            && let Some(data) = event.subject.with_view(|view| view.nbt().clone())
        {
            ensure_server(&dimension, pos, kind);
            SERVER.with_borrow_mut(|map| {
                if let Some(stored) = map.get_mut(&key(&dimension, pos)) {
                    read_payload(&data, pos, stored);
                }
            });
        }
        crate::machines::tick(event.subject.host(), &dimension, pos, level, state);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for DataPart {
    fn block_entity_on_load(&self, event: &mut mod_api::BlockEntityOnLoadEvent<'_>) {
        let scope = match &mut event.subject {
            mod_api::BlockEntitySideScope::Server(scope) => scope,
            mod_api::BlockEntitySideScope::Client(_) => return,
        };
        let Some((pos, level)) = scope.with_view(|view| (view.position(), view.level())) else {
            return;
        };
        let Some(dimension) = dimension_name(level, &*scope.host()) else {
            return;
        };
        let kind = scope
            .with_view(|view| TubeKind::from_block_entity_id(view.id()))
            .flatten();
        let Some(kind) = kind else {
            return;
        };
        ensure_server(&dimension, pos, kind);
        // A fresh placement or a chunk load: put the saved payload back in the table.
        let data = scope
            .with_view(|view| view.nbt().clone())
            .unwrap_or_default();
        SERVER.with_borrow_mut(|map| {
            if let Some(stored) = map.get_mut(&key(&dimension, pos)) {
                read_payload(&data, pos, stored);
            }
        });
        // The filler's collision shape is published to its block entity again after a
        // reload; the engine keeps the last published shapes but a fresh instance has none.
        let path = SERVER.with_borrow(|map| {
            map.get(&key(&dimension, pos))
                .and_then(|stored| stored.as_path().cloned())
        });
        if let Some(path) = path
            && !path.boxes.is_empty()
        {
            let host = scope.host();
            if let Some(entity) = host.block_entity(level, pos) {
                let _ = entity.set_shapes(
                    host,
                    Some(mod_api::BlockEntityShapes {
                        outline: path.boxes.clone(),
                        collision: path.boxes,
                        ..Default::default()
                    }),
                );
            }
        }
    }

    fn block_entity_load_additional(&self, event: &mut BlockEntityLoadAdditionalEvent<'_>) {
        let Some((pos, level)) = event
            .subject
            .with_view(|view| (view.position(), view.level()))
        else {
            return;
        };
        // This hook lends a LevelHost, not a Host, so the level's own name is the key.
        let dimension = level.dimension_id().to_owned();
        record_dimension(level.dimension(), &dimension);
        let kind = event
            .subject
            .with_view(|view| TubeKind::from_block_entity_id(view.id()))
            .flatten();
        if let Some(kind) = kind {
            ensure_server(&dimension, pos, kind);
        }
        SERVER.with_borrow_mut(|map| {
            if let Some(stored) = map.get_mut(&key(&dimension, pos)) {
                read_payload(event.tag, pos, stored);
            }
        });
    }

    fn block_entity_save_additional(
        &self,
        _level_: &dyn LevelHost,
        event: &mut BlockEntitySaveAdditionalEvent<'_>,
    ) {
        // This hook lends a LevelHost, not a Host, so the level's own name is the key.
        let dimension = event.level.dimension_id().to_owned();
        record_dimension(event.level.dimension(), &dimension);
        // The payload is already in the block entity's own data; rewriting it from the
        // table keeps a save correct even if a merge was missed.
        SERVER.with_borrow(|map| {
            if let Some(stored) = map.get(&key(&dimension, event.pos)) {
                write_payload(event.tag, event.pos, stored);
            }
        });
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        // No level is lent here, so the block entity payload is the source: it holds
        // what was merged when the state changed.
        let mut tag = crate::create_kinetics::synced_keys(event.entity.nbt());
        for key in [
            "Connection",
            "Connection_version",
            "ConnectionTo",
            "ConnectionTo_version",
            "ConnectionFrom",
            "ConnectionFrom_version",
            "ConnectionOne",
            "ConnectionOne_version",
            "ConnectionTwo",
            "ConnectionTwo_version",
            "ConnectionThree",
            "ConnectionThree_version",
            "attachments",
            "owner",
            "box",
        ] {
            if let Some(value) = event.entity.nbt().get(&key.into()) {
                tag.insert(key.into(), value.clone());
            }
        }
        if tag.is_empty() {
            // An empty update tag sends no notice, and the client would keep a
            // curve it no longer has. A marker key makes it read (and clear) the
            // data; it is never saved.
            tag.insert("create_hypertube:sync".into(), Tag::Byte(0));
        }
        Some(tag)
    }

    fn block_entity_data_received(&self, event: &mut BlockEntityDataReceivedEvent<'_>) {
        let Some((pos, level)) = event
            .subject
            .with_view(|view| (view.position(), view.level()))
        else {
            return;
        };
        // This hook lends a LevelHost, not a Host, so the level's own name is the key.
        let dimension = level.dimension_id().to_owned();
        record_dimension(level.dimension(), &dimension);
        let kind = event
            .subject
            .with_view(|view| TubeKind::from_block_entity_id(view.id()))
            .flatten();
        let Some(kind) = kind else {
            return;
        };
        ensure_client(&dimension, pos, kind);
        CLIENT.with_borrow_mut(|map| {
            if let Some(stored) = map.get_mut(&key(&dimension, pos)) {
                read_payload(event.tag, pos, stored);
            }
        });
        // The client's tube surface reads the same data; rebuilding it queues the
        // sections it touches for a re-mesh.
        let stored = CLIENT.with_borrow(|map| map.get(&key(&dimension, pos)).cloned());
        if let Some(stored) = stored {
            crate::client_render::refresh(&dimension, pos, &stored);
        }
    }

    fn on_chunk_unloaded(&self, host: HostSide, event: &mut mod_api::OnChunkUnloadedEvent<'_>) {
        let level = match &host {
            HostSide::Server(host) => event.block_entity.level(&**host),
            HostSide::Client(host) => event.block_entity.level(&**host),
        };
        let host: &dyn Host = match &host {
            HostSide::Server(host) => &**host,
            HostSide::Client(host) => &**host,
        };
        if let Some(dimension) = level.and_then(|level| dimension_name(level, host)) {
            forget(&dimension, event.pos);
        }
    }

    fn pre_remove_side_effects(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        // The block entity is going away; the payload is no longer needed. This
        // hook lends a LevelHost, so the dimension is matched by its key's hash
        // rather than dropped for every dimension at this position.
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(dimension) = level.dimension() else {
            return;
        };
        let hash = dimension_hash(dimension);
        let name = DIMENSION_NAMES.with_borrow(|names| names.get(&hash).cloned());
        let Some(name) = name else {
            return;
        };
        SERVER.with_borrow_mut(|map| {
            map.remove(&key(&name, pos));
        });
        CLIENT.with_borrow_mut(|map| {
            map.remove(&key(&name, pos));
        });
        crate::client_render::forget(&name, pos);
    }
}

/// Read a saved payload into the table entry.
fn read_payload(tag: &Compound, reference: [i32; 3], stored: &mut Stored) {
    match stored {
        Stored::Tube(tube) => read_tube(tag, reference, tube),
        Stored::Path(path) => {
            let read = read_path(tag, reference);
            *path = read;
        }
    }
}

/// Write a table entry into a payload.
pub fn write_payload(tag: &mut Compound, reference: [i32; 3], stored: &Stored) {
    match stored {
        Stored::Tube(tube) => write_tube(tag, reference, tube),
        Stored::Path(path) => write_path(tag, reference, path),
    }
}

/// Parse a saved tube payload for the block at `reference`.
pub fn tube_from_payload(tag: &Compound, reference: [i32; 3], kind: TubeKind) -> TubeState {
    let mut tube = TubeState::new(kind);
    read_tube(tag, reference, &mut tube);
    tube
}

/// The live saved payload of the block entity at `pos`, if it is a mod tube.
pub fn payload_at(level: &dyn LevelHost, pos: [i32; 3]) -> Option<Compound> {
    let entity = level.block_entity(pos)?;
    level.block_entity_data(entity)
}

/// The kind of the block at `pos`, from its block state's block id.
pub fn kind_at(level: &dyn LevelHost, pos: [i32; 3]) -> Option<TubeKind> {
    let state = level.block_state(pos)?;
    TubeKind::from_block_id(level.state_block(state)?)
}

/// The tube state of the block at `pos`, read from its saved payload.
pub fn tube_at_pos(level: &dyn LevelHost, pos: [i32; 3]) -> Option<TubeState> {
    let kind = kind_at(level, pos)?;
    if kind == TubeKind::Path {
        return None;
    }
    Some(tube_from_payload(&payload_at(level, pos)?, pos, kind))
}

/// `ITubeConnectionEntity.getFacesConnectable` for a block, read from its
/// state and saved payload.
pub fn faces_connectable(level: &dyn LevelHost, pos: [i32; 3]) -> Option<Vec<Direction>> {
    let state = level.block_state(pos)?;
    let block = level.state_block(state)?;
    let base = base_connected_faces(state, block, &level.block_states())?;
    match tube_at_pos(level, pos) {
        Some(tube) => Some(tube.faces_connectable(pos, &base)),
        None => Some(if base.is_empty() {
            Direction::ALL.to_vec()
        } else {
            base
        }),
    }
}

/// `ITubeConnectionEntity.getFacesConnectable` through a `Host` and `LevelRef`.
pub fn faces_connectable_host(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<Vec<Direction>> {
    let state = level.block_state(host, pos)?;
    let block = state.block().id(host)?;
    let base = base_connected_faces(state, block, &host.block_states())?;
    let kind = TubeKind::from_block_id(block);
    let tube = match kind {
        Some(TubeKind::Path) | None => None,
        Some(kind) => {
            let entity = host.block_entity(level, pos)?;
            let data = entity.data(host)?;
            Some(tube_from_payload(&data, pos, kind))
        }
    };
    match tube {
        Some(tube) => Some(tube.faces_connectable(pos, &base)),
        None => Some(if base.is_empty() {
            Direction::ALL.to_vec()
        } else {
            base
        }),
    }
}

/// `ITubeConnection.getConnectedFaces` for a state.
pub fn base_connected_faces(
    state: mod_api::BlockState,
    block: &str,
    facts: &dyn mod_api::BlockMetadata,
) -> Option<Vec<Direction>> {
    let prop = |name: &str| {
        state
            .property(facts, name)
            .ok()
            .flatten()
            .map(str::to_owned)
    };
    let facing = || {
        prop("facing")
            .and_then(|name| crate::math::direction_from_name(&name))
            .unwrap_or(Direction::North)
    };
    Some(match block {
        "create_hypertube:hypertube" => {
            if prop("connected").as_deref() != Some("true") {
                return Some(Vec::new());
            }
            let mut faces = Vec::new();
            if prop("north_south").as_deref() == Some("true") {
                faces.extend([Direction::North, Direction::South]);
            }
            if prop("east_west").as_deref() == Some("true") {
                faces.extend([Direction::East, Direction::West]);
            }
            if prop("up_down").as_deref() == Some("true") {
                faces.extend([Direction::Up, Direction::Down]);
            }
            faces
        }
        "create_hypertube:hypertube_entrance" => vec![facing().opposite()],
        "create_hypertube:hypertube_accelerator" => vec![facing().opposite(), facing()],
        "create_hypertube:hypertube_junction" => vec![
            crate::math::clockwise(facing()),
            crate::math::counter_clockwise(facing()),
            facing(),
        ],
        _ => return None,
    })
}

/// Read, edit and write back the tube state at `pos`, merging the payload into
/// its block entity. The edit runs with no host call in scope.
pub fn mutate_tube(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    edit: impl FnOnce(&mut TubeState),
) -> Option<TubeState> {
    let state = level.block_state(&*host, pos)?;
    let kind = TubeKind::from_block_id(state.block().id(&*host)?)?;
    if kind == TubeKind::Path {
        return None;
    }
    let dimension = dimension_name(level, &*host)?;
    ensure_server(&dimension, pos, kind);
    let updated = with_server(&dimension, pos, |stored| {
        let tube = stored.as_tube_mut()?;
        edit(tube);
        Some(tube.clone())
    })
    .flatten()?;
    let payload = tube_payload(pos, &updated);
    replace_in_block_entity(host, level, pos, kind, payload);
    // Upstream's setConnection/clearConnection/addTubeAttachment call
    // `updateNeighborsAt` and `sendBlockUpdated`.
    if let Some(state) = level.block_state(&*host, pos) {
        let _ = level.update_neighbors(host, pos, state, mod_api::NeighbourUpdate::Neighbours);
    }
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.sync(host);
    }
    Some(updated)
}

/// The payload a connection change merges back into its block entity.
pub fn tube_payload(reference: [i32; 3], tube: &TubeState) -> Compound {
    let mut tag = Compound::new();
    write_tube(&mut tag, reference, tube);
    tag
}

/// The payload a path change merges back into its block entity.
pub fn path_payload(reference: [i32; 3], path: &crate::state::PathState) -> Compound {
    let mut tag = Compound::new();
    write_path(&mut tag, reference, path);
    tag
}

/// The top-level keys a tube's payload owns: every connection slot with its
/// version marker, and the attachments compound.
pub fn tube_keys(kind: TubeKind) -> Vec<String> {
    let mut keys = Vec::new();
    for key in kind.connection_keys() {
        keys.push((*key).to_owned());
        keys.push(format!("{key}_version"));
    }
    keys.push("attachments".to_owned());
    keys
}

/// The block entity data after a tube payload is written: the keys the payload
/// owns are replaced, so a cleared connection or the last attachment goes.
pub fn replaced_payload(mut data: Compound, kind: TubeKind, payload: Compound) -> Compound {
    for key in tube_keys(kind) {
        data.remove(&key.as_str().into());
    }
    for (key, value) in payload {
        data.insert(key, value);
    }
    data
}

/// Replace a tube's fields in its block entity. `merge_data` only adds keys, so
/// a cleared connection would survive and be read back from the payload.
pub fn replace_in_block_entity(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    kind: TubeKind,
    payload: Compound,
) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let data = entity.data(&*host).unwrap_or_default();
    let _ = entity.replace_data(host, replaced_payload(data, kind, payload));
}

/// The saved payload of a block entity, for a drop count.
pub fn connection_distance_sum(tag: &Compound, reference: [i32; 3]) -> i32 {
    let mut total = 0;
    for key in [
        "Connection",
        "ConnectionTo",
        "ConnectionFrom",
        "ConnectionOne",
        "ConnectionTwo",
        "ConnectionThree",
    ] {
        if let Some(connection) = crate::connection::read_connection_relative(tag, key, reference) {
            if let Some(bezier) = connection.this_entrance_connection() {
                total += bezier.distance() as i32;
            }
        }
    }
    total
}

/// Whether a saved payload has any attachment.
pub fn has_attachments(tag: &Compound) -> bool {
    matches!(
        crate::connection::get(tag, "attachments"),
        Some(Tag::Compound(compound)) if !compound.is_empty()
    )
}

/// The directions a saved payload has attachments on.
pub fn attachment_directions(tag: &Compound) -> Vec<Direction> {
    let Some(Tag::Compound(attachments)) = crate::connection::get(tag, "attachments") else {
        return Vec::new();
    };
    Direction::ALL
        .into_iter()
        .filter(|direction| {
            attachments
                .get(&crate::math::direction_name(*direction).into())
                .is_some()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::{BezierConnection, Connection, SimpleConnection};

    fn with_maps<R>(f: impl FnOnce() -> R) -> R {
        clear_all();
        let result = f();
        clear_all();
        result
    }

    #[test]
    fn state_is_per_dimension_and_position() {
        with_maps(|| {
            put_server(
                "minecraft:overworld",
                [1, 2, 3],
                Stored::Tube(TubeState::new(TubeKind::Entrance)),
            );
            assert!(server_tube("minecraft:overworld", [1, 2, 3]).is_some());
            assert!(server_tube("minecraft:the_nether", [1, 2, 3]).is_none());
            assert!(server_tube("minecraft:overworld", [1, 2, 4]).is_none());
            forget("minecraft:overworld", [1, 2, 3]);
            assert!(server_tube("minecraft:overworld", [1, 2, 3]).is_none());
        });
    }

    #[test]
    fn client_and_server_tables_are_separate() {
        with_maps(|| {
            put_client(
                "minecraft:overworld",
                [0; 3],
                Stored::Tube(TubeState::new(TubeKind::Junction)),
            );
            assert!(client_tube("minecraft:overworld", [0; 3]).is_some());
            assert!(server_tube("minecraft:overworld", [0; 3]).is_none());
        });
    }

    #[test]
    fn payload_round_trips_through_a_table_entry() {
        with_maps(|| {
            let mut tube = TubeState::new(TubeKind::Entrance);
            tube.set_connection(Connection::Bezier(BezierConnection::new(
                SimpleConnection::new([0, 64, 0], Direction::East, 0.3),
                Some(SimpleConnection::new([6, 64, 0], Direction::East, -0.3)),
            )));
            let reference = [0, 64, 0];
            let payload = tube_payload(reference, &tube);
            put_server(
                "minecraft:overworld",
                reference,
                Stored::Tube(TubeState::new(TubeKind::Entrance)),
            );
            with_server("minecraft:overworld", reference, |stored| {
                read_payload(&payload, reference, stored)
            })
            .unwrap();
            let read = server_tube("minecraft:overworld", reference).unwrap();
            assert!(matches!(read.connections[0], Some(Connection::Bezier(_))));
        });
    }

    #[test]
    fn connection_distance_sums_both_ends() {
        let reference = [0, 0, 0];
        let mut tube = TubeState::new(TubeKind::Hypertube);
        tube.set_connection(Connection::Bezier(BezierConnection::new(
            SimpleConnection::new([0, 0, 0], Direction::East, 0.0),
            Some(SimpleConnection::new([3, 4, 0], Direction::West, 0.0)),
        )));
        let payload = tube_payload(reference, &tube);
        assert_eq!(connection_distance_sum(&payload, reference), 5);
    }

    #[test]
    fn dimension_hashes_are_stable_and_distinct() {
        let overworld = dimension_hash("minecraft:overworld");
        assert_eq!(overworld, dimension_hash("minecraft:overworld"));
        assert_ne!(overworld, dimension_hash("minecraft:the_nether"));
    }

    #[test]
    fn attachment_keys_are_read_back() {
        let mut tube = TubeState::new(TubeKind::Accelerator);
        tube.set_attachment(
            Direction::Up,
            Some(crate::state::AttachmentKind::TubeScanner),
        );
        let payload = tube_payload([0; 3], &tube);
        assert!(has_attachments(&payload));
        assert_eq!(attachment_directions(&payload), vec![Direction::Up]);
        let empty = Compound::new();
        assert!(!has_attachments(&empty));
        assert!(attachment_directions(&empty).is_empty());
    }

    #[test]
    fn a_tube_write_replaces_its_keys_and_keeps_other_mods() {
        let mut tube = TubeState::new(TubeKind::Entrance);
        tube.set_connection(Connection::simple([1, 2, 3], Direction::North, 0.0));
        let mut data = Compound::new();
        data.insert("Speed".into(), Tag::Int(32));
        data.insert("Connection".into(), Tag::Int(1));
        data = replaced_payload(data, TubeKind::Entrance, tube_payload([0; 3], &tube));
        assert!(matches!(
            data.get(&"Connection".into()),
            Some(Tag::Compound(_))
        ));
        assert_eq!(data.get(&"Speed".into()), Some(&Tag::Int(32)));

        tube.connections[0] = None;
        data = replaced_payload(data, TubeKind::Entrance, tube_payload([0; 3], &tube));
        assert!(data.get(&"Connection".into()).is_none());
        assert!(data.get(&"Connection_version".into()).is_none());
        assert_eq!(data.get(&"Speed".into()), Some(&Tag::Int(32)));
    }
}
