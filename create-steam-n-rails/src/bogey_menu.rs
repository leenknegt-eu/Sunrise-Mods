//! The bogey menu (`BogeyMenuScreen`): with railway casing in hand, a key opens a list of the
//! bogey styles by category, and the one picked is what the player's casing puts on a station's
//! assembly track from then on (`BogeyMenuHandlerServer`, kept until the server stops). The
//! list has no preview of a style and no favourites.
//!
//! Create places its own bogey for such a click and has no way to be asked for another, so the
//! click is noted as it is made and the bogey it placed is swapped at the end of the tick.

use crate::bogeys;
use crate::style_cycle::{self, STANDARD, Size, standard_block, standard_size};
use mod_api::client::widgets::Button;
use mod_api::{
    ClientHost, Hand, KeyConflictContext, KeyRegistration, LevelRef, PayloadId, PlayerRef,
    Registrar, ScreenInitPostEvent, ScreenRenderPostEvent, ServerHost, Text, ToServer, Wire,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::OnceLock;

const MOD_ID: &str = "railways";
const KEY: &str = "bogey_menu";
pub const CASING: &str = "create:railway_casing";

/// The categories, by the key of their title and their styles' cycle group.
pub const CATEGORIES: [(&str, &str); 7] = [
    ("create.gui.bogey_menu.category.standard", STANDARD),
    (
        "railways.gui.bogey_menu.category.singleaxles",
        "railways:singleaxles",
    ),
    (
        "railways.gui.bogey_menu.category.doubleaxles",
        "railways:doubleaxles",
    ),
    (
        "railways.gui.bogey_menu.category.tripleaxles",
        "railways:tripleaxles",
    ),
    (
        "railways.gui.bogey_menu.category.quadrupleaxles",
        "railways:quadrupleaxles",
    ),
    (
        "railways.gui.bogey_menu.category.quintupleaxles",
        "railways:quintupleaxles",
    ),
    (
        "railways.gui.bogey_menu.category.sextupleaxles",
        "railways:sextupleaxles",
    ),
];

/// A style picked in the menu, with the size, which only Create's own has two of.
#[derive(Clone, Debug, PartialEq, Eq, Wire)]
struct Pick {
    style: String,
    large: bool,
}

impl Pick {
    /// The block it puts on the track, `None` for a style the menu doesn't have.
    fn block(&self) -> Option<String> {
        if self.style == STANDARD {
            let size = if self.large { Size::Large } else { Size::Small };
            return Some(standard_block(size).to_owned());
        }
        listed(&self.style)
            .then(|| bogeys::style_block(&self.style))?
            .map(|(block, _)| block)
    }
}

/// Whether the menu has a style of the mod's. A handcar is placed from its item, not from here.
fn listed(style: &str) -> bool {
    bogeys::STYLES.iter().any(|(path, group, _)| {
        style.strip_prefix("railways:") == Some(*path)
            && CATEGORIES.iter().any(|(_, listed)| listed == group)
    })
}

/// The picks a category offers.
fn picks(group: &str) -> Vec<Pick> {
    let standard = [false, true].map(|large| Pick {
        style: STANDARD.to_owned(),
        large,
    });
    let own = bogeys::STYLES.iter().filter(|(_, of, _)| *of == group);
    let own = own.map(|(path, ..)| Pick {
        style: format!("railways:{path}"),
        large: false,
    });
    let standard = standard.into_iter().filter(|_| group == STANDARD);
    standard.chain(own).collect()
}

/// Its name on a button.
fn label(pick: &Pick) -> Text {
    let name = bogeys::name(&pick.style);
    if pick.style != STANDARD {
        return name;
    }
    let size = match pick.large {
        false => "block.create.small_bogey",
        true => "block.create.large_bogey",
    };
    name.append(Text::literal(": "))
        .append(Text::translate(size, Vec::new()))
}

/// A bogey to come of a click: where, as what, and how many ticks it is still waited for.
struct Awaited {
    dimension: String,
    pos: [i32; 3],
    pick: Pick,
    ticks: u8,
}

static TO_SERVER: OnceLock<ToServer<Pick>> = OnceLock::new();

thread_local! {
    /// What each player picked.
    static PICKED: RefCell<HashMap<u128, Pick>> = RefCell::new(HashMap::new());
    static AWAITED: RefCell<Vec<Awaited>> = const { RefCell::new(Vec::new()) };
    /// The category the menu shows.
    static CATEGORY: Cell<usize> = const { Cell::new(0) };
}

pub fn register(r: &mut dyn Registrar) {
    r.register_key_mapping(
        KeyRegistration::new(KEY, "key.keyboard.left.alt")
            .label("railways.keyinfo.bogey_menu")
            .category("key.categories.railways")
            .context(KeyConflictContext::InGame),
    );
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let to_server = view.play_to_server_typed::<Pick>(
        PayloadId("railways:pick_bogey_style".into()),
        |pick, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            choose(player.uuid(), pick);
            Ok(())
        },
    );
    let _ = TO_SERVER.set(to_server);
}

/// Keep a player's pick, unless it is of no style in the menu.
fn choose(player: u128, pick: Pick) {
    if pick.block().is_some() {
        PICKED.with_borrow_mut(|picked| picked.insert(player, pick));
    }
}

/// Note a click on a track: a bogey it places above becomes the player's pick.
pub fn track_clicked(dimension: &str, track: [i32; 3], player: PlayerRef) {
    await_bogey(dimension, track, player.uuid());
}

fn await_bogey(dimension: &str, track: [i32; 3], player: u128) {
    let pick = PICKED.with_borrow(|picked| picked.get(&player).cloned());
    // Create's own small bogey is what a click places anyway.
    let Some(pick) = pick.filter(|pick| pick.style != STANDARD || pick.large) else {
        return;
    };
    let pos = [track[0], track[1] + 1, track[2]];
    AWAITED.with_borrow_mut(|awaited| {
        awaited.retain(|a| a.dimension != dimension || a.pos != pos);
        awaited.push(Awaited {
            dimension: dimension.to_owned(),
            pos,
            pick,
            ticks: 0,
        });
    });
}

/// A block changed. Only a new bogey counts: a click also changes the size of one that stands
/// there.
pub fn block_changed(dimension: &str, pos: [i32; 3], old: Option<&str>, new: Option<&str>) {
    let placed = new == Some(standard_block(Size::Small))
        && !old.is_some_and(|old| standard_size(old).is_some() || bogeys::is_bogey(old));
    if !placed {
        return;
    }
    AWAITED.with_borrow_mut(|awaited| {
        for a in awaited.iter_mut() {
            if a.dimension == dimension && a.pos == pos {
                a.ticks = PLACED;
            }
        }
    });
}

/// [`Awaited::ticks`] of a bogey that was placed.
const PLACED: u8 = u8::MAX;

/// The placed bogeys of a dimension, taken; a click that placed none is forgotten after a tick.
fn take_placed(dimension: &str) -> Vec<([i32; 3], Pick)> {
    let mut placed = Vec::new();
    AWAITED.with_borrow_mut(|awaited| {
        awaited.retain_mut(|a| {
            if a.dimension != dimension {
                return true;
            }
            if a.ticks == PLACED {
                placed.push((a.pos, a.pick.clone()));
                return false;
            }
            a.ticks += 1;
            a.ticks < 2
        });
    });
    placed
}

/// Give the bogeys placed this tick the style their players picked.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, dimension: &str) {
    for (pos, pick) in take_placed(dimension) {
        let standing = level
            .block_state(&*host, pos)
            .and_then(|state| state.block().id(&*host).and_then(standard_size));
        if let (Some(_), Some(block)) = (standing, pick.block())
            && !style_cycle::apply(host, level, pos, &pick.style, &block)
        {
            log::warn!("the bogey at {pos:?} did not take the style {}", pick.style);
        }
    }
}

/// Forget everything (the server stopped).
pub fn forget() {
    PICKED.with_borrow_mut(HashMap::clear);
    AWAITED.with_borrow_mut(Vec::clear);
}

/// Open the menu on its key while a hand holds railway casing.
pub fn client_tick(host: &mut dyn ClientHost) {
    let pressed = host
        .mod_key_mapping(MOD_ID, KEY)
        .and_then(|key| key.consume_click(host))
        .unwrap_or(false);
    if !pressed {
        return;
    }
    let Some(living) = host
        .local_player()
        .and_then(|player| host.living(player.entity()))
    else {
        return;
    };
    let holding = [Hand::Main, Hand::Off].into_iter().any(|hand| {
        living
            .with_hand_item(&*host, hand, |s| s.item().id(&*host) == Some(CASING))
            .unwrap_or(false)
    });
    if holding {
        host.mod_screen_open(MOD_ID);
    }
}

const ROW: f32 = 22.0;

/// The menu's top left corner in a window of this size.
fn corner(size: [f32; 2]) -> [f32; 2] {
    [
        (size[0] / 2.0 - 155.0).floor(),
        (size[1] / 2.0 - 95.0).floor().max(24.0),
    ]
}

pub fn screen_init(host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
    if host.mod_screen() != Some(MOD_ID) {
        return;
    }
    let rect = event.screen.rect;
    let [x, y] = corner([rect[2], rect[3]]);
    for (i, (title, _)) in CATEGORIES.iter().enumerate() {
        event.widgets.add_button(Button::new(
            [x, y + ROW * i as f32, 100.0, 20.0],
            Text::translate(*title, Vec::new()),
            move |_state, host| {
                CATEGORY.set(i);
                // Opened again, it has the category's buttons.
                host.mod_screen_open(MOD_ID);
            },
        ));
    }
    let (_, group) = CATEGORIES[CATEGORY.get().min(CATEGORIES.len() - 1)];
    for (i, pick) in picks(group).into_iter().enumerate() {
        let name = label(&pick);
        event.widgets.add_button(Button::new(
            [x + 110.0, y + ROW * i as f32, 200.0, 20.0],
            name,
            move |_state, host| {
                if let Some(channel) = TO_SERVER.get() {
                    let _ = channel.send(host, &pick);
                }
                host.close_screen();
            },
        ));
    }
}

pub fn screen_render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if host.mod_screen() != Some(MOD_ID) {
        return;
    }
    let title = host
        .translate("railways.sunrise.bogey_menu.title")
        .unwrap_or_else(|| "Choose a bogey style".to_owned());
    let draw = &mut *event.draw;
    let size = draw.size();
    let [_, y] = corner(size);
    let x = (size[0] - draw.text_width(&title)) / 2.0;
    draw.text(&title, [x, y - 16.0], 0xFFFF_FFFF, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: &str = "minecraft:overworld";
    const TRACK: [i32; 3] = [4, 64, 9];
    const ABOVE: [i32; 3] = [4, 65, 9];
    const SMALL: Option<&str> = Some("create:small_bogey");

    fn pick(style: &str) -> Pick {
        Pick {
            style: style.to_owned(),
            large: false,
        }
    }

    #[test]
    fn every_style_but_the_handcars_is_in_one_category() {
        let all: Vec<_> = CATEGORIES.iter().flat_map(|(_, g)| picks(g)).collect();
        // Create's two sizes, and the mod's styles without the handcar's.
        assert_eq!(all.len(), 2 + bogeys::STYLES.len() - 1);
        for pick in &all {
            assert!(pick.block().is_some(), "{pick:?}");
        }
        assert!(!all.contains(&pick("railways:handcar")));
    }

    #[test]
    fn a_casing_places_the_bogey_that_was_picked() {
        forget();
        choose(1, pick("railways:y25"));
        await_bogey(LEVEL, TRACK, 1);
        block_changed(LEVEL, ABOVE, Some("minecraft:air"), SMALL);
        assert_eq!(take_placed("minecraft:the_nether"), Vec::new());
        assert_eq!(take_placed(LEVEL), [(ABOVE, pick("railways:y25"))]);
        assert_eq!(take_placed(LEVEL), Vec::new());
        let block = pick("railways:y25").block();
        assert_eq!(
            block.as_deref(),
            Some("railways:large_platform_doubleaxle_bogey")
        );
    }

    #[test]
    fn a_bogey_that_only_changed_its_size_is_left_alone() {
        forget();
        choose(1, pick("railways:y25"));
        await_bogey(LEVEL, TRACK, 1);
        block_changed(LEVEL, ABOVE, Some("create:large_bogey"), SMALL);
        assert_eq!(take_placed(LEVEL), Vec::new());
    }

    #[test]
    fn a_click_that_placed_nothing_is_forgotten() {
        forget();
        choose(1, pick("railways:y25"));
        await_bogey(LEVEL, TRACK, 1);
        for _ in 0..2 {
            assert_eq!(take_placed(LEVEL), Vec::new());
        }
        block_changed(LEVEL, ABOVE, None, SMALL);
        assert_eq!(take_placed(LEVEL), Vec::new());
    }

    #[test]
    fn a_player_without_a_pick_or_with_creates_small_bogey_gets_creates() {
        forget();
        choose(2, pick(STANDARD));
        for player in [1, 2] {
            await_bogey(LEVEL, TRACK, player);
            block_changed(LEVEL, ABOVE, None, SMALL);
            assert_eq!(take_placed(LEVEL), Vec::new());
        }
        choose(
            2,
            Pick {
                large: true,
                ..pick(STANDARD)
            },
        );
        await_bogey(LEVEL, TRACK, 2);
        block_changed(LEVEL, ABOVE, None, SMALL);
        assert_eq!(take_placed(LEVEL).len(), 1);
    }

    #[test]
    fn a_style_that_is_not_in_the_menu_is_refused() {
        forget();
        for style in ["railways:handcar", "railways:wide_default", "a:b", ""] {
            choose(1, pick(style));
        }
        assert!(PICKED.with_borrow(HashMap::is_empty));
    }
}
