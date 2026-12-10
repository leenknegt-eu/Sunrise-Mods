//! The `/numismatics` commands and their `/nm` shortcut, ported from
//! upstream's `registry/NumismaticsCommands.java` and `registry/commands/`.
//!
//! Upstream's command tree hangs off one root; Sunrise registers one usage
//! per leaf and merges them into that tree. The `banker` forms find their
//! account through the Blaze Banker block entity at a position.

use crate::account::AccountType;
use crate::bank;
use crate::coin::Coin;
use mod_api::{
    ChoiceArgument, Command, CommandArgumentValue, CommandInvocation, CommandRegistration,
    CommandSource, Registrar, ServerHost, Text,
};

/// The argument kind for a coin name, registered as `numismatics:coin`.
pub const COIN_ARGUMENT: &str = "numismatics:coin";

pub fn register_arguments(r: &mut dyn Registrar) {
    let _ = r.register_command_argument(
        COIN_ARGUMENT,
        ChoiceArgument::new(Coin::ALL.iter().map(|coin| coin.name())),
    );
}

/// Every command usage, for `register_commands`.
pub fn usages() -> Vec<CommandRegistration> {
    let mut usages = Vec::new();
    // Upstream's `/nm` is a Brigadier redirect to the same tree; registering
    // the same usages under both roots behaves the same for players.
    for root in ["numismatics", "nm"] {
        usages.push(Command::op(&usage(root, "pay"), 2).executes(pay));
        usages.push(Command::op(&usage(root, "view"), 2).executes(view));
        usages.push(Command::op(&usage(root, "payall"), 2).executes(pay_all));
        usages.push(Command::op(&usage(root, "deduct"), 2).executes(deduct));
        usages.push(Command::op(&usage(root, "deduct force"), 2).executes(deduct_force));
        usages.push(
            Command::op(&usage(root, "pay banker"), 2).executes(pay_banker),
        );
        usages.push(
            Command::op(&usage(root, "view banker"), 2).executes(view_banker),
        );
        usages.push(
            Command::op(&usage(root, "deduct banker"), 2).executes(deduct_banker),
        );
        usages.push(
            Command::op(&usage(root, "deduct force banker"), 2)
                .executes(deduct_force_banker),
        );
        usages.push(
            Command::op(&usage(root, "toggle_admin_mode"), 2).executes(toggle_admin_mode),
        );
    }
    usages
}

/// One leaf's usage, e.g. `numismatics pay <player:game_profile> <amount:integer> [coin:...]`.
pub fn usage(root: &str, leaf: &str) -> String {
    let coin = format!("[coin:{COIN_ARGUMENT}]");
    match leaf {
        "pay" => format!("{root} pay <player:game_profile> <amount:integer> {coin}"),
        "view" => format!("{root} view <player:game_profile> {coin}"),
        "payall" => format!("{root} payall <amount:integer> {coin}"),
        "deduct" => format!("{root} deduct <player:game_profile> <amount:integer> {coin}"),
        "deduct force" => {
            format!("{root} deduct force <player:game_profile> <amount:integer> {coin}")
        }
        "pay banker" => format!("{root} pay banker <pos:block_pos> <amount:integer> {coin}"),
        "view banker" => format!("{root} view banker <pos:block_pos> {coin}"),
        "deduct banker" => {
            format!("{root} deduct banker <pos:block_pos> <amount:integer> {coin}")
        }
        "deduct force banker" => {
            format!("{root} deduct force banker <pos:block_pos> <amount:integer> {coin}")
        }
        "toggle_admin_mode" => format!("{root} toggle_admin_mode"),
        _ => String::new(),
    }
}

fn game_profiles(invocation: &CommandInvocation, name: &str) -> Vec<(u128, String)> {
    match invocation.argument(name) {
        Some(CommandArgumentValue::GameProfiles(profiles)) => profiles.clone(),
        _ => Vec::new(),
    }
}

fn integer(invocation: &CommandInvocation, name: &str) -> i32 {
    match invocation.argument(name) {
        Some(CommandArgumentValue::Integer(value)) => *value,
        _ => 0,
    }
}

fn coin(invocation: &CommandInvocation) -> Coin {
    match invocation.argument("coin") {
        Some(CommandArgumentValue::Custom { value, .. }) => {
            Coin::from_name(value).unwrap_or(Coin::Spur)
        }
        _ => Coin::Spur,
    }
}

/// The coin's translated name, singular or plural, as a component so the
/// player's language resolves it.
fn coin_name(coin: Coin, amount: i32) -> Text {
    let key = if amount == 1 {
        coin.translation_key()
    } else {
        format!("{}.plural", coin.translation_key())
    };
    Text::translate(key, Vec::new())
}

/// `"Paid 3 cogs to X."`, as upstream builds it from a literal prefix, the
/// translated coin name and the target name.
fn sentence(action: &str, amount: i32, coin: Coin, target: &str) -> Text {
    let mut text = Text::literal(format!("{action} {amount} "));
    text = text.append(coin_name(coin, amount));
    text.append(Text::literal(format!(" to {target}.")))
}

/// `ToggleAdminModeCommand`: flips the executing player's admin mode.
fn toggle_admin_mode(
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    let Some(player) = invocation.player() else {
        let _ = host
            .commands()
            .failure(Text::literal("You are not a player!"));
        return Ok(0);
    };
    let on = crate::admin::toggle(player.uuid());
    let _ = host.commands().feedback(
        Text::literal(format!("Turned admin mode {}", if on { "on" } else { "off" })),
        true,
    );
    Ok(1)
}

fn block_pos(invocation: &CommandInvocation, name: &str) -> Option<[i32; 3]> {
    match invocation.argument(name) {
        Some(CommandArgumentValue::BlockPos(pos)) => Some(*pos),
        _ => None,
    }
}

/// The blaze banker's account at the command's `pos`, or upstream's failure line.
fn banker_account(
    host: &mut dyn ServerHost,
    invocation: &CommandInvocation,
) -> Result<u128, i32> {
    let pos = block_pos(invocation, "pos").unwrap_or([0, 0, 0]);
    let dimension = invocation.dimension.id(&*host).map(str::to_owned);
    let account = dimension
        .and_then(|dimension| host.level(&dimension))
        .and_then(|level| crate::banker::account_at(&*host, level, pos));
    match account {
        Some(account) => Ok(account),
        None => {
            let _ = host.commands().failure(Text::literal(format!(
                "There is no Blaze Banker at {}, {}, {}",
                pos[0], pos[1], pos[2]
            )));
            Err(-1)
        }
    }
}

fn pay_banker(
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    let Ok(id) = banker_account(host, invocation) else {
        return Ok(-1);
    };
    let amount = integer(invocation, "amount");
    let coin = coin(invocation);
    let spurs = coin.to_spurs(amount);
    bank::update(id, AccountType::BlazeBanker, |account| account.deposit(spurs));
    let pos = block_pos(invocation, "pos").unwrap_or([0, 0, 0]);
    let mut line = Text::literal(format!("Paid {amount} "));
    line = line.append(coin_name(coin, amount));
    line = line.append(Text::literal(format!(
        " to Blaze Banker at ({}, {}, {}).",
        pos[0], pos[1], pos[2]
    )));
    let _ = host.commands().feedback(line, true);
    Ok(spurs)
}

fn view_banker(
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    let Ok(id) = banker_account(host, invocation) else {
        return Ok(-1);
    };
    let coin = coin(invocation);
    let balance = bank::with(|bank| bank.get(id).map(|a| a.balance()).unwrap_or(0));
    let (count, remainder) = coin.convert(balance);
    let pos = block_pos(invocation, "pos").unwrap_or([0, 0, 0]);
    let mut line = Text::literal(format!(
        "Blaze Banker at ({}, {}, {}) has {count} ",
        pos[0], pos[1], pos[2]
    ));
    line = line.append(coin_name(coin, count));
    if remainder != 0 {
        line = line.append(Text::literal(format!(" and {remainder} ")));
        line = line.append(coin_name(Coin::Spur, remainder));
    }
    line = line.append(Text::literal("."));
    let _ = host.commands().feedback(line, true);
    Ok(count)
}

fn deduct_banker(
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    deduct_banker_impl(host, invocation, false)
}

fn deduct_force_banker(
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    deduct_banker_impl(host, invocation, true)
}

fn deduct_banker_impl(
    host: &mut dyn ServerHost,
    invocation: &CommandInvocation,
    force: bool,
) -> Result<i32, Box<Text>> {
    let Ok(id) = banker_account(host, invocation) else {
        return Ok(-1);
    };
    let amount = integer(invocation, "amount");
    let coin = coin(invocation);
    let spurs = coin.to_spurs(amount);
    let deducted = bank::update(id, AccountType::BlazeBanker, |account| account.deduct(spurs, force));
    let pos = block_pos(invocation, "pos").unwrap_or([0, 0, 0]);
    let at = format!("Blaze Banker at ({}, {}, {})", pos[0], pos[1], pos[2]);
    if deducted {
        let mut line = Text::literal(format!("Deducted {amount} "));
        line = line.append(coin_name(coin, amount));
        line = line.append(Text::literal(format!(" to {at}.")));
        let _ = host.commands().feedback(line, true);
        Ok(1)
    } else if force {
        let mut line = Text::literal(format!("Force-deducted {amount} "));
        line = line.append(coin_name(coin, amount));
        line = line.append(Text::literal(format!(" from {at}.")));
        let _ = host.commands().feedback(line, true);
        Ok(0)
    } else {
        let mut line = Text::literal(format!("Could not deduct {amount} "));
        line = line.append(coin_name(coin, amount));
        line = line.append(Text::literal(format!(" from {at}.")));
        let _ = host.commands().failure(line);
        Ok(0)
    }
}

fn pay(
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    let amount = integer(invocation, "amount");
    let coin = coin(invocation);
    let spur_value = coin.to_spurs(amount);
    let mut sum = 0;
    for (id, name) in game_profiles(invocation, "player") {
        bank::update(id, AccountType::Player, |account| account.deposit(spur_value));
        let _ = host
            .commands()
            .feedback(sentence("Paid", amount, coin, &name), true);
        sum += spur_value;
    }
    Ok(sum)
}

fn view(
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    let coin = coin(invocation);
    let mut sum = 0;
    for (id, name) in game_profiles(invocation, "player") {
        let balance = bank::update(id, AccountType::Player, |account| account.balance());
        let (coin_count, remainder) = coin.convert(balance);
        let line = if remainder == 0 {
            let mut text = Text::literal(format!("{name} has {coin_count} "));
            text = text.append(coin_name(coin, coin_count));
            text.append(Text::literal("."))
        } else {
            let mut text = Text::literal(format!("{name} has {coin_count} "));
            text = text.append(coin_name(coin, coin_count));
            text = text.append(Text::literal(format!(" and {remainder} ")));
            text.append(coin_name(Coin::Spur, remainder)).append(Text::literal("."))
        };
        let _ = host.commands().feedback(line, true);
        sum += coin_count;
    }
    Ok(sum)
}

fn pay_all(
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    let amount = integer(invocation, "amount");
    let coin = coin(invocation);
    let spur_value = coin.to_spurs(amount);
    let ids: Vec<u128> = bank::with(|bank| {
        bank.accounts()
            .values()
            .filter(|account| account.kind == AccountType::Player)
            .map(|account| account.id)
            .collect()
    });
    for id in &ids {
        bank::update(*id, AccountType::Player, |account| account.deposit(spur_value));
    }
    let count = ids.len();
    let mut line = Text::literal(format!("Paid {amount} "));
    line = line.append(coin_name(coin, amount));
    line = line.append(Text::literal(format!(" to {count} account(s).")));
    let _ = host.commands().feedback(line, true);
    Ok(count as i32)
}

fn deduct(
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    deduct_impl(host, invocation, false)
}

fn deduct_force(
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    deduct_impl(host, invocation, true)
}

fn deduct_impl(
    host: &mut dyn ServerHost,
    invocation: &CommandInvocation,
    force: bool,
) -> Result<i32, Box<Text>> {
    let amount = integer(invocation, "amount");
    let coin = coin(invocation);
    let spur_value = coin.to_spurs(amount);
    let mut result = 0;
    for (id, name) in game_profiles(invocation, "player") {
        let deducted =
            bank::update(id, AccountType::Player, |account| account.deduct(spur_value, force));
        if deducted {
            // Upstream says "to" here, not "from"; kept verbatim.
            let mut line = Text::literal(format!("Deducted {amount} "));
            line = line.append(coin_name(coin, amount));
            line = line.append(Text::literal(format!(" to {name}.")));
            let _ = host.commands().feedback(line, true);
            result = 1;
        } else if force {
            let mut line = Text::literal(format!("Force-deducted {amount} "));
            line = line.append(coin_name(coin, amount));
            line = line.append(Text::literal(format!(" from {name}.")));
            let _ = host.commands().feedback(line, true);
            result = 0;
        } else {
            let mut line = Text::literal(format!("Could not deduct {amount} "));
            line = line.append(coin_name(coin, amount));
            line = line.append(Text::literal(format!(" from {name}.")));
            let _ = host.commands().failure(line);
            result = 0;
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_root_covers_every_leaf() {
        // Ten usages under each of the two roots.
        assert_eq!(usages().len(), 20);
        for root in ["numismatics", "nm"] {
            for leaf in [
            "pay",
            "view",
            "payall",
            "deduct",
            "deduct force",
            "pay banker",
            "view banker",
            "deduct banker",
            "deduct force banker",
            "toggle_admin_mode",
        ] {
                let usage = usage(root, leaf);
                assert!(usage.starts_with(&format!("{root} ")), "{usage}");
                if leaf != "toggle_admin_mode" {
                    assert!(usage.ends_with("[coin:numismatics:coin]"), "{usage}");
                }
            }
        }
        assert_eq!(usage("numismatics", "nope"), "");
    }

    #[test]
    fn the_coin_name_is_plural_unless_one() {
        assert_eq!(
            coin_name(Coin::Cog, 1),
            Text::translate("item.numismatics.cog", Vec::new())
        );
        assert_eq!(
            coin_name(Coin::Cog, 2),
            Text::translate("item.numismatics.cog.plural", Vec::new())
        );
        assert_eq!(
            coin_name(Coin::Spur, 1),
            Text::translate("item.numismatics.spur", Vec::new())
        );
    }

    #[test]
    fn a_sentence_reads_as_upstream_writes_it() {
        let sentence = sentence("Paid", 3, Coin::Cog, "Alex");
        let expected = Text::literal("Paid 3 ")
            .append(Text::translate("item.numismatics.cog.plural", Vec::new()))
            .append(Text::literal(" to Alex."));
        assert_eq!(sentence, expected);
    }
}
