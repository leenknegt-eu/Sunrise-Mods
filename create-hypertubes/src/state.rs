//! The per-block-entity state the port keeps: tube connections and attachments,
//! and the `tube_path` filler's owner and shape.
//!
//! Upstream keeps these in block entity fields saved by `saveAdditional`. Here
//! they live in a side table keyed by dimension and position (the house pattern),
//! and the same NBT is written back into the block entity payload so chunk saves
//! and client update tags see it.

use crate::connection::{
    Connection, SimpleConnection, read_connection_relative, write_connection_relative,
};
use crate::math::Vec3d;
use mod_api::{Compound, Direction, Tag};

/// Which upstream block entity this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TubeKind {
    Hypertube,
    Entrance,
    Accelerator,
    Junction,
    Path,
}

impl TubeKind {
    pub fn from_block_id(id: &str) -> Option<Self> {
        Some(match id {
            "create_hypertube:hypertube" => Self::Hypertube,
            "create_hypertube:hypertube_entrance" => Self::Entrance,
            "create_hypertube:hypertube_accelerator" => Self::Accelerator,
            "create_hypertube:hypertube_junction" => Self::Junction,
            "create_hypertube:tube_path" => Self::Path,
            _ => return None,
        })
    }

    pub fn from_block_entity_id(id: &str) -> Option<Self> {
        Some(match id {
            "create_hypertube:hypertube" => Self::Hypertube,
            "create_hypertube:hypertube_entrance" => Self::Entrance,
            "create_hypertube:hypertube_accelerator" => Self::Accelerator,
            "create_hypertube:hypertube_junction" => Self::Junction,
            "create_hypertube:tube_path" => Self::Path,
            _ => return None,
        })
    }

    /// `getConnectionCount`.
    pub fn connection_count(self) -> usize {
        match self {
            Self::Hypertube | Self::Accelerator => 2,
            Self::Entrance => 1,
            Self::Junction => 3,
            Self::Path => 0,
        }
    }

    /// The saved connection keys, in upstream's field order.
    pub fn connection_keys(self) -> &'static [&'static str] {
        match self {
            Self::Hypertube => &["ConnectionTo", "ConnectionFrom"],
            Self::Entrance => &["Connection"],
            Self::Accelerator => &["ConnectionOne", "ConnectionTwo"],
            Self::Junction => &["ConnectionOne", "ConnectionTwo", "ConnectionThree"],
            Self::Path => &[],
        }
    }
}

/// A tube attachment, upstream `ITubeAttachment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentKind {
    RedstoneDetector,
    TubeScanner,
}

impl AttachmentKind {
    pub fn id(self) -> &'static str {
        match self {
            Self::RedstoneDetector => "redstone_input",
            Self::TubeScanner => "tube_scanner",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "redstone_input" => Some(Self::RedstoneDetector),
            "tube_scanner" => Some(Self::TubeScanner),
            _ => None,
        }
    }

    /// `ITubeAttachment.emitRedstoneSignal`: only the scanner emits.
    pub fn emits_redstone(self) -> bool {
        matches!(self, Self::TubeScanner)
    }
}

/// A tube block entity's state.
#[derive(Clone, Debug)]
pub struct TubeState {
    pub kind: TubeKind,
    /// Fixed slots, indexed like [`TubeKind::connection_keys`].
    pub connections: Vec<Option<Connection>>,
    pub attachments: [Option<AttachmentKind>; 6],
}

impl TubeState {
    pub fn new(kind: TubeKind) -> Self {
        Self {
            kind,
            connections: vec![None; kind.connection_count()],
            attachments: [None; 6],
        }
    }

    /// `getConnections`: every stored connection, in slot order.
    pub fn connections(&self) -> Vec<Connection> {
        self.connections.iter().flatten().cloned().collect()
    }

    pub fn is_connected(&self) -> bool {
        self.connections.iter().any(Option::is_some)
    }

    pub fn has_connection_available(&self) -> bool {
        self.connections().len() < self.kind.connection_count()
    }

    /// `getConnectionInDirection`, through `IConnection.getSameConnectionBlockPos`.
    pub fn connection_in_direction(
        &self,
        pos: [i32; 3],
        direction: Direction,
    ) -> Option<Connection> {
        self.connections().into_iter().find(|connection| {
            crate::connection::same_connection_block_pos(connection, pos)
                .is_some_and(|simple| simple.direction == direction)
        })
    }

    /// `getThisConnectionFrom(simple)`.
    pub fn this_connection_from(&self, simple: SimpleConnection) -> Option<Connection> {
        self.connections().into_iter().find(|connection| {
            matches!(connection, Connection::Bezier(bezier)
                if bezier.from.pos == simple.pos && bezier.from.direction == simple.direction)
        })
    }

    /// `getFacesConnectable`, given the block entity position and the block
    /// state's own connected faces.
    pub fn faces_connectable(&self, pos: [i32; 3], base_faces: &[Direction]) -> Vec<Direction> {
        if self.connections().len() >= self.kind.connection_count() {
            return Vec::new();
        }
        let mut possible: Vec<Direction> = if base_faces.is_empty() {
            Direction::ALL.to_vec()
        } else {
            base_faces.to_vec()
        };
        possible.retain(|direction| {
            !self.connections().iter().any(|connection| {
                crate::connection::same_connection_block_pos(connection, pos)
                    .is_some_and(|simple| simple.direction == *direction)
            })
        });
        possible
    }

    /// `setConnection`, returning false when every slot is taken.
    pub fn set_connection(&mut self, connection: Connection) -> bool {
        if let Some(slot) = self.connections.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(connection);
            true
        } else {
            false
        }
    }

    /// `clearConnection`: clears the slot matching by `isSameConnection`.
    pub fn clear_connection(&mut self, connection: &Connection) -> bool {
        for slot in &mut self.connections {
            if slot
                .as_ref()
                .is_some_and(|stored| stored.is_same_connection(connection))
            {
                *slot = None;
                return true;
            }
        }
        false
    }

    /// `getConnectionOffsetOnDirection`.
    pub fn connection_offset(&self, _direction: Direction) -> f32 {
        match self.kind {
            TubeKind::Entrance => 0.3,
            TubeKind::Accelerator => 0.4,
            TubeKind::Junction => 0.65,
            _ => 0.0,
        }
    }

    /// `getExitDirection`, the direction a traveller leaves on. `facing` is the
    /// block's own FACING property when it has one.
    pub fn exit_direction(
        &self,
        pos: [i32; 3],
        facing: Option<Direction>,
        junction_direction: Option<Direction>,
    ) -> Option<Vec3d> {
        if self.kind == TubeKind::Entrance {
            return None; // the block answers from its FACING property
        }
        if self.kind == TubeKind::Junction
            && let (Some(facing), Some(connection_direction)) = (facing, junction_direction)
            && connection_direction.opposite() == facing
        {
            // Upstream picks a random side; a stable side keeps a reload the same.
            let side = if (pos[0] ^ pos[1] ^ pos[2]) & 1 == 0 {
                crate::math::clockwise(facing)
            } else {
                crate::math::counter_clockwise(facing)
            };
            return Some(Vec3d::at_lower_corner_of(side.normal()));
        }
        if let Some(direction) = junction_direction
            && self.kind == TubeKind::Junction
        {
            return Some(Vec3d::at_lower_corner_of(direction.normal()));
        }
        let first = self.connections().into_iter().next()?;
        let simple = crate::connection::same_connection_block_pos(&first, pos)?;
        Some(Vec3d::at_lower_corner_of(
            simple.direction.opposite().normal(),
        ))
    }

    /// `getAttachmentDirectionsNoEmit`.
    pub fn attachment_directions_no_emit(&self) -> Vec<Direction> {
        self.attachments
            .iter()
            .enumerate()
            .filter(|(_, attachment)| attachment.is_some_and(|a| !a.emits_redstone()))
            .filter_map(|(index, _)| crate::math::direction_from_index(index))
            .collect()
    }

    /// `ActionTubeBlockEntity.getAttachmentDirections`.
    pub fn attachment_directions(&self) -> Vec<Direction> {
        self.attachments
            .iter()
            .enumerate()
            .filter(|(_, attachment)| attachment.is_some())
            .filter_map(|(index, _)| crate::math::direction_from_index(index))
            .collect()
    }

    pub fn attachment(&self, direction: Direction) -> Option<AttachmentKind> {
        self.attachments[crate::math::direction_index(direction)]
    }

    pub fn set_attachment(&mut self, direction: Direction, attachment: Option<AttachmentKind>) {
        self.attachments[crate::math::direction_index(direction)] = attachment;
    }

    pub fn has_any_attachment(&self) -> bool {
        self.attachments.iter().any(Option::is_some)
    }
}

/// The `tube_path` filler's state.
#[derive(Clone, Debug, Default)]
pub struct PathState {
    pub owner: Option<[i32; 3]>,
    pub boxes: Vec<[f64; 6]>,
}

/// A saved block entity payload of ours.
#[derive(Clone, Debug)]
pub enum Stored {
    Tube(TubeState),
    Path(PathState),
}

impl Stored {
    pub fn kind(&self) -> TubeKind {
        match self {
            Self::Tube(tube) => tube.kind,
            Self::Path(_) => TubeKind::Path,
        }
    }

    pub fn as_tube(&self) -> Option<&TubeState> {
        match self {
            Self::Tube(tube) => Some(tube),
            Self::Path(_) => None,
        }
    }

    pub fn as_tube_mut(&mut self) -> Option<&mut TubeState> {
        match self {
            Self::Tube(tube) => Some(tube),
            Self::Path(_) => None,
        }
    }

    pub fn as_path(&self) -> Option<&PathState> {
        match self {
            Self::Path(path) => Some(path),
            Self::Tube(_) => None,
        }
    }
}

/// Write a tube's saved fields into `tag` (upstream `writeConnectionRelative`
/// plus the attachments compound). A cleared connection or the last attachment
/// is removed, since a payload is also written over older saved data.
pub fn write_tube(tag: &mut Compound, reference: [i32; 3], tube: &TubeState) {
    for (index, key) in tube.kind.connection_keys().iter().enumerate() {
        let connection = tube.connections.get(index).and_then(Option::as_ref);
        if connection.is_some() {
            write_connection_relative(tag, reference, key, connection);
        } else {
            tag.remove(&(*key).into());
            let version = format!("{key}_version");
            tag.remove(&version.as_str().into());
        }
    }
    if !tube.has_any_attachment() {
        tag.remove(&"attachments".into());
        return;
    }
    let mut attachments = Compound::new();
    for direction in tube.attachment_directions() {
        let attachment = tube.attachment(direction).expect("listed attachment");
        attachments.insert(
            crate::math::direction_name(direction).into(),
            Tag::String(attachment.id().into()),
        );
    }
    tag.insert("attachments".into(), Tag::Compound(attachments));
}

/// Read a tube's saved fields, in place. Unknown attachment ids are dropped.
pub fn read_tube(tag: &Compound, reference: [i32; 3], tube: &mut TubeState) {
    for (index, key) in tube.kind.connection_keys().iter().enumerate() {
        tube.connections[index] = read_connection_relative(tag, key, reference);
    }
    tube.attachments = [None; 6];
    let Some(Tag::Compound(attachments)) = crate::connection::get(tag, "attachments") else {
        return;
    };
    for direction in Direction::ALL {
        let key = crate::math::direction_name(direction);
        let Some(Tag::String(id)) = attachments.get(&key.into()) else {
            continue;
        };
        let Ok(id) = id.to_string() else {
            continue;
        };
        if let Some(attachment) = AttachmentKind::from_id(&id) {
            tube.set_attachment(direction, Some(attachment));
        }
    }
}

/// Write a filler's saved fields (upstream `TubePathBlockEntity.saveAdditional`).
pub fn write_path(tag: &mut Compound, reference: [i32; 3], path: &PathState) {
    let Some(owner) = path.owner else {
        return;
    };
    let relative = [
        owner[0] - reference[0],
        owner[1] - reference[1],
        owner[2] - reference[2],
    ];
    tag.insert("owner".into(), Tag::IntArray(relative.to_vec()));
    let mut packed = Vec::with_capacity(path.boxes.len() * 6);
    for b in &path.boxes {
        for value in b {
            packed.push(encode(*value));
        }
    }
    tag.insert("box".into(), Tag::IntArray(packed));
}

/// Read a filler's saved fields.
pub fn read_path(tag: &Compound, reference: [i32; 3]) -> PathState {
    let mut path = PathState::default();
    if let Some(Tag::IntArray(stored)) = crate::connection::get(tag, "owner")
        && stored.len() == 3
    {
        path.owner = Some([
            reference[0] + stored[0],
            reference[1] + stored[1],
            reference[2] + stored[2],
        ]);
    }
    if let Some(Tag::IntArray(packed)) = crate::connection::get(tag, "box")
        && packed.len() >= 6
        && packed.len() % 6 == 0
    {
        path.boxes = packed
            .chunks_exact(6)
            .map(|b| {
                [
                    decode(b[0]),
                    decode(b[1]),
                    decode(b[2]),
                    decode(b[3]),
                    decode(b[4]),
                    decode(b[5]),
                ]
            })
            .collect();
    }
    path
}

fn encode(value: f64) -> i32 {
    (value * 4096.0).round() as i32
}

fn decode(value: i32) -> f64 {
    value as f64 / 4096.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::BezierConnection;

    fn bezier() -> Connection {
        Connection::Bezier(BezierConnection::new(
            SimpleConnection::new([3, 64, 3], Direction::East, 0.4),
            Some(SimpleConnection::new([8, 64, 3], Direction::East, -0.3)),
        ))
    }

    #[test]
    fn kind_round_trips_through_ids() {
        for id in [
            "create_hypertube:hypertube",
            "create_hypertube:hypertube_entrance",
            "create_hypertube:hypertube_accelerator",
            "create_hypertube:hypertube_junction",
            "create_hypertube:tube_path",
        ] {
            let kind = TubeKind::from_block_id(id).unwrap();
            assert_eq!(TubeKind::from_block_entity_id(id), Some(kind));
        }
        assert_eq!(TubeKind::from_block_id("minecraft:stone"), None);
    }

    #[test]
    fn connection_slots_fill_and_clear() {
        let mut tube = TubeState::new(TubeKind::Hypertube);
        assert!(tube.has_connection_available());
        assert!(tube.set_connection(Connection::simple([1, 2, 3], Direction::North, 0.0)));
        assert!(tube.set_connection(bezier()));
        assert!(!tube.set_connection(Connection::simple([9, 9, 9], Direction::South, 0.0)));
        assert!(tube.is_connected());
        assert!(!tube.has_connection_available());
        assert!(tube.faces_connectable([0, 0, 0], &[]).is_empty());
        let cleared = tube.clear_connection(&Connection::simple([1, 2, 3], Direction::North, 0.0));
        assert!(cleared);
        assert!(tube.has_connection_available());
        assert!(!tube.clear_connection(&Connection::simple([7, 7, 7], Direction::Up, 0.0)));
    }

    #[test]
    fn connection_in_direction_reads_both_ends() {
        let mut tube = TubeState::new(TubeKind::Hypertube);
        tube.set_connection(bezier());
        assert!(
            tube.connection_in_direction([3, 64, 3], Direction::East)
                .is_some()
        );
        // From the far end the stored direction points back out.
        assert!(
            tube.connection_in_direction([8, 64, 3], Direction::West)
                .is_some()
        );
        assert!(
            tube.connection_in_direction([8, 64, 3], Direction::East)
                .is_none()
        );
    }

    #[test]
    fn faces_connectable_excludes_taken_directions() {
        let mut tube = TubeState::new(TubeKind::Hypertube);
        tube.set_connection(Connection::simple([0, 0, 0], Direction::North, 0.0));
        let faces = tube.faces_connectable([0, 0, 0], &[Direction::North, Direction::South]);
        assert_eq!(faces, vec![Direction::South]);
        // A block with no state-based faces offers every direction.
        let empty = TubeState::new(TubeKind::Entrance);
        assert_eq!(empty.faces_connectable([0, 0, 0], &[]).len(), 6);
    }

    #[test]
    fn tube_nbt_round_trips_connections_and_attachments() {
        let reference = [10, 20, 30];
        let mut tube = TubeState::new(TubeKind::Junction);
        tube.set_connection(bezier());
        tube.set_connection(Connection::simple([11, 20, 30], Direction::Up, 0.65));
        tube.set_attachment(Direction::Down, Some(AttachmentKind::RedstoneDetector));
        tube.set_attachment(Direction::East, Some(AttachmentKind::TubeScanner));

        let mut tag = Compound::new();
        write_tube(&mut tag, reference, &tube);
        let mut read = TubeState::new(TubeKind::Junction);
        read_tube(&tag, reference, &mut read);

        // Curve identity is process-local and not saved, so compare the data.
        let read_connections = read.connections();
        let stored_connections = tube.connections();
        assert_eq!(read_connections.len(), stored_connections.len());
        match (&read_connections[0], &stored_connections[0]) {
            (Connection::Bezier(a), Connection::Bezier(b)) => {
                assert_eq!(a.from, b.from);
                assert_eq!(a.to, b.to);
                assert_eq!(a.curve_points, b.curve_points);
            }
            other => panic!("expected two beziers, got {other:?}"),
        }
        assert_eq!(read_connections[1], stored_connections[1]);
        assert_eq!(read.attachments, tube.attachments);
    }

    #[test]
    fn path_nbt_round_trips_owner_and_boxes() {
        let reference = [-4, 70, 12];
        let path = PathState {
            owner: Some([-1, 70, 12]),
            boxes: vec![
                [0.0, 0.25, 0.5, 1.0, 0.75, 1.0],
                [0.125, 0.0, 0.0, 0.5, 1.0, 0.5],
            ],
        };
        let mut tag = Compound::new();
        write_path(&mut tag, reference, &path);
        let read = read_path(&tag, reference);
        assert_eq!(read.owner, path.owner);
        assert_eq!(read.boxes, path.boxes);
        // Values are stored at 1/4096 resolution.
        assert_eq!(read.boxes[0][1], 0.25);
    }

    #[test]
    fn empty_path_writes_nothing() {
        let mut tag = Compound::new();
        write_path(&mut tag, [0, 0, 0], &PathState::default());
        assert!(tag.is_empty());
        let read = read_path(&tag, [0, 0, 0]);
        assert!(read.owner.is_none());
        assert!(read.boxes.is_empty());
    }

    #[test]
    fn malformed_path_data_is_ignored() {
        let mut tag = Compound::new();
        tag.insert("owner".into(), Tag::IntArray(vec![1]));
        tag.insert("box".into(), Tag::IntArray(vec![1, 2, 3]));
        let read = read_path(&tag, [0, 0, 0]);
        assert!(read.owner.is_none());
        assert!(read.boxes.is_empty());
    }

    #[test]
    fn attachments_serialize_by_vanilla_direction_name() {
        let mut tube = TubeState::new(TubeKind::Entrance);
        tube.set_attachment(Direction::South, Some(AttachmentKind::TubeScanner));
        let mut tag = Compound::new();
        write_tube(&mut tag, [0; 3], &tube);
        let attachments = match crate::connection::get(&tag, "attachments") {
            Some(Tag::Compound(c)) => c,
            _ => panic!("no attachments compound"),
        };
        assert!(matches!(
            attachments.get(&"south".into()),
            Some(Tag::String(_))
        ));
    }

    #[test]
    fn a_cleared_connection_and_the_last_attachment_are_removed_from_a_payload() {
        let mut tube = TubeState::new(TubeKind::Entrance);
        tube.set_connection(Connection::simple([1, 2, 3], Direction::North, 0.0));
        tube.set_attachment(Direction::Up, Some(AttachmentKind::TubeScanner));
        let mut tag = Compound::new();
        write_tube(&mut tag, [0; 3], &tube);
        assert!(crate::connection::get(&tag, "Connection").is_some());
        assert!(crate::connection::get(&tag, "attachments").is_some());

        tube.connections[0] = None;
        tube.attachments = [None; 6];
        write_tube(&mut tag, [0; 3], &tube);
        assert!(crate::connection::get(&tag, "Connection").is_none());
        assert!(crate::connection::get(&tag, "Connection_version").is_none());
        assert!(crate::connection::get(&tag, "attachments").is_none());
    }
}
