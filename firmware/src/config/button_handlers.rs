use super::ConfigFile;
use crate::sdcard::SdCardStorage;
use bled_core::config::{
    ButtonAction, ButtonHandler, ButtonHandlers, ButtonId, ButtonTrigger,
    MAX_BUTTON_HANDLERS_JSON_SIZE,
};
use defmt::warn;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, mutex::Mutex};

pub(crate) const BUTTON_HANDLERS_PATH: &str = "/buttons.json";

static BUTTON_HANDLERS_BUF: Mutex<CriticalSectionRawMutex, [u8; MAX_BUTTON_HANDLERS_JSON_SIZE]> =
    Mutex::new([0u8; MAX_BUTTON_HANDLERS_JSON_SIZE]);

#[inline(never)]
pub(crate) async fn load_button_handlers(sd: &SdCardStorage) -> ButtonHandlers {
    let mut buf = BUTTON_HANDLERS_BUF.lock().await;
    super::load_with_buf(sd, &mut buf).await
}

impl ConfigFile<MAX_BUTTON_HANDLERS_JSON_SIZE> for ButtonHandlers {
    const PATH: &'static str = BUTTON_HANDLERS_PATH;
    const OLD_PATH: &'static str = "/buttons-OLD.json";

    #[inline(never)]
    fn default_value() -> Self {
        // A single press of button A advances the active playlist to its next entry.
        ButtonHandlers::new(
            [ButtonHandler::new(
                ButtonId::A,
                ButtonTrigger::Pressed,
                [ButtonAction::PlaylistJump(1)].into_iter().collect(),
            )]
            .into_iter()
            .collect(),
        )
    }

    fn decode(bytes: &[u8]) -> Result<Self, ()> {
        let handlers = bled_core::io::decode_json::<ButtonHandlers>(bytes).map_err(|e| {
            warn!("Failed to parse button handlers from SD card: {}", e);
        })?;

        handlers.validate().map_err(|e| {
            warn!("Invalid button handlers loaded from SD card: {}", e);
        })?;

        Ok(handlers)
    }

    fn encode(&self, buf: &mut [u8; MAX_BUTTON_HANDLERS_JSON_SIZE]) -> Result<usize, ()> {
        bled_core::io::encode_json(self, buf).map_err(|e| {
            warn!("Failed to serialize button handlers: {}", e);
        })
    }
}
