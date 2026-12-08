//! Void Chest storage (`ITEMS`), 3-row Chest GUI (`createutilities:void_chest`), and 3-slot
//! Frequency selector GUI (`createutilities:void_frequency`), scoped by `(Option<OwnerUuid>, ChannelKey)`.

use crate::engine::{ChannelKey, ScopedChannel};
use crate::{VOID_NET, saved};
use mod_api::{
    AttachedItems, AttachmentDescriptor, AttachmentKey, ClientHost, Compound, DrawContext, Flow,
    Holder, Host, HostTransaction, ITEM_STACKS, ITEMS, Identifier, ItemPlace, ItemResource,
    ItemStack, LevelRef, MenuClickedEvent, MenuPart, MenuRef, MenuRemovedEvent, MenuReplace,
    MenuScreen, MenuScreenFrame, MenuScreenLayout, MenuScreenOpen, ModMenuOpen, PlayerRef,
    Registrar, ResourceHandler, ScreenSlot, ServerHost, StackList, Tag, Text,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

pub const BLOCK: &str = "createutilities:void_chest";
pub const CHEST_MENU: &str = "createutilities:void_chest";
pub const FREQ_MENU: &str = "createutilities:void_frequency";
const SLOT_COUNT: usize = 64;
const CHEST_SLOTS: usize = 27;
const FREQ_SLOTS: usize = 3;

type Stacks = StackList<ItemResource>;

/// Replaced by each registration: the game refuses an earlier one's keys.
static KEYS: RwLock<Vec<AttachmentKey<Stacks>>> = RwLock::new(Vec::new());

#[derive(Clone, Debug)]
enum OpenMenuSession {
    Chest {
        window: i32,
        channel: ScopedChannel,
        last_shown: Vec<Option<ItemStack>>,
    },
    Frequency {
        window: i32,
        dim: String,
        pos: [i32; 3],
    },
}

thread_local! {
    /// What each scoped channel holds between level ticks.
    static CHANNEL_MAP: RefCell<BTreeMap<ScopedChannel, Stacks>> = const { RefCell::new(BTreeMap::new()) };
    /// The level the active channels are lent to: `(level, dim, active_channels_by_slot)`.
    static LENT: RefCell<Option<(LevelRef, String, Vec<ScopedChannel>)>> = const { RefCell::new(None) };
    /// Open GUI sessions keyed by player UUID.
    static SESSIONS: RefCell<HashMap<u128, OpenMenuSession>> = RefCell::new(HashMap::new());
    /// The file was read (or there was none): without that nothing is lent and nothing written.
    static OPENED: Cell<bool> = const { Cell::new(false) };
    /// The world was saved while a level held the channels: the file follows as it gives them back.
    static DUE: Cell<bool> = const { Cell::new(false) };
}

struct VoidMenuPart;

#[mod_api::sunrise_part]
impl MenuPart for VoidMenuPart {
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        let Some(session) = SESSIONS.with_borrow(|m| m.get(&event.uuid).cloned()) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(event.uuid) else {
            return Flow::Cancel;
        };
        let Some(menu) = player.container_menu(&*host) else {
            return Flow::Cancel;
        };
        if menu.container_id(&*host) != Some(event.window) {
            return Flow::Continue;
        }
        match session {
            OpenMenuSession::Chest { channel, .. } => {
                handle_chest_click(host, player, menu, &channel, event)
            }
            OpenMenuSession::Frequency { dim, pos, .. } => {
                handle_freq_click(host, player, menu, &dim, pos, event)
            }
        }
    }

    fn menu_removed(&self, _host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        SESSIONS.with_borrow_mut(|m| {
            if m.get(&event.uuid).is_some_and(|s| match s {
                OpenMenuSession::Chest { window, .. }
                | OpenMenuSession::Frequency { window, .. } => *window == event.window,
            }) {
                m.remove(&event.uuid);
            }
        });
    }
}

pub fn register(r: &mut dyn Registrar) {
    let keys: Vec<_> = (0..SLOT_COUNT)
        .filter_map(|i| {
            let id: &'static str =
                Box::leak(format!("createutilities:void_chest_{i}").into_boxed_str());
            let descriptor = AttachmentDescriptor::new(id, Stacks::new);
            r.register_attachment_type(descriptor).ok()
        })
        .collect();
    if let Ok(mut current) = KEYS.write() {
        *current = keys;
    }
    let block = r.block_key(BLOCK);
    r.block_capability(&ITEMS, &block, |_, at, _, _, offer| {
        let slot_idx = LENT.with_borrow(|lent| {
            let (level, dim, active) = lent.as_ref()?;
            if *level != at.level {
                return None;
            }
            let ch = VOID_NET.with_borrow(|n| n.scoped_channel_of(dim, at.pos));
            active.iter().position(|c| c == &ch)
        });
        if let Some(items) = slot_idx.and_then(storage) {
            offer.offer(|| Box::new(items));
        }
    });
    r.menu_part(CHEST_MENU, VoidMenuPart);
    r.menu_part(FREQ_MENU, VoidMenuPart);
    let _ = r.register_menu_screen(CHEST_MENU, Arc::new(void_chest_screen));
    let _ = r.register_menu_screen(FREQ_MENU, Arc::new(void_frequency_screen));
}

fn void_chest_screen(
    _host: &dyn ClientHost,
    _open: MenuScreenOpen<'_>,
) -> Option<MenuScreen> {
    let rows = 3.0_f32;
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 114.0 + rows * 18.0,
        slots: (0..CHEST_SLOTS)
            .map(|i| {
                Some(ScreenSlot {
                    position: [8.0 + (i % 9) as f32 * 18.0, 18.0 + (i / 9) as f32 * 18.0],
                    no_item_icon: None,
                    ..Default::default()
                })
            })
            .collect(),
        inventory_x: 8.0,
        inventory_y: rows * 18.0 + 31.0,
        own_labels: false,
        own_background: true,
        ..Default::default()
    };
    Some(MenuScreen::new(layout).with_draw(|_host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
        let [ox, oy] = frame.origin;
        let top = 3.0 * 18.0 + 17.0;
        draw.sprite(
            "minecraft:gui/container/generic_54",
            [0.0, 0.0, 176.0, top],
            [ox, oy, 176.0, top],
            None,
        );
        draw.sprite(
            "minecraft:gui/container/generic_54",
            [0.0, 126.0, 176.0, 96.0],
            [ox, oy + top, 176.0, 96.0],
            None,
        );
    }))
}

fn void_frequency_screen(
    _host: &dyn ClientHost,
    _open: MenuScreenOpen<'_>,
) -> Option<MenuScreen> {
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 132.0,
        slots: (0..FREQ_SLOTS)
            .map(|i| {
                Some(ScreenSlot {
                    position: [62.0 + i as f32 * 18.0, 18.0],
                    no_item_icon: None,
                    ..Default::default()
                })
            })
            .collect(),
        inventory_x: 8.0,
        inventory_y: 49.0,
        own_labels: false,
        own_background: true,
        ..Default::default()
    };
    Some(MenuScreen::new(layout).with_draw(|_host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
        let [ox, oy] = frame.origin;
        // Draw generic container top (35px) + bottom (96px), covering unused slots and drawing 3 centered slots.
        draw.sprite(
            "minecraft:gui/container/generic_54",
            [0.0, 0.0, 176.0, 35.0],
            [ox, oy, 176.0, 35.0],
            None,
        );
        draw.sprite(
            "minecraft:gui/container/generic_54",
            [0.0, 126.0, 176.0, 96.0],
            [ox, oy + 35.0, 176.0, 96.0],
            None,
        );
        draw.fill([ox + 7.0, oy + 17.0, 162.0, 18.0], 0xFF_C6C6C6);
        for i in 0..FREQ_SLOTS {
            draw.sprite(
                "minecraft:container/slot",
                [0.0, 0.0, 18.0, 18.0],
                [ox + 61.0 + i as f32 * 18.0, oy + 17.0, 18.0, 18.0],
                None,
            );
        }
    }))
}

fn storage(slot: usize) -> Option<AttachedItems> {
    let keys = KEYS.read().ok()?;
    let key = keys.get(slot)?;
    Some(AttachedItems::new(key, Holder::Level, CHEST_SLOTS, 64, |_| true))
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
        Ok(data) => match data.as_ref().map_or_else(|| Some(BTreeMap::new()), decode) {
            Some(channels) => {
                CHANNEL_MAP.set(channels);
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
    let Some(mut data) = CHANNEL_MAP.with_borrow(|c| encode(c)) else {
        log::error!("{}: not written: an item can't be saved", path.display());
        return;
    };
    crate::write_blocks(&mut data);
    if let Err(e) = saved::write_file(&path, data) {
        log::error!("{}: not written: {e}", path.display());
    }
}

fn encode_scoped_key(c: &mut Compound, key: &ScopedChannel) {
    if let Some(owner) = key.0 {
        saved::put(c, "Owner", Tag::String(format!("{owner:032x}").as_str().into()));
    }
    match &key.1 {
        ChannelKey::Indexed(i) => saved::put(c, "Channel", Tag::Int(i32::from(*i))),
        ChannelKey::Frequency(f) => {
            let list = Tag::List(f.iter().map(|s| Tag::String(s.as_str().into())).collect());
            saved::put(c, "Freq", list);
        }
    }
}

pub(crate) fn decode_scoped_key(c: &Compound) -> ScopedChannel {
    let owner = saved::text(c, "Owner").and_then(|s| u128::from_str_radix(&s, 16).ok());
    let key = match c.get(&"Freq".into()) {
        Some(Tag::List(items)) if items.len() == 3 => {
            let mut arr = [String::new(), String::new(), String::new()];
            for (dst, tag) in arr.iter_mut().zip(items.iter()) {
                if let Tag::String(s) = tag {
                    *dst = s.to_string_lossy();
                }
            }
            ChannelKey::from_frequency(arr)
        }
        _ => ChannelKey::Indexed((saved::int(c, "Channel").rem_euclid(16)) as u8),
    };
    (owner, key)
}

fn encode(channels: &BTreeMap<ScopedChannel, Stacks>) -> Option<Compound> {
    let cx = mod_api::CodecContext::default();
    let mut entries = Vec::new();
    for (scoped, stacks) in channels {
        if stacks.is_empty() {
            continue;
        }
        let mut entry = (ITEM_STACKS.encode)(stacks, &cx).ok()?.unwrap_or_default();
        encode_scoped_key(&mut entry, scoped);
        entries.push(entry);
    }
    Some(Compound::from([(
        "ScopedChannels".into(),
        saved::list(entries.into_iter()),
    )]))
}

fn decode(data: &Compound) -> Option<BTreeMap<ScopedChannel, Stacks>> {
    let cx = mod_api::CodecContext::default();
    let mut map = BTreeMap::new();
    let scoped = saved::entries(data, "ScopedChannels");
    if !scoped.is_empty() {
        for entry in scoped {
            let key = decode_scoped_key(entry);
            let stacks = (ITEM_STACKS.decode)(entry, &cx).ok()?;
            if !stacks.is_empty() {
                map.insert(key, stacks);
            }
        }
        return Some(map);
    }
    // Backwards compatibility with legacy un-scoped `"Channels"` list.
    for (idx, entry) in saved::entries(data, "Channels").into_iter().enumerate() {
        let stacks = (ITEM_STACKS.decode)(entry, &cx).ok()?;
        if !stacks.is_empty() {
            map.insert((None, ChannelKey::Indexed(idx as u8)), stacks);
        }
    }
    Some(map)
}

/// The world closed. A save that still waits for a level whose tick failed is made now.
pub fn close(host: &dyn ServerHost) {
    LENT.set(None);
    SESSIONS.with_borrow_mut(HashMap::clear);
    if DUE.get() {
        save(host);
    }
    forget();
}

fn forget() {
    CHANNEL_MAP.with_borrow_mut(BTreeMap::clear);
    LENT.set(None);
    SESSIONS.with_borrow_mut(HashMap::clear);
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
    take_back(host, level);
    LENT.set(None);
    let keys = keys();
    if !OPENED.get() || keys.len() != SLOT_COUNT {
        return false;
    }
    let active_channels: Vec<ScopedChannel> = VOID_NET.with_borrow(|n| {
        let mut set = std::collections::BTreeSet::new();
        for (d, pos) in n.block_channel.keys() {
            if d == dim {
                set.insert(n.scoped_channel_of(d, *pos));
            }
        }
        // Always include default public channel 0 in case a freshly placed Void Chest hasn't been wrenched yet.
        set.insert((None, ChannelKey::Indexed(0)));
        set.into_iter().take(SLOT_COUNT).collect()
    });
    for (i, ch) in active_channels.iter().enumerate() {
        let now = CHANNEL_MAP.with_borrow(|m| m.get(ch).cloned().unwrap_or_default());
        let Some(held) = read(host, &keys[i]) else {
            return false;
        };
        if !equal(&held, &now) && keys[i].set(host, Holder::Level, now).is_err() {
            return false;
        }
    }
    LENT.set(Some((level, dim.to_owned(), active_channels)));
    true
}

/// The level's turn ends: its copies are the channels now.
pub fn take_back(host: &mut dyn ServerHost, level: LevelRef) {
    let taken = LENT.with_borrow_mut(|l| {
        if l.as_ref().is_none_or(|(lent, _, _)| *lent != level) {
            return None;
        }
        l.take()
    });
    let Some((_, _, active_channels)) = taken else {
        return;
    };
    let keys = keys();
    for (i, ch) in active_channels.into_iter().enumerate() {
        if let Some(key) = keys.get(i) {
            match read(host, key) {
                Some(held) => CHANNEL_MAP.with_borrow_mut(|m| {
                    if held.is_empty() {
                        m.remove(&ch);
                    } else {
                        m.insert(ch, held);
                    }
                }),
                None => log::error!("void chest slot {i}: the level's copy can't be read back"),
            }
        }
    }
    if DUE.get() {
        save(host);
    }
}

/// Sync any open Void Chest menus in `level` when external hoppers/funnels changed the channel.
pub fn sync_open_menus(host: &mut dyn ServerHost) {
    let entries: Vec<(u128, i32, ScopedChannel, Vec<Option<ItemStack>>)> =
        SESSIONS.with_borrow(|m| {
            m.iter()
                .filter_map(|(&uuid, s)| match s {
                    OpenMenuSession::Chest {
                        window,
                        channel,
                        last_shown,
                    } => Some((uuid, *window, channel.clone(), last_shown.clone())),
                    _ => None,
                })
                .collect()
        });
    for (uuid, window, ch, last_shown) in entries {
        let Some(player) = host.player(uuid) else {
            continue;
        };
        let Some(menu) = player.container_menu(&*host) else {
            continue;
        };
        if menu.container_id(&*host) != Some(window) {
            continue;
        }
        let items = CHANNEL_MAP.with_borrow(|m| stacks_to_items(m.get(&ch)));
        if !items_eq(&items, &last_shown) && menu.set_items(host, items.clone()).is_ok() {
            SESSIONS.with_borrow_mut(|m| {
                if let Some(OpenMenuSession::Chest { last_shown, .. }) = m.get_mut(&uuid) {
                    *last_shown = items;
                }
            });
        }
    }
}

pub fn open_chest_gui(
    host: &mut dyn ServerHost,
    dim: &str,
    pos: [i32; 3],
    player: PlayerRef,
) -> bool {
    let h: &dyn Host = &*host;
    let Some(key) = h
        .menu_keys()
        .into_iter()
        .find(|m| m.id(h).is_some_and(|id| id.as_str() == CHEST_MENU))
    else {
        return false;
    };
    let scoped = VOID_NET.with_borrow(|n| n.scoped_channel_of(dim, pos));
    let title = Text::translate(
        "createutilities.sunrise.void_chest_title",
        vec![Text::literal(scoped.1.display_label())],
    );
    let mut request = ModMenuOpen::new(key, title);
    request.replace = MenuReplace::CloseFirst;
    let Ok(Some(menu)) = player.open_mod_menu(host, request) else {
        return false;
    };
    let Some(window) = menu.container_id(&*host) else {
        return false;
    };
    let items = CHANNEL_MAP.with_borrow(|m| stacks_to_items(m.get(&scoped)));
    let _ = menu.set_items(host, items.clone());
    SESSIONS.with_borrow_mut(|m| {
        m.insert(
            player.uuid(),
            OpenMenuSession::Chest {
                window,
                channel: scoped,
                last_shown: items,
            },
        );
    });
    true
}

pub fn open_frequency_gui(
    host: &mut dyn ServerHost,
    dim: &str,
    pos: [i32; 3],
    player: PlayerRef,
) -> bool {
    let h: &dyn Host = &*host;
    let Some(key) = h
        .menu_keys()
        .into_iter()
        .find(|m| m.id(h).is_some_and(|id| id.as_str() == FREQ_MENU))
    else {
        return false;
    };
    let title = Text::translate("createutilities.sunrise.void_frequency_title", vec![]);
    let mut request = ModMenuOpen::new(key, title);
    request.replace = MenuReplace::CloseFirst;
    let Ok(Some(menu)) = player.open_mod_menu(host, request) else {
        return false;
    };
    let Some(window) = menu.container_id(&*host) else {
        return false;
    };
    let freq = VOID_NET.with_borrow(|n| n.channel_of(dim, pos).as_frequency());
    let items = freq_to_items(&*host, &freq);
    let _ = menu.set_items(host, items);
    SESSIONS.with_borrow_mut(|m| {
        m.insert(
            player.uuid(),
            OpenMenuSession::Frequency {
                window,
                dim: dim.to_owned(),
                pos,
            },
        );
    });
    true
}

fn handle_freq_click(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    menu: MenuRef,
    dim: &str,
    pos: [i32; 3],
    event: &MenuClickedEvent<'_>,
) -> Flow {
    let Ok(slot) = usize::try_from(event.slot) else {
        return Flow::Continue;
    };
    if slot >= FREQ_SLOTS {
        return Flow::Continue;
    }
    let Some(level) = player.level(&*host) else {
        return Flow::Cancel;
    };
    let mut freq = VOID_NET.with_borrow(|n| n.channel_of(dim, pos).as_frequency());
    let carried = menu.carried(&*host).flatten();
    if event.button == 1 || carried.is_none() {
        freq[slot].clear();
    } else if let Some(c) = carried {
        freq[slot] = c.item().id(&*host).unwrap_or_default().to_owned();
    }
    let next_key = ChannelKey::from_frequency(freq.clone());
    crate::apply_channel_switch(host, level, dim, pos, next_key);
    let items = freq_to_items(&*host, &freq);
    let _ = menu.set_items(host, items);
    Flow::Cancel
}

fn handle_chest_click(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    menu: MenuRef,
    channel: &ScopedChannel,
    event: &MenuClickedEvent<'_>,
) -> Flow {
    let Ok(slot) = usize::try_from(event.slot) else {
        return Flow::Continue;
    };
    if slot >= CHEST_SLOTS {
        // Shift-click from player inventory into chest:
        if event.mode == 1 {
            let inv_idx = slot - CHEST_SLOTS;
            if inv_idx < 36 {
                let player_slot = if inv_idx < 27 { inv_idx + 9 } else { inv_idx - 27 };
                if let Some(stack) = menu.slot(&*host, slot).flatten() {
                    let rem = CHANNEL_MAP.with_borrow_mut(|m| {
                        let list = m.entry(channel.clone()).or_default();
                        let res = insert_into_stacks(list, &stack);
                        if list.is_empty() {
                            m.remove(channel);
                        }
                        res
                    });
                    let _ = player.set_inventory_slot(host, player_slot as u32, rem);
                    sync_chest_menu(host, player.uuid(), menu, channel);
                    return Flow::Cancel;
                }
            }
        }
        return Flow::Continue;
    }

    // Chest slot 0..27 clicked:
    if event.mode == 1 {
        // Quick-move out of chest to player inventory:
        let taken = CHANNEL_MAP.with_borrow_mut(|m| {
            let list = m.get_mut(channel)?;
            let (res, count) = list.remove(&slot)?;
            if list.is_empty() {
                m.remove(channel);
            }
            Some((res, count))
        });
        if let Some((res, count)) = taken
            && let Some(stack) = res.to_stack(count)
            && let Ok(Some(rest)) = player.give_stack(host, stack)
        {
            CHANNEL_MAP.with_borrow_mut(|m| {
                m.entry(channel.clone())
                    .or_default()
                    .insert(slot, (ItemResource::of(&rest), rest.count()));
            });
        }
        sync_chest_menu(host, player.uuid(), menu, channel);
        return Flow::Cancel;
    }

    if event.mode != 0 {
        return Flow::Cancel;
    }

    let carried = menu.carried(&*host).flatten();
    let cur_slot = CHANNEL_MAP.with_borrow(|m| m.get(channel).and_then(|l| l.get(&slot).cloned()));
    let mut new_carried = carried.clone();
    let mut new_slot = cur_slot.clone();

    match (event.button, carried, cur_slot) {
        (0, None, Some((r, n))) => {
            new_carried = r.to_stack(n);
            new_slot = None;
        }
        (0, Some(c), None) => {
            new_slot = Some((ItemResource::of(&c), c.count()));
            new_carried = None;
        }
        (0, Some(c), Some((r, n))) => {
            if ItemResource::of(&c).matches(r.as_stack()) {
                let space = 64_u32.saturating_sub(n);
                let move_n = c.count().min(space);
                new_slot = Some((r, n + move_n));
                new_carried = (c.count() > move_n).then(|| c.shrink(move_n)).flatten();
            } else {
                new_slot = Some((ItemResource::of(&c), c.count()));
                new_carried = r.to_stack(n);
            }
        }
        (1, None, Some((r, n))) => {
            let take = n.div_ceil(2);
            let leave = n - take;
            new_carried = r.to_stack(take);
            new_slot = (leave > 0).then_some((r, leave));
        }
        (1, Some(c), None) => {
            new_slot = Some((ItemResource::of(&c), 1));
            new_carried = (c.count() > 1).then(|| c.shrink(1)).flatten();
        }
        (1, Some(c), Some((r, n))) => {
            if ItemResource::of(&c).matches(r.as_stack()) && n < 64 {
                new_slot = Some((r, n + 1));
                new_carried = (c.count() > 1).then(|| c.shrink(1)).flatten();
            }
        }
        _ => {}
    }

    let cursor_written = host
        .transaction(|host, tx| replace_place(host, tx, &menu.cursor(), new_carried.as_ref()))
        .is_ok();
    if cursor_written {
        CHANNEL_MAP.with_borrow_mut(|m| match new_slot {
            Some(entry) => {
                m.entry(channel.clone()).or_default().insert(slot, entry);
            }
            None => {
                if let Some(list) = m.get_mut(channel) {
                    list.remove(&slot);
                    if list.is_empty() {
                        m.remove(channel);
                    }
                }
            }
        });
        sync_chest_menu(host, player.uuid(), menu, channel);
    }
    Flow::Cancel
}

fn replace_place(
    host: &mut dyn ServerHost,
    tx: &mod_api::TransactionContext,
    place: &ItemPlace,
    to: Option<&ItemStack>,
) -> Result<(), ()> {
    if let Some(old) = place.with_stack(host, |s| s.project()).flatten() {
        let n = old.count();
        if place.extract(host, tx, &ItemResource::of(&old), n) != Ok(n) {
            return Err(());
        }
    }
    if let Some(new) = to {
        let n = new.count();
        if place.insert(host, tx, &ItemResource::of(new), n) != Ok(n) {
            return Err(());
        }
    }
    Ok(())
}

fn insert_into_stacks(list: &mut Stacks, stack: &ItemStack) -> Option<ItemStack> {
    let mut rem = stack.count();
    let res = ItemResource::of(stack);
    for (_, (r, n)) in list.iter_mut() {
        if rem == 0 {
            break;
        }
        if res.matches(r.as_stack()) && *n < 64 {
            let add = rem.min(64 - *n);
            *n += add;
            rem -= add;
        }
    }
    for slot in 0..CHEST_SLOTS {
        if rem == 0 {
            break;
        }
        if !list.contains_key(&slot) {
            let add = rem.min(64);
            list.insert(slot, (res.clone(), add));
            rem -= add;
        }
    }
    (rem > 0).then(|| stack.clone().shrink(stack.count() - rem)).flatten()
}

fn sync_chest_menu(host: &mut dyn ServerHost, uuid: u128, menu: MenuRef, channel: &ScopedChannel) {
    let items = CHANNEL_MAP.with_borrow(|m| stacks_to_items(m.get(channel)));
    let _ = menu.set_items(host, items.clone());
    SESSIONS.with_borrow_mut(|m| {
        if let Some(OpenMenuSession::Chest { last_shown, .. }) = m.get_mut(&uuid) {
            *last_shown = items;
        }
    });
}

fn stacks_to_items(stacks: Option<&Stacks>) -> Vec<Option<ItemStack>> {
    (0..CHEST_SLOTS)
        .map(|i| {
            stacks
                .and_then(|s| s.get(&i))
                .and_then(|(r, n)| r.to_stack(*n))
        })
        .collect()
}

fn freq_to_items(host: &dyn Host, freq: &[String; 3]) -> Vec<Option<ItemStack>> {
    freq.iter()
        .map(|id| {
            if id.is_empty() {
                None
            } else {
                let ident = Identifier::parse(id).ok()?;
                let key = host.item_key(&ident)?;
                ItemStack::new(key, 1)
            }
        })
        .collect()
}

fn items_eq(a: &[Option<ItemStack>], b: &[Option<ItemStack>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b.iter()).all(|(x, y)| match (x, y) {
            (None, None) => true,
            (Some(x), Some(y)) => {
                x.count() == y.count() && ItemResource::of(x).matches(y)
            }
            _ => false,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::*;
    use mod_api::testing::{FakeHost, with_mods};
    use mod_api::{Identifier, ItemStack, ModEntry};

    #[derive(Default)]
    struct TestVoidChestMod;

    #[mod_api::sunrise_mod]
    impl mod_api::Hooks for TestVoidChestMod {
        fn register(&self, r: &mut dyn Registrar, _cx: &mod_api::RegistrationContext) {
            super::register(r);
        }
    }

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new(
            "createutilities",
            Box::new(TestVoidChestMod),
        )]
    }

    fn in_world(test: impl FnOnce(ItemResource)) {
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
            VOID_NET.with_borrow_mut(crate::engine::VoidNetwork::clear);
        });
    }

    fn opened(channels: BTreeMap<ScopedChannel, Stacks>) {
        forget();
        CHANNEL_MAP.set(channels);
        OPENED.set(true);
    }

    #[test]
    fn a_channel_is_one_store_across_levels_and_scoped_by_owner() {
        in_world(|dirt| {
            let (mut over, mut nether) = (FakeHost::new(), FakeHost::new());
            nether.level = mod_api::testing::FakeLevel::new("minecraft:the_nether");
            let (o, n) = (over.level.level(), nether.level.level());

            VOID_NET.with_borrow_mut(|net| {
                net.block_channel
                    .insert(("minecraft:overworld".into(), [0, 64, 0]), ChannelKey::Indexed(3));
                net.block_channel
                    .insert(("minecraft:the_nether".into(), [1, 64, 1]), ChannelKey::Indexed(3));
                // Private chest owned by player 77 on channel 3 in overworld
                net.block_channel
                    .insert(("minecraft:overworld".into(), [5, 64, 5]), ChannelKey::Indexed(3));
                net.block_owner.insert(("minecraft:overworld".into(), [5, 64, 5]), 77);
            });

            opened(BTreeMap::new());
            assert!(lend(&mut over, o, "minecraft:overworld"));
            let (pub_idx, priv_idx) = LENT.with_borrow(|l| {
                let active = &l.as_ref().unwrap().2;
                (
                    active.iter().position(|c| c == &(None, ChannelKey::Indexed(3))).unwrap(),
                    active
                        .iter()
                        .position(|c| c == &(Some(77), ChannelKey::Indexed(3)))
                        .unwrap(),
                )
            });
            let pub_chest = storage(pub_idx).unwrap();
            let priv_chest = storage(priv_idx).unwrap();

            assert_eq!(over.transaction(|h, tx| pub_chest.insert(h, tx, &dirt, 100)), Ok(100));
            // Private chest on same index 3 is empty!
            assert_eq!(priv_chest.amount(&mut over, 0), 0);
            take_back(&mut over, o);

            assert!(lend(&mut nether, n, "minecraft:the_nether"));
            let n_pub_idx = LENT.with_borrow(|l| {
                l.as_ref()
                    .unwrap()
                    .2
                    .iter()
                    .position(|c| c == &(None, ChannelKey::Indexed(3)))
                    .unwrap()
            });
            let n_pub = storage(n_pub_idx).unwrap();
            assert_eq!(nether.transaction(|h, tx| n_pub.extract_at(h, tx, 0, &dirt, 64)), Ok(64));
            take_back(&mut nether, n);

            assert_eq!(
                CHANNEL_MAP.with_borrow(|m| m
                    .get(&(None, ChannelKey::Indexed(3)))
                    .map(|s| s.values().map(|(_, n)| n).sum::<u32>())),
                Some(36)
            );
        });
    }

    #[test]
    fn the_file_holds_scoped_channels_across_save_and_load() {
        in_world(|dirt| {
            let mut nether = FakeHost::new();
            nether.level = mod_api::testing::FakeLevel::new("minecraft:the_nether");
            let n = nether.level.level();
            let freq_key = (
                Some(42),
                ChannelKey::Frequency([
                    "minecraft:dirt".into(),
                    "".into(),
                    "minecraft:stone".into(),
                ]),
            );
            VOID_NET.with_borrow_mut(|net| {
                net.block_channel
                    .insert(("minecraft:the_nether".into(), [0, 64, 0]), freq_key.1.clone());
                net.block_owner
                    .insert(("minecraft:the_nether".into(), [0, 64, 0]), 42);
            });
            opened(BTreeMap::new());
            assert!(lend(&mut nether, n, "minecraft:the_nether"));
            let idx = LENT.with_borrow(|l| {
                l.as_ref().unwrap().2.iter().position(|c| c == &freq_key).unwrap()
            });
            let chest = storage(idx).unwrap();
            assert_eq!(nether.transaction(|h, tx| chest.insert(h, tx, &dirt, 70)), Ok(70));
            take_back(&mut nether, n);

            let dir = std::env::temp_dir().join(format!("void_chests_{}", std::process::id()));
            let path = dir.join("createutilities").join("void_chests.nbt");
            let data = CHANNEL_MAP.with_borrow(|c| encode(c)).unwrap();
            saved::write_file(&path, data).unwrap();
            let back = decode(&saved::read_file(&path).unwrap().unwrap()).unwrap();
            assert_eq!(
                back.get(&freq_key).map(|s| s.values().map(|(_, n)| n).sum::<u32>()),
                Some(70)
            );
            std::fs::remove_dir_all(dir).unwrap();
        });
    }
}
