use core::ops::Deref;
use getset::Getters;
use heapless::Vec;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum number of button handlers that may be configured on a single device.
pub const MAX_BUTTON_HANDLER_COUNT: usize = 8;

/// Maximum number of actions that a single button handler may perform.
pub const MAX_ACTIONS_PER_HANDLER: usize = 4;

/// Maximum allowable size of the button handlers file in bytes when encoded as JSON.
pub const MAX_BUTTON_HANDLERS_JSON_SIZE: usize = 1024 * 2;

/// A physical button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[serde(rename_all = "snake_case")]
pub enum ButtonId {
    A,
    B,
    C,
}

/// Condition that fires a button handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[serde(rename_all = "snake_case")]
pub enum ButtonTrigger {
    /// The button was just pushed down.
    Pressed,

    /// The button was released after having been held for at least this many milliseconds.
    Released(u32),

    /// The button has been held continuously for at least this many milliseconds.
    Held(u32),
}

/// An action performed by a button handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[serde(rename_all = "snake_case")]
pub enum ButtonAction {
    /// Jump this many entries in the active playlist relative to the current one
    /// (negative values move backwards, positive values move forwards).
    PlaylistJump(i8),

    /// Unload the active playlist, leaving any active effect running.
    UnloadPlaylist,

    /// Unload the active effect (and any active playlist).
    UnloadEffect,

    /// Clear the LED output.
    ClearOutput,

    /// Reload the fixture configuration (and active effect) from the SD card.
    FixtureReload,

    /// Reboot the device.
    Reboot,
}

/// A single button handler: a trigger condition on a button, and the actions to perform when it fires.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Getters)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[getset(get = "pub")]
pub struct ButtonHandler {
    button: ButtonId,
    trigger: ButtonTrigger,
    actions: Vec<ButtonAction, MAX_ACTIONS_PER_HANDLER>,
}

impl ButtonHandler {
    #[must_use]
    pub const fn new(
        button: ButtonId,
        trigger: ButtonTrigger,
        actions: Vec<ButtonAction, MAX_ACTIONS_PER_HANDLER>,
    ) -> Self {
        Self {
            button,
            trigger,
            actions,
        }
    }
}

/// The set of button handlers configured on a device.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ButtonHandlers(Vec<ButtonHandler, MAX_BUTTON_HANDLER_COUNT>);

impl ButtonHandlers {
    #[must_use]
    pub const fn new(handlers: Vec<ButtonHandler, MAX_BUTTON_HANDLER_COUNT>) -> Self {
        Self(handlers)
    }

    #[must_use]
    pub fn as_slice(&self) -> &[ButtonHandler] {
        self.0.as_slice()
    }

    /// Validates that every handler has at least one action.
    ///
    /// The upper bound on the number of handlers and actions per handler is
    /// already enforced by the fixed capacity of the underlying containers.
    pub fn validate(&self) -> Result<(), ButtonHandlersValidationError> {
        if self.0.iter().any(|handler| handler.actions.is_empty()) {
            return Err(ButtonHandlersValidationError::EmptyActions);
        }
        Ok(())
    }
}

impl Deref for ButtonHandlers {
    type Target = [ButtonHandler];

    fn deref(&self) -> &Self::Target {
        self.0.as_slice()
    }
}

impl AsRef<[ButtonHandler]> for ButtonHandlers {
    fn as_ref(&self) -> &[ButtonHandler] {
        self.0.as_slice()
    }
}

/// Error returned when a button handlers configuration is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ButtonHandlersValidationError {
    /// A handler has no actions.
    #[error("a button handler must have at least one action")]
    EmptyActions,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn biggest_handlers() -> ButtonHandlers {
        let buttons = [ButtonId::A, ButtonId::B, ButtonId::C];
        let triggers = [
            ButtonTrigger::Pressed,
            ButtonTrigger::Released(u32::MAX),
            ButtonTrigger::Held(u32::MAX),
        ];

        let handlers: Vec<ButtonHandler, MAX_BUTTON_HANDLER_COUNT> = (0..MAX_BUTTON_HANDLER_COUNT)
            .map(|i| {
                let actions: Vec<ButtonAction, MAX_ACTIONS_PER_HANDLER> = [
                    ButtonAction::PlaylistJump(i8::MIN),
                    ButtonAction::UnloadPlaylist,
                    ButtonAction::UnloadEffect,
                    ButtonAction::ClearOutput,
                ]
                .into_iter()
                .collect();

                ButtonHandler::new(
                    buttons[i % buttons.len()],
                    triggers[i % triggers.len()],
                    actions,
                )
            })
            .collect();

        ButtonHandlers::new(handlers)
    }

    #[test]
    fn max_json_size_is_reasonable() {
        let handlers = biggest_handlers();
        let mut buf = [0; MAX_BUTTON_HANDLERS_JSON_SIZE];
        let n = crate::io::encode_json(&handlers, &mut buf).unwrap();
        assert!(n < MAX_BUTTON_HANDLERS_JSON_SIZE - 256);
    }

    #[test]
    fn empty_handlers_json_round_trip() {
        let handlers = ButtonHandlers::default();
        let mut buf = [0u8; 64];
        let n = crate::io::encode_json(&handlers, &mut buf).unwrap();
        assert_eq!(&buf[..n], b"[]");

        let decoded: ButtonHandlers = crate::io::decode_json(&buf[..n]).unwrap();
        assert_eq!(decoded, handlers);
        assert!(decoded.is_empty());
        assert_eq!(decoded.validate(), Ok(()));
    }

    #[test]
    fn example_handlers_decode_as_expected() {
        let handlers: ButtonHandlers = crate::io::decode_json(
            br#"[
                { "button": "a", "trigger": "pressed", "actions": [{"playlist_jump": -1}] },
                { "button": "b", "trigger": {"held": 3000}, "actions": ["reboot"] },
                { "button": "c", "trigger": {"released": 5000}, "actions": ["clear_output", "unload_playlist"] }
            ]"#,
        )
        .unwrap();

        assert_eq!(handlers.validate(), Ok(()));
        assert_eq!(handlers.len(), 3);

        assert_eq!(*handlers[0].button(), ButtonId::A);
        assert_eq!(*handlers[0].trigger(), ButtonTrigger::Pressed);
        assert_eq!(
            handlers[0].actions().as_slice(),
            &[ButtonAction::PlaylistJump(-1)]
        );

        assert_eq!(*handlers[1].button(), ButtonId::B);
        assert_eq!(*handlers[1].trigger(), ButtonTrigger::Held(3000));
        assert_eq!(handlers[1].actions().as_slice(), &[ButtonAction::Reboot]);

        assert_eq!(*handlers[2].button(), ButtonId::C);
        assert_eq!(*handlers[2].trigger(), ButtonTrigger::Released(5000));
        assert_eq!(
            handlers[2].actions().as_slice(),
            &[ButtonAction::ClearOutput, ButtonAction::UnloadPlaylist]
        );
    }

    #[test]
    fn handler_with_no_actions_is_invalid() {
        let handlers: ButtonHandlers =
            crate::io::decode_json(br#"[{ "button": "a", "trigger": "pressed", "actions": [] }]"#)
                .unwrap();

        assert_eq!(
            handlers.validate(),
            Err(ButtonHandlersValidationError::EmptyActions)
        );
    }

    #[test]
    fn too_many_actions_is_rejected_at_decode() {
        let result: Result<ButtonHandlers, _> = crate::io::decode_json(
            br#"[{
                "button": "a",
                "trigger": "pressed",
                "actions": ["unload_playlist", "unload_effect", "clear_output", "fixture_reload", "reboot"]
            }]"#,
        );

        assert!(result.is_err());
    }

    #[test]
    fn too_many_handlers_is_rejected_at_decode() {
        let mut json = heapless::String::<4096>::new();
        json.push('[').unwrap();
        for i in 0..(MAX_BUTTON_HANDLER_COUNT + 1) {
            if i > 0 {
                json.push(',').unwrap();
            }
            json.push_str(r#"{"button":"a","trigger":"pressed","actions":["reboot"]}"#)
                .unwrap();
        }
        json.push(']').unwrap();

        let result: Result<ButtonHandlers, _> = crate::io::decode_json(json.as_bytes());
        assert!(result.is_err());
    }
}
