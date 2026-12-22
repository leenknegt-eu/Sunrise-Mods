//! Create: Numismatics native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The currency and banking core: the six coins, bank cards and ID cards, the
//! world's bank accounts, and the `/numismatics` commands, with the machine
//! blocks' shared item and menu machinery beside them.

mod account;
mod admin;
mod bank;
mod bank_terminal;
mod banker;
mod brass_depositor;
mod coin;
mod coin_bag;
mod commands;
mod config;
mod depositor;
mod items;
mod machine;
mod salepoint;
mod saved;
mod sub_account_list;
mod text_input;
mod trust_list;
mod util;
mod vendor;

use mod_api::{
    self, ComponentType, ComponentTypesEvent, Hooks, LevelLoadEvent, RegisterCommandsEvent,
    Registrar, RegistrationContext, ServerHost, ServerStoppingEvent, WorldSavedEvent,
};

#[derive(Default)]
struct Numismatics;

#[mod_api::sunrise_mod]
impl Hooks for Numismatics {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        bank::register(r);
        banker::register(r);
        bank_terminal::register(r);
        brass_depositor::register(r);
        salepoint::register(r);
        sub_account_list::register(r);
        text_input::register(r);
        trust_list::register(r);
        vendor::register(r);
        depositor::register(r);
        items::register(r);
        commands::register_arguments(r);
    }

    /// Upstream's `NumismaticsDataComponents`: the five component types its
    /// items carry.
    fn component_types(
        &self,
        _context: &RegistrationContext,
        event: &mut ComponentTypesEvent<'_>,
    ) {
        for id in [
            items::COIN_DISPLAYED_COUNT,
            items::CARD_ACCOUNT_ID,
            items::ID_CARD_UUID,
            items::AUTHORIZATION_PAIR,
            items::SALEPOINT_SELECTED_POS,
        ] {
            event.register(ComponentType::new(id));
        }
    }

    /// The text fields of the ported screens, mounted on their menus as
    /// upstream's `EditBox` widgets are.
    fn screen_init_post(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenInitPostEvent<'_>,
    ) {
        banker::screen_init(host, event);
        sub_account_list::screen_init(host, event);
    }

    /// `GlobalBankManager.levelLoaded`: the overworld's account data opens
    /// with the overworld.
    fn level_load(&self, host: &mut dyn ServerHost, event: &mut LevelLoadEvent<'_>) {
        bank::open(host, event.dimension);
    }

    /// `BankSavedData` is written with the world.
    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut WorldSavedEvent) {
        bank::save(host);
    }

    fn server_stopping(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        bank::forget();
        admin::clear();
    }

    /// `NumismaticsCommands`: `/numismatics` and its `/nm` shortcut.
    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        event.commands.extend(commands::usages());
    }
}

#[cfg(test)]
mod tests {
    use super::Numismatics;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("numismatics", Box::new(Numismatics))]
    }

    /// The game refuses to start over a part attached to one block twice, and a block entity
    /// part is already its blocks' part.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }

    #[test]
    fn the_mod_registers_its_hooks() {
        // Compiling the `sunrise_mod` impl above is the check; the parts'
        // logic is tested in their modules.
        assert_eq!(super::coin::Coin::ALL.len(), 6);
    }
}
