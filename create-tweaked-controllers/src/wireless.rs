use crate::controller::FREQUENCY_SLOTS;
use crate::output::{BUTTONS, ControllerRedstoneOutput};

type Signals = [i32; FREQUENCY_SLOTS / 2];

fn signals(buttons: i16, axes: i32) -> Signals {
    let mut output = ControllerRedstoneOutput::default();
    output.decode_buttons(buttons);
    output.decode_axis(axes);
    std::array::from_fn(|control| match control {
        0..BUTTONS => {
            if output.buttons[control] {
                15
            } else {
                0
            }
        }
        _ => {
            let slot = control - BUTTONS;
            let axis = output.axis[if slot < 8 { slot / 2 } else { slot - 4 }];
            if slot >= 8 || ((axis & 0x10 != 0) == (slot % 2 == 1)) {
                i32::from(axis & 0x0f)
            } else {
                0
            }
        }
    })
}

fn bind_frequency<T>(
    slots: &mut [Option<T>],
    control: usize,
    first: Option<T>,
    last: Option<T>,
) -> bool {
    if control >= FREQUENCY_SLOTS / 2 {
        return false;
    }
    let Some(pair) = slots.get_mut(control * 2..control * 2 + 2) else {
        return false;
    };
    pair[0] = first;
    pair[1] = last;
    true
}

#[cfg(not(test))]
pub mod server {
    use super::{Signals, bind_frequency, signals};
    use crate::{controller, lectern};
    use create::api::links::{self, VirtualLinkId};
    use mod_api::{
        Hand, IPayloadContext, ItemStack, LevelRef, PayloadId, PlayerRef, Registrar, ServerHost,
    };
    use std::{cell::RefCell, collections::HashMap};

    const TIMEOUT: u8 = 30;

    #[derive(mod_api::Wire)]
    struct Input {
        lectern: Option<[i32; 3]>,
        buttons: i16,
        axes: i32,
    }

    #[derive(mod_api::Wire)]
    struct Bind {
        link: [i32; 3],
        control: u8,
    }

    struct Session {
        lectern: Option<[i32; 3]>,
        data: controller::ControllerData,
        strengths: Signals,
        transmitters: [Option<VirtualLinkId>; controller::FREQUENCY_SLOTS / 2],
        remaining: u8,
    }

    thread_local! {
        static SESSIONS: RefCell<HashMap<(LevelRef, u128), Session>> = RefCell::new(HashMap::new());
    }

    pub fn register(r: &mut dyn Registrar) {
        let mut payloads = r.payload_handlers();
        let mut payloads = payloads.registrar("1");
        payloads.play_to_server_typed(
            PayloadId("create_tweaked_controllers:controller_input".into()),
            receive_input,
        );
        payloads.play_to_server_typed(
            PayloadId("create_tweaked_controllers:controller_bind".into()),
            receive_bind,
        );
    }

    fn held_controller(host: &dyn ServerHost, player: PlayerRef) -> Option<(Hand, ItemStack)> {
        let living = host.living(player.entity())?;
        [Hand::Main, Hand::Off].into_iter().find_map(|hand| {
            let stack = living
                .with_hand_item(host, hand, |stack| stack.project())
                .flatten()?;
            (stack.item().id(host) == Some(controller::ITEM)).then_some((hand, stack))
        })
    }

    fn source_data(
        host: &mut dyn ServerHost,
        level: LevelRef,
        player: PlayerRef,
        lectern: Option<[i32; 3]>,
    ) -> Option<controller::ControllerData> {
        if player.level(host)? != level || player.is_spectator(host) != Some(false) {
            return None;
        }
        match lectern {
            Some(pos) => lectern::wireless_controller(host, level, pos, player),
            None if !lectern::player_is_using_lectern(host, player) => {
                let (_, stack) = held_controller(host, player)?;
                Some(controller::controller_contents(host, &stack))
            }
            None => None,
        }
    }

    fn drive(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], session: &mut Session) {
        for (control, id) in session.transmitters.iter_mut().enumerate() {
            let strength = session.strengths[control];
            if strength == 0 {
                if let Some(id) = id.take() {
                    links::remove_virtual_transmitter(level, id);
                }
            } else if !id
                .is_some_and(|id| links::update_virtual_transmitter(level, id, pos, strength))
            {
                let (first, last) = controller::to_frequency(&session.data.slots, control);
                *id = links::add_virtual_transmitter(
                    host,
                    level,
                    pos,
                    first.as_ref(),
                    last.as_ref(),
                    strength,
                );
            }
        }
    }

    fn remove(level: LevelRef, session: &Session) {
        for id in session.transmitters.iter().flatten() {
            links::remove_virtual_transmitter(level, *id);
        }
    }

    fn receive_input(input: Input, context: &mut dyn IPayloadContext) -> Result<(), String> {
        if let Ok(player) = context.player()
            && let Ok(host) = context.server_host()
        {
            apply_input(host, player, input);
        }
        Ok(())
    }

    fn apply_input(host: &mut dyn ServerHost, player: PlayerRef, input: Input) -> Option<()> {
        let level = player.level(host)?;
        let user = player.entity().uuid(host)?;
        let data = source_data(host, level, player, input.lectern)?;
        let pos = player
            .entity()
            .position(host)?
            .map(|value| value.floor() as i32);
        let strengths = signals(input.buttons, input.axes);
        SESSIONS.with_borrow_mut(|sessions| {
            let previous = sessions.remove(&(level, user));
            let mut session = match previous {
                Some(old) if old.lectern == input.lectern && old.data == data => old,
                old => {
                    if let Some(old) = old {
                        remove(level, &old);
                    }
                    Session {
                        lectern: input.lectern,
                        data,
                        strengths,
                        transmitters: [None; controller::FREQUENCY_SLOTS / 2],
                        remaining: TIMEOUT,
                    }
                }
            };
            session.strengths = strengths;
            session.remaining = TIMEOUT;
            drive(host, level, pos, &mut session);
            if strengths != [0; controller::FREQUENCY_SLOTS / 2] {
                sessions.insert((level, user), session);
            }
        });
        Some(())
    }

    fn receive_bind(bind: Bind, context: &mut dyn IPayloadContext) -> Result<(), String> {
        if let Ok(player) = context.player()
            && let Ok(host) = context.server_host()
        {
            apply_bind(host, player, bind);
        }
        Ok(())
    }

    fn apply_bind(host: &mut dyn ServerHost, player: PlayerRef, bind: Bind) -> Option<()> {
        if player.is_spectator(host) != Some(false) || player.may_build(host) != Some(true) {
            return None;
        }
        let living = host.living(player.entity())?;
        let reach = living.attribute_value(host, "minecraft:block_interaction_range")?;
        let at = player.entity().position(host)?;
        let distance_squared: f64 = at
            .into_iter()
            .zip(bind.link)
            .map(|(value, cell)| (value - (f64::from(cell) + 0.5)).powi(2))
            .sum();
        if distance_squared > reach * reach {
            return None;
        }
        let (hand, mut stack) = held_controller(host, player)?;
        let key = links::frequencies(host, player.level(host)?, bind.link)?;
        let mut slots = controller::frequency_items(host, &stack);
        if bind_frequency(&mut slots, usize::from(bind.control), key.first, key.last)
            && controller::set_frequency_items(host, &mut stack, &slots)
        {
            let _ = living.set_hand_item(host, hand, Some(stack));
        }
        Some(())
    }

    pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
        SESSIONS.with_borrow_mut(|sessions| {
            sessions.retain(|(source_level, user), session| {
                if *source_level != level {
                    return true;
                }
                session.remaining -= 1;
                if session.remaining > 0
                    && let Some(player) = host.player(*user)
                    && source_data(host, level, player, session.lectern).as_ref()
                        == Some(&session.data)
                    && let Some(pos) = player.entity().position(host)
                {
                    drive(host, level, pos.map(|value| value.floor() as i32), session);
                    return true;
                }
                remove(level, session);
                false
            })
        });
    }

    pub fn clear() {
        SESSIONS.with_borrow_mut(HashMap::clear);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_axis_sign_drives_its_own_frequency_and_buttons_drive_at_full_power() {
        let output = signals(1 << 14, (0x10 | 7) | (3 << 5) | (9 << 20) | (15 << 24));
        assert_eq!(&output[..14], &[0; 14]);
        assert_eq!(output[14], 15);
        assert_eq!(&output[15..], &[0, 7, 3, 0, 0, 0, 0, 0, 9, 15]);
        assert_eq!(signals(0, 0), [0; 25]);
    }

    #[test]
    fn binding_copies_an_ordered_pair_without_changing_other_controls() {
        let mut slots = [Some(1); FREQUENCY_SLOTS];
        assert!(bind_frequency(&mut slots, 24, Some(2), None));
        assert_eq!(&slots[47..], &[Some(1), Some(2), None]);
        assert!(!bind_frequency(&mut slots, 25, None, None));
    }
}
