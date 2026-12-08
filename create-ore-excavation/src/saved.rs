//! The mod's machine state, saved with the world in a file of its folder: `<namespace>/<path>.nbt`
//! for the id it is registered with.
//!
//! It is read as the overworld opens, before anything ticks, and written with each save of the
//! world. No level's tick is involved: the game skips a level nobody is in, the overworld too.
//!
//! Earlier versions kept it in an attachment on the overworld, which is still read when there is
//! no file.
#![allow(dead_code)]

use mod_api::{
    AttachmentCodec, AttachmentDescriptor, AttachmentKey, Compound, Holder, Registrar, ServerHost,
    Tag,
};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

const OVERWORLD: &str = "minecraft:overworld";

/// Replaced by each registration: the game refuses an earlier one's key.
static KEY: RwLock<Option<(&str, AttachmentKey<Compound>)>> = RwLock::new(None);

thread_local! {
    /// The state was read, or there was none: without that nothing is written over it.
    static OPENED: Cell<bool> = const { Cell::new(false) };
}

pub fn register(r: &mut dyn Registrar, id: &'static str) {
    let descriptor = AttachmentDescriptor::new(id, Compound::new).serialize(AttachmentCodec {
        encode: |data, _| Ok(Some(data.clone())),
        decode: |data, _| Ok(data.clone()),
    });
    if let Ok(key) = r.register_attachment_type(descriptor)
        && let Ok(mut current) = KEY.write()
    {
        *current = Some((id, key));
    }
}

/// The world closed: the next one is read again.
pub fn forget() {
    OPENED.set(false);
}

/// For `level_load`: reads the state as the overworld opens, the first level to.
pub fn open(host: &mut dyn ServerHost, dimension: &str, read: impl FnOnce(&Compound)) {
    if dimension != OVERWORLD {
        return;
    }
    OPENED.set(false);
    let Some((id, key)) = KEY.read().ok().and_then(|k| k.clone()) else {
        return;
    };
    let Some(path) = path(host, id) else {
        log::error!("{id}: the world has no folder: nothing is read or saved");
        return;
    };
    let data = read_file(&path).and_then(|file| match file {
        Some(data) => Ok(Some(data)),
        None => key
            .get_existing(host, Holder::Level, |data| data.cloned())
            .map_err(|e| format!("the overworld's attachment: {e:?}")),
    });
    match data {
        Ok(data) => {
            if let Some(data) = &data {
                read(data);
            }
            OPENED.set(true);
        }
        Err(e) => log::error!("{}: not read, and not saved over: {e}", path.display()),
    }
}

/// For `world_saved`: writes the state beside the world just saved.
pub fn save(host: &dyn ServerHost, write: impl FnOnce() -> Compound) {
    if !OPENED.get() {
        return;
    }
    let id = KEY.read().ok().and_then(|k| k.as_ref().map(|(id, _)| *id));
    if let Some(path) = id.and_then(|id| path(host, id))
        && let Err(e) = write_file(&path, write())
    {
        log::error!("{}: not written: {e}", path.display());
    }
}

/// The file of `namespace:path` in the open world's folder.
pub fn path(host: &dyn ServerHost, id: &str) -> Option<PathBuf> {
    let (namespace, name) = id.split_once(':')?;
    Some(
        host.world_dir()?
            .join(namespace)
            .join(format!("{name}.nbt")),
    )
}

/// `None` when there is no file yet.
pub fn read_file(path: &Path) -> Result<Option<Compound>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    match Tag::from_network_bytes(&bytes, Some(1 << 28)) {
        Ok((Tag::Compound(data), _)) => Ok(Some(data)),
        Ok(_) => Err("not a compound".into()),
        Err(e) => Err(format!("{e:?}")),
    }
}

/// Beside the file first, so that a crash leaves the old one or the new one whole.
pub fn write_file(path: &Path, data: Compound) -> Result<(), String> {
    let bytes = Tag::Compound(data)
        .to_network_bytes()
        .map_err(|e| format!("{e:?}"))?;
    let text = |e: std::io::Error| e.to_string();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(text)?;
    }
    let new = path.with_extension("nbt_new");
    let mut out = std::fs::File::create(&new).map_err(text)?;
    std::io::Write::write_all(&mut out, &bytes).map_err(text)?;
    out.sync_all().map_err(text)?;
    std::fs::rename(&new, path).map_err(text)
}

/// A compound naming a block.
pub fn at(dim: &str, pos: [i32; 3]) -> Compound {
    Compound::from([
        ("Dim".into(), Tag::String(dim.into())),
        ("Pos".into(), Tag::IntArray(pos.to_vec())),
    ])
}

/// The block a compound names.
pub fn place(c: &Compound) -> Option<(String, [i32; 3])> {
    Some((text(c, "Dim")?, position(c, "Pos")?))
}

pub fn position(c: &Compound, key: &str) -> Option<[i32; 3]> {
    match c.get(&key.into()) {
        Some(Tag::IntArray(v)) => v.as_slice().try_into().ok(),
        _ => None,
    }
}

pub fn put(c: &mut Compound, key: &str, tag: Tag) {
    c.insert(key.into(), tag);
}

pub fn text(c: &Compound, key: &str) -> Option<String> {
    match c.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// An int, or 0.
pub fn int(c: &Compound, key: &str) -> i32 {
    match c.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        _ => 0,
    }
}

/// A long, or 0.
pub fn long(c: &Compound, key: &str) -> i64 {
    match c.get(&key.into()) {
        Some(Tag::Long(v)) => *v,
        _ => 0,
    }
}

pub fn list(entries: impl Iterator<Item = Compound>) -> Tag {
    Tag::List(entries.map(Tag::Compound).collect())
}

pub fn entries<'a>(c: &'a Compound, key: &str) -> Vec<&'a Compound> {
    match c.get(&key.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Compound(c) => Some(c),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_and_its_values_read_back() {
        let mut c = at("minecraft:the_nether", [1, -2, 3]);
        put(&mut c, "Fe", Tag::Long(1 << 40));
        let data = Compound::from([("Nodes".into(), list([c].into_iter()))]);
        let read = entries(&data, "Nodes");
        assert_eq!(
            place(read[0]),
            Some(("minecraft:the_nether".into(), [1, -2, 3]))
        );
        assert_eq!((long(read[0], "Fe"), int(read[0], "Fe")), (1 << 40, 0));
    }

    #[test]
    fn a_file_reads_back_and_a_broken_one_is_not_an_empty_one() {
        let dir = std::env::temp_dir().join(format!(
            "saved_{}_{}",
            module_path!().replace("::", "_"),
            std::process::id()
        ));
        let path = dir.join("mod").join("machines.nbt");
        assert_eq!(read_file(&path), Ok(None), "a new world");
        let data = Compound::from([("Charge".into(), Tag::Int(7))]);
        write_file(&path, data.clone()).unwrap();
        write_file(&path, data.clone()).unwrap();
        assert_eq!(read_file(&path), Ok(Some(data)));
        std::fs::write(&path, [1, 2, 3]).unwrap();
        assert!(read_file(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
