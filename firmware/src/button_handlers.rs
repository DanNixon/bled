//! Dispatches the actions configured in `/buttons.json` in response to button events.

use crate::buttons::{Button, ButtonEventType, ButtonEventsSubscriber};
use bled_core::config::{
    ButtonAction, ButtonHandler, ButtonHandlers, ButtonId, ButtonTrigger, MAX_BUTTON_HANDLER_COUNT,
};
use defmt::debug;

fn button_id(button: Button) -> ButtonId {
    match button {
        Button::A => ButtonId::A,
        Button::B => ButtonId::B,
        Button::C => ButtonId::C,
    }
}

/// Runs a handler's actions in order, best-effort (a failed action does not prevent the next one from running).
async fn run_handler(handler: &ButtonHandler) {
    debug!("Button handler fired: {}", handler.button());
    for action in handler.actions() {
        run_action(action).await;
    }
}

async fn run_action(action: &ButtonAction) {
    match action {
        ButtonAction::ShiftEffect(offset) => crate::playlist::shift_active_entry(*offset).await,
        ButtonAction::UnloadPlaylist => crate::playlist::unload_playlist().await,
        ButtonAction::UnloadEffect => {
            let _ = crate::effect::activate_effect(None).await;
        }
        ButtonAction::ClearOutput => crate::leds::clear().await,
        ButtonAction::FixtureReload => crate::effect::reload_fixtures().await,
        ButtonAction::Reboot => crate::status::reset(),
    }
}

#[embassy_executor::task]
pub(crate) async fn task(handlers: ButtonHandlers, mut events: ButtonEventsSubscriber) -> ! {
    // Tracks which `Held` handlers have already fired during the button's current press, so a
    // repeating `Held` event only triggers its action once per press rather than on every tick
    // past the threshold.
    let mut held_fired = [false; MAX_BUTTON_HANDLER_COUNT];

    loop {
        let event = events.next_message_pure().await;
        let button = button_id(*event.button());

        match event.kind() {
            ButtonEventType::Pressed => {
                for (index, handler) in handlers.iter().enumerate() {
                    if *handler.button() != button {
                        continue;
                    }
                    held_fired[index] = false;
                    if *handler.trigger() == ButtonTrigger::Pressed {
                        run_handler(handler).await;
                    }
                }
            }
            ButtonEventType::Held {
                duration: Some(duration),
            } => {
                let elapsed_ms = u32::try_from(duration.as_millis()).unwrap_or(u32::MAX);
                for (index, handler) in handlers.iter().enumerate() {
                    if *handler.button() != button || held_fired[index] {
                        continue;
                    }
                    if let ButtonTrigger::Held(threshold_ms) = handler.trigger()
                        && elapsed_ms >= *threshold_ms
                    {
                        held_fired[index] = true;
                        run_handler(handler).await;
                    }
                }
            }
            ButtonEventType::Released {
                duration: Some(duration),
            } => {
                let elapsed_ms = u32::try_from(duration.as_millis()).unwrap_or(u32::MAX);
                for (index, handler) in handlers.iter().enumerate() {
                    if *handler.button() != button {
                        continue;
                    }
                    held_fired[index] = false;
                    if let ButtonTrigger::Released(threshold_ms) = handler.trigger()
                        && elapsed_ms >= *threshold_ms
                    {
                        run_handler(handler).await;
                    }
                }
            }
            _ => {}
        }
    }
}
