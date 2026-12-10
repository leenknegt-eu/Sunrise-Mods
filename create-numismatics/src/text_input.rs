//! Client-to-server text edits from the screens' text fields (`TextField`),
//! the data the Java menus carried in their `EditBox` widgets.
//!
//! A field's text can't travel through a menu button (an `i32`), so each edit
//! is a typed play payload carrying the menu opening token, as
//! `MenuOpening`'s docs prescribe. The server handler checks the opening
//! against the player's live menu before applying it.

use mod_api::{
    ClientHost, MenuOpening, PayloadId, PlayerRef, Registrar, ServerHost, ToServer, Wire,
};
use std::sync::OnceLock;

pub const PAYLOAD: &str = "numismatics:edit_text";

/// What a text field sends.
#[derive(Clone, Debug, PartialEq, Wire)]
pub enum ClientToServer {
    /// The blaze banker's label, applied now (Enter).
    SetBankerLabel { opening: MenuOpening, text: String },
    /// The label field's text, applied when its menu closes.
    SetBankerLabelDraft { opening: MenuOpening, text: String },
    /// The sub-account name field's current text, kept for the add button.
    SubAccountDraft { opening: MenuOpening, text: String },
    /// A sub-account's label.
    SetSubAccountLabel {
        opening: MenuOpening,
        id: u128,
        text: String,
    },
}

static TO_SERVER: OnceLock<ToServer<ClientToServer>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    let to_server = reg.play_to_server_typed::<ClientToServer>(
        PayloadId(PAYLOAD.into()),
        |msg, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            apply(host, player, msg);
            Ok(())
        },
    );
    let _ = TO_SERVER.set(to_server);
}

/// Send an edit to the server, if a payload channel is installed.
pub fn send(host: &mut dyn ClientHost, msg: ClientToServer) {
    if let Some(channel) = TO_SERVER.get() {
        let _ = channel.send(host, &msg);
    }
}

/// The opening token of the local player's open menu, for an edit.
pub fn opening(host: &mut dyn ClientHost) -> Option<MenuOpening> {
    let player = host.local_player()?;
    let menu = player.container_menu(&*host)?;
    menu.opening(&*host)
}

/// Whether the payload's opening is the player's live menu (and they may act
/// on it), as `MenuOpening`'s docs check.
fn valid_opening(host: &mut dyn ServerHost, player: PlayerRef, opening: MenuOpening) -> bool {
    let Some(menu) = player.container_menu(&*host) else {
        return false;
    };
    if menu.opening(&*host) != Some(opening) {
        return false;
    }
    if player.is_spectator(&*host) == Some(true) {
        return false;
    }
    menu.still_valid(&*host) == Some(true)
}

fn apply(host: &mut dyn ServerHost, player: PlayerRef, msg: ClientToServer) {
    match msg {
        ClientToServer::SetBankerLabel { opening, text } => {
            if valid_opening(host, player, opening) {
                crate::banker::apply_label(host, player, text);
            }
        }
        ClientToServer::SetBankerLabelDraft { opening, text } => {
            if valid_opening(host, player, opening) {
                crate::banker::set_label_draft(player.uuid(), text);
            }
        }
        ClientToServer::SubAccountDraft { opening, text } => {
            if valid_opening(host, player, opening) {
                crate::sub_account_list::set_draft(player.uuid(), text);
            }
        }
        ClientToServer::SetSubAccountLabel { opening, id, text } => {
            if valid_opening(host, player, opening) {
                crate::sub_account_list::apply_label(host, player, id, text);
            }
        }
    }
}

/// Upstream's `EditBox` maximum, in UTF-16 code units; the field enforces it.
pub const MAX_LABEL: usize = 25;

/// A label as the server stores it: an empty field is no label.
pub fn label(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_field_is_no_label() {
        assert_eq!(label(""), None);
        assert_eq!(label("Vault"), Some("Vault".into()));
        // Upstream stores a space as it is.
        assert_eq!(label(" "), Some(" ".into()));
    }

    #[test]
    fn the_maximum_is_upstreams_twenty_five() {
        assert_eq!(MAX_LABEL, 25);
    }
}
