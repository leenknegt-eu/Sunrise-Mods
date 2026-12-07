//! The void chest's storage (`VoidChestInventory`): 27 slots a channel, shared by every chest on
//! it in every level, offered to hoppers and to Create's funnels, chutes and arms as `ITEMS`.
//!
//! The game rolls back a transfer that is only tried, or fails, in the current level's
//! attachments, not in a mod's memory or another level's. So a channel is lent out: as a level's
//! tick starts its attachment gets the channel as it is, the level's transfers use that copy, and
//! what it then holds is taken back as the tick ends. Levels tick one after another, so no two
//! hold a channel at once, and outside that window a chest offers nothing.
//!
//! The attachments aren't saved: an idle level, the overworld too, doesn't tick, so its copy may
//! be old. The channels are a file of the world's folder, written with each save of the world.

use crate::{VOID_NET, saved};
use mod_api::{
    AttachedItems, AttachmentDescriptor, AttachmentKey, Compound, Hand, Holder, HostTransaction,
    ITEM_STACKS, ITEMS, ItemResource, LevelRef, PlayerRef, Registrar, ResourceHandler, ServerHost,
    StackList,
};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::RwLock;

pub const BLOCK: &str = "createutilities:void_chest";
const CHANNELS: usize = 16;
const SLOTS: usize = 27;

type Stacks = StackList<ItemResource>;

/// Replaced by each registration: the game refuses an earlier one's keys.
static KEYS: RwLock<Vec<AttachmentKey<Stacks>>> = RwLock::new(Vec::new());

thread_local! {
    /// What each channel holds, between levels.
    static CHANNEL: RefCell<Vec<Stacks>> = const { RefCell::new(Vec::new()) };
    /// The level the channels are lent to, and its name.
    static LENT: RefCell<Option<(LevelRef, String)>> = const { RefCell::new(None) };
    /// The file was read (or there was none): without that nothing is lent and nothing written.
    static OPENED: Cell<bool> = const { Cell::new(false) };
    /// The world was saved while a level held the channels: the file follows as it gives them back.
    static DUE: Cell<bool> = const { Cell::new(false) };
}

const IDS: [&str; CHANNELS] = [
    "createutilities:void_chest_0",
    "createutilities:void_chest_1",
    "createutilities:void_chest_2",
    "createutilities:void_chest_3",
    "createutilities:void_chest_4",
    "createutilities:void_chest_5",
    "createutilities:void_chest_6",
    "createutilities:void_chest_7",
    "createutilities:void_chest_8",
    "createutilities:void_chest_9",
    "createutilities:void_chest_10",
    "createutilities:void_chest_11",
    "createutilities:void_chest_12",
    "createutilities:void_chest_13",
    "createutilities:void_chest_14",
    "createutilities:void_chest_15",
];

pub fn register(r: &mut dyn Registrar) {
    let keys: Vec<_> = IDS
        .iter()
        .filter_map(|id| {
            let descriptor = AttachmentDescriptor::new(*id, Stacks::new);
            r.register_attachment_type(descriptor).ok()
        })
        .collect();
    if let Ok(mut current) = KEYS.write() {
        *current = keys;
    }
    let block = r.block_key(BLOCK);
    r.block_capability(&ITEMS, &block, |_, at, _, _, offer| {
        let channel = LENT.with_borrow(|lent| {
            let (level, dim) = lent.as_ref()?;
            (*level == at.level)
                .then(|| VOID_NET.with_borrow(|n| usize::from(n.channel_of(dim, at.pos))))
        });
        if let Some(items) = channel.and_then(storage) {
            offer.offer(|| Box::new(items));
        }
    });
}

fn storage(channel: usize) -> Option<AttachedItems> {
    let keys = KEYS.read().ok()?;
    let key = keys.get(channel)?;
    Some(AttachedItems::new(key, Holder::Level, SLOTS, 64, |_| true))
}

fn keys() -> Vec<AttachmentKey<Stacks>> {
    KEYS.read().map(|k| k.clone()).unwrap_or_default()
}

fn file(host: &dyn ServerHost) -> Option<PathBuf> {
    saved::path(host, "createutilities:void_chests")
}

/// The world is open and nothing has ticked: reads the channels.
pub fn open(host: &dyn ServerHost) {
    forget();
    let Some(path) = file(host) else {
        return;
    };
    match saved::read_file(&path) {
        Ok(data) => match data.as_ref().map_or(Some(empty()), decode) {
            Some(channels) => {
                CHANNEL.set(channels);
                if let Some(data) = &data {
                    crate::read_blocks(data);
                }
                OPENED.set(true);
            }
            None => log::error!(
                "{}: the void chests stay closed: an item can't be read",
                path.display()
            ),
        },
        Err(e) => log::error!("{}: the void chests stay closed: {e}", path.display()),
    }
}

/// The world was saved: the channels are written beside it.
pub fn save(host: &dyn ServerHost) {
    if !OPENED.get() {
        return;
    }
    if LENT.with_borrow(Option::is_some) {
        DUE.set(true);
        return;
    }
    DUE.set(false);
    let Some(path) = file(host) else {
        return;
    };
    let Some(mut data) = CHANNEL.with_borrow(|c| encode(c)) else {
        log::error!("{}: not written: an item can't be saved", path.display());
        return;
    };
    crate::write_blocks(&mut data);
    if let Err(e) = saved::write_file(&path, data) {
        log::error!("{}: not written: {e}", path.display());
    }
}

fn empty() -> Vec<Stacks> {
    vec![Stacks::new(); CHANNELS]
}

fn encode(channels: &[Stacks]) -> Option<Compound> {
    let cx = mod_api::CodecContext::default();
    let saved = channels
        .iter()
        .map(|c| (ITEM_STACKS.encode)(c, &cx).ok().map(|o| o.unwrap_or_default()))
        .collect::<Option<Vec<_>>>()?;
    Some(Compound::from([(
        "Channels".into(),
        saved::list(saved.into_iter()),
    )]))
}

fn decode(data: &Compound) -> Option<Vec<Stacks>> {
    let cx = mod_api::CodecContext::default();
    let mut channels = empty();
    let saved = saved::entries(data, "Channels");
    for (channel, saved) in channels.iter_mut().zip(saved) {
        *channel = (ITEM_STACKS.decode)(saved, &cx).ok()?;
    }
    Some(channels)
}

/// The world closed. A save that still waits for a level whose tick failed is made now.
pub fn close(host: &dyn ServerHost) {
    LENT.set(None);
    if DUE.get() {
        save(host);
    }
    forget();
}

fn forget() {
    CHANNEL.with_borrow_mut(Vec::clear);
    LENT.set(None);
    OPENED.set(false);
    DUE.set(false);
}

fn read(host: &mut dyn ServerHost, key: &AttachmentKey<Stacks>) -> Option<Stacks> {
    key.get_existing(host, Holder::Level, |s| s.cloned().unwrap_or_default())
        .ok()
}

fn equal(a: &Stacks, b: &Stacks) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((i, (x, n)), (j, (y, m)))| i == j && n == m && x.matches(y.as_stack()))
}

/// A level's turn starts. False, with nothing lent, when its copies can't be brought up to date.
pub fn lend(host: &mut dyn ServerHost, level: LevelRef, dim: &str) -> bool {
    // Its last turn ended in an error: what it did with the channels counts.
    take_back(host, level);
    LENT.set(None);
    let keys = keys();
    if !OPENED.get() || keys.len() != CHANNELS {
        return false;
    }
    for (i, key) in keys.iter().enumerate() {
        let now = CHANNEL.with_borrow(|c| c[i].clone());
        let Some(held) = read(host, key) else {
            return false;
        };
        if !equal(&held, &now) && key.set(host, Holder::Level, now).is_err() {
            return false;
        }
    }
    LENT.set(Some((level, dim.to_owned())));
    true
}

/// The level's turn ends: its copies are the channels now.
pub fn take_back(host: &mut dyn ServerHost, level: LevelRef) {
    if LENT.with_borrow(|l| l.as_ref().is_none_or(|(lent, _)| *lent != level)) {
        return;
    }
    LENT.set(None);
    for (i, key) in keys().iter().enumerate() {
        match read(host, key) {
            Some(held) => CHANNEL.with_borrow_mut(|c| c[i] = held),
            None => log::error!("void chest channel {i}: the level's copy can't be read back"),
        }
    }
    if DUE.get() {
        save(host);
    }
}

/// A click between ticks: the held stack goes in as far as it fits, or a stack comes out to an
/// empty hand. False when nothing moved.
pub fn click(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    channel: usize,
    player: PlayerRef,
    hand: Hand,
) -> bool {
    let Some(items) = storage(channel) else {
        return false;
    };
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let inside = LENT.with_borrow(|l| l.as_ref().is_some_and(|(lent, _)| *lent == level));
    if !inside && !lend(host, level, dim) {
        return false;
    }
    let held = living
        .with_hand_item(&*host, hand, |s| s.project())
        .flatten();
    let creative = player.is_creative(&*host) == Some(true);
    let moved = host
        .transaction(|host, tx| -> Result<(), ()> {
            let Some(held) = held else {
                let first = (0..SLOTS).find_map(|i| Some((i, items.resource(host, i)?)));
                let (i, item) = first.ok_or(())?;
                let n = items.extract_at(host, tx, i, &item, 64).map_err(drop)?;
                let stack = item.to_stack(n).ok_or(())?;
                return match player.give_stack(host, stack) {
                    Ok(None) => Ok(()),
                    _ => Err(()),
                };
            };
            let item = ItemResource::of(&held);
            let n = items.insert(host, tx, &item, held.count()).map_err(drop)?;
            if n == 0 || (!creative && living.set_hand_item(host, hand, held.shrink(n)) != Ok(true))
            {
                return Err(());
            }
            Ok(())
        })
        .is_ok();
    if !inside {
        take_back(host, level);
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::*;
    use mod_api::testing::{FakeHost, with_mods};
    use mod_api::{Identifier, ItemStack, ModEntry};

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new(
            "createutilities",
            Box::new(crate::CreateUtilities),
        )]
    }

    /// The mod registered, and dirt to move.
    fn in_world(test: impl FnOnce(ItemResource)) {
        // `KEYS` is the process's, and each test registers its own.
        static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _lock = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
            let mut host = FakeHost::new();
            let dirt = Identifier::parse("minecraft:dirt").unwrap();
            host.registries.resolve_items(vec![dirt.clone()]).unwrap();
            let dirt = host.item_key(&dirt).expect("dirt");
            test(ItemResource::of(&ItemStack::new(dirt, 1).unwrap()));
            forget();
        });
    }

    fn opened(channels: Vec<Stacks>) {
        forget();
        CHANNEL.set(channels);
        OPENED.set(true);
    }

    /// Two levels are two hosts here: each keeps its own attachments, as levels do.
    #[test]
    fn a_channel_is_one_store_across_levels_and_a_tried_transfer_changes_nothing() {
        in_world(|dirt| {
            let (mut over, mut nether) = (FakeHost::new(), FakeHost::new());
            nether.level = mod_api::testing::FakeLevel::new("minecraft:the_nether");
            let (o, n) = (over.level.level(), nether.level.level());
            let chest = storage(3).expect("registered");
            let count =
                |host: &mut FakeHost| -> u32 { (0..SLOTS).map(|i| chest.amount(host, i)).sum() };

            assert!(!lend(&mut over, o, "minecraft:overworld"), "not opened");
            opened(empty());
            assert!(lend(&mut over, o, "minecraft:overworld"));
            let went = over.transaction(|h, tx| chest.insert(h, tx, &dirt, 100));
            assert_eq!(went, Ok(100));
            let tried = over.transaction(|h, tx| {
                assert_eq!(chest.extract_at(h, tx, 0, &dirt, 64), Ok(64));
                Err::<(), ()>(())
            });
            assert!(tried.is_err());
            assert_eq!(count(&mut over), 100, "only tried");
            take_back(&mut over, o);

            assert!(lend(&mut nether, n, "minecraft:the_nether"));
            assert_eq!(count(&mut nether), 100);
            let came = nether.transaction(|h, tx| chest.extract_at(h, tx, 0, &dirt, 64));
            assert_eq!(came, Ok(64));
            take_back(&mut nether, n);

            assert!(lend(&mut over, o, "minecraft:overworld"));
            assert_eq!(
                count(&mut over),
                36,
                "what the other level took is gone here"
            );
            take_back(&mut over, o);
        });
    }

    /// The overworld needs no tick for the Nether's changes to be in the file.
    #[test]
    fn the_file_holds_what_the_last_level_left() {
        in_world(|dirt| {
            let mut nether = FakeHost::new();
            nether.level = mod_api::testing::FakeLevel::new("minecraft:the_nether");
            let n = nether.level.level();
            opened(empty());
            assert!(lend(&mut nether, n, "minecraft:the_nether"));
            let chest = storage(3).unwrap();
            let went = nether.transaction(|h, tx| chest.insert(h, tx, &dirt, 70));
            assert_eq!(went, Ok(70));
            take_back(&mut nether, n);

            let dir = std::env::temp_dir().join(format!("void_chests_{}", std::process::id()));
            let path = dir.join("createutilities").join("void_chests.nbt");
            assert!(saved::read_file(&path).unwrap().is_none(), "a new world");
            let data = CHANNEL.with_borrow(|c| encode(c)).unwrap();
            saved::write_file(&path, data).unwrap();
            let back = decode(&saved::read_file(&path).unwrap().unwrap()).unwrap();
            assert!(CHANNEL.with_borrow(|c| c.iter().zip(&back).all(|(a, b)| equal(a, b))));
            assert_eq!(back[3].values().map(|(_, n)| n).sum::<u32>(), 70);
            std::fs::write(&path, [1, 2, 3]).unwrap();
            assert!(
                saved::read_file(&path).is_err(),
                "a broken file is not an empty one"
            );
            std::fs::remove_dir_all(dir).unwrap();
        });
    }
}
