//! Public protocol constants for the web client.

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn serial_service_uuid() -> String {
    bled_core::ble::SERIAL_SERVICE_UUID.to_string()
}

#[wasm_bindgen]
pub fn serial_rx_uuid() -> String {
    bled_core::ble::SERIAL_RX_UUID.to_string()
}

#[wasm_bindgen]
pub fn serial_tx_uuid() -> String {
    bled_core::ble::SERIAL_TX_UUID.to_string()
}

#[wasm_bindgen]
pub fn usb_vid() -> u16 {
    bled_core::usb::USB_VID
}

#[wasm_bindgen]
pub fn usb_pid() -> u16 {
    bled_core::usb::USB_PID
}

#[wasm_bindgen]
pub fn max_chunk_size() -> usize {
    bled_core::api::MAX_CHUNK_SIZE
}

#[wasm_bindgen]
pub fn max_path_len() -> usize {
    bled_core::api::MAX_PATH_LEN
}

#[wasm_bindgen]
pub fn max_name_len() -> usize {
    bled_core::config::MAX_NAME_LEN
}

#[wasm_bindgen]
pub fn max_fixture_count() -> usize {
    bled_core::config::MAX_FIXTURE_COUNT
}

#[wasm_bindgen]
pub fn max_span_per_fixture_count() -> usize {
    bled_core::config::MAX_SPAN_PER_FIXTURE_COUNT
}

#[wasm_bindgen]
pub fn max_fixtures_json_size() -> usize {
    bled_core::config::MAX_FIXTURES_JSON_SIZE
}

#[wasm_bindgen]
pub fn max_fixtures_postcard_size() -> usize {
    bled_core::config::MAX_FIXTURES_POSTCARD_SIZE
}

#[wasm_bindgen]
pub fn max_playlist_entries() -> usize {
    bled_core::effect::MAX_PLAYLIST_ENTRIES
}

#[wasm_bindgen]
pub fn max_playlist_json_size() -> usize {
    bled_core::effect::MAX_PLAYLIST_JSON_SIZE
}

#[wasm_bindgen]
pub fn max_playlist_postcard_size() -> usize {
    bled_core::effect::MAX_PLAYLIST_POSTCARD_SIZE
}

#[wasm_bindgen]
pub fn max_effect_preset_json_size() -> usize {
    bled_core::effect::MAX_EFFECT_PRESET_JSON_SIZE
}

#[wasm_bindgen]
pub fn api_version() -> i32 {
    bled_core::api::VERSION
}

#[wasm_bindgen]
pub fn abi_version() -> i32 {
    bled_core::effect::abi::VERSION
}

#[wasm_bindgen]
pub fn file_chunk_size() -> usize {
    bled_core::effect::abi::FILE_CHUNK_SIZE
}

#[wasm_bindgen]
pub fn git_revision() -> String {
    git_version::git_version!().to_string()
}
