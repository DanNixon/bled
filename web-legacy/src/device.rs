//! Fixture configuration decoder.

use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;

const SIMULATOR_CHANNEL_COUNT: usize = 4;
const SIMULATOR_LED_MEMORY: usize = 16 * 1024;

/// Pure Rust decoding of `Fixtures` from Postcard or JSON.
pub fn internal_decode_fixtures(data: &[u8]) -> Result<bled_core::config::Fixtures, String> {
    match bled_core::io::decode_postcard(data) {
        Ok(c) => Ok(c),
        Err(_) => {
            bled_core::io::decode_json(data).map_err(|e| format!("failed to decode Fixtures: {e}"))
        }
    }
}

/// Decodes the Postcard payload returned by the fixtures RPC into a JS object.
#[wasm_bindgen]
pub fn decode_fixtures(data: &[u8]) -> Result<JsValue, JsError> {
    let fixtures = internal_decode_fixtures(data).map_err(|e| JsError::new(&e))?;
    serde_wasm_bindgen::to_value(&fixtures)
        .map_err(|e| JsError::new(&format!("failed to serialize Fixtures: {e}")))
}

/// Pure Rust validation and Postcard encoding of `Fixtures` from JSON or Postcard.
pub fn internal_validate_and_encode_fixtures(data: &[u8]) -> Result<Vec<u8>, String> {
    let fixtures = internal_decode_fixtures(data)?;
    fixtures
        .validate::<SIMULATOR_CHANNEL_COUNT>()
        .map_err(|e| format!("invalid fixtures: {e}"))?;

    let required_bytes = fixtures
        .total_length::<SIMULATOR_CHANNEL_COUNT>()
        .checked_mul(core::mem::size_of::<bled_core::RGB8>())
        .ok_or_else(|| "fixtures total pixel byte length overflows".to_string())?;

    if required_bytes > SIMULATOR_LED_MEMORY {
        return Err(format!(
            "fixtures require {required_bytes} bytes, exceeding LED buffer capacity of {SIMULATOR_LED_MEMORY} bytes"
        ));
    }

    if bled_core::config::ChannelBrightnessLimits::<SIMULATOR_CHANNEL_COUNT>::from_fixtures(
        &fixtures,
    )
    .is_none()
    {
        return Err("failed to build brightness limits from fixtures".to_string());
    }

    let mut buf = vec![0u8; bled_core::config::MAX_FIXTURES_POSTCARD_SIZE];
    let len = bled_core::io::encode_postcard(&fixtures, &mut buf)
        .map_err(|e| format!("failed to encode Fixtures as Postcard: {e}"))?;
    buf.truncate(len);
    Ok(buf)
}

/// Validates a `Fixtures` configuration (JSON or Postcard) and returns its Postcard-encoded bytes.
#[wasm_bindgen]
pub fn validate_and_encode_fixtures(data: &[u8]) -> Result<Uint8Array, JsError> {
    let encoded = internal_validate_and_encode_fixtures(data).map_err(|e| JsError::new(&e))?;
    Ok(Uint8Array::from(encoded.as_slice()))
}

/// Pure Rust decoding of `EffectPlaylist` from Postcard or JSON.
pub fn internal_decode_playlist(data: &[u8]) -> Result<bled_core::effect::EffectPlaylist, String> {
    match bled_core::io::decode_postcard(data) {
        Ok(p) => Ok(p),
        Err(_) => bled_core::io::decode_json(data)
            .map_err(|e| format!("failed to decode EffectPlaylist: {e}")),
    }
}

/// Decodes the Postcard payload returned by the playlist RPC into a JS object.
#[wasm_bindgen]
pub fn decode_playlist(data: &[u8]) -> Result<JsValue, JsError> {
    let playlist = internal_decode_playlist(data).map_err(|e| JsError::new(&e))?;
    serde_wasm_bindgen::to_value(&playlist)
        .map_err(|e| JsError::new(&format!("failed to serialize EffectPlaylist: {e}")))
}

/// Pure Rust decoding of `EffectPreset` from JSON.
pub fn internal_decode_effect_preset(
    data: &[u8],
) -> Result<bled_core::effect::EffectPreset, String> {
    bled_core::io::decode_json(data).map_err(|e| format!("failed to decode EffectPreset: {e}"))
}

/// Decodes an `EffectPreset` JSON file into a JS object.
#[wasm_bindgen]
pub fn decode_effect_preset(data: &[u8]) -> Result<JsValue, JsError> {
    let preset = internal_decode_effect_preset(data).map_err(|e| JsError::new(&e))?;
    serde_wasm_bindgen::to_value(&preset)
        .map_err(|e| JsError::new(&format!("failed to serialize EffectPreset: {e}")))
}

/// Pure Rust validation and JSON encoding of an `EffectPreset`.
pub fn internal_encode_effect_preset(
    name: &str,
    module: &str,
    command: &[u8],
    parameters: &[u8],
) -> Result<Vec<u8>, String> {
    if name.is_empty() {
        return Err("preset name cannot be empty".to_string());
    }
    if module.is_empty() {
        return Err("module path cannot be empty".to_string());
    }
    let name: bled_core::NameString = name
        .try_into()
        .map_err(|_| "preset name must be 1 to 16 UTF-8 bytes".to_string())?;
    let module: bled_core::PathString = module
        .try_into()
        .map_err(|_| "module path must be 1 to 64 UTF-8 bytes".to_string())?;
    let command = command
        .try_into()
        .map_err(|_| "command buffer exceeds maximum preset size of 512 bytes".to_string())?;
    let parameters = parameters
        .try_into()
        .map_err(|_| "parameter buffer exceeds maximum preset size of 512 bytes".to_string())?;

    let preset = bled_core::effect::EffectPreset::new(name, module, command, parameters);
    let mut buf = vec![0u8; bled_core::effect::MAX_EFFECT_PRESET_JSON_SIZE];
    let len = bled_core::io::encode_json(&preset, &mut buf)
        .map_err(|e| format!("failed to encode EffectPreset as JSON: {e}"))?;
    buf.truncate(len);
    Ok(buf)
}

/// Validates and encodes an `EffectPreset` into JSON bytes.
#[wasm_bindgen]
pub fn encode_effect_preset(
    name: &str,
    module: &str,
    command: &[u8],
    parameters: &[u8],
) -> Result<Uint8Array, JsError> {
    let encoded = internal_encode_effect_preset(name, module, command, parameters)
        .map_err(|e| JsError::new(&e))?;
    Ok(Uint8Array::from(encoded.as_slice()))
}

/// Computes the linear pixel index within a 2D matrix fixture at `(x, y)`.
#[wasm_bindgen]
pub fn matrix_pixel_index(matrix: JsValue, x: i32, y: i32) -> Result<Option<u32>, JsError> {
    let matrix: bled_core::config::Matrix2d = serde_wasm_bindgen::from_value(matrix)
        .map_err(|e| JsError::new(&format!("failed to deserialize Matrix2d: {e}")))?;
    Ok(matrix
        .pixel_index(bled_core::config::Point::new(x, y))
        .and_then(|idx| u32::try_from(idx).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bled_core::{
        ChannelNumber, RGB8,
        config::{
            BrightnessLimit, BrightnessLimitMode, Fixture, Fixtures, LinearArray, PixelLayout,
            PixelSpan,
        },
    };

    #[test]
    fn test_fixtures_json_decoding() {
        let json = r#"[
            {
                "name": "onboard",
                "layout": { "linear_array": {} },
                "spans": [
                    { "name": "a", "channel": 0, "start": 0, "length": 1 },
                    {
                        "name": "b",
                        "channel": 1,
                        "start": 0,
                        "length": 1,
                        "limit": {
                            "mode": "rescale",
                            "limit": { "r": 63, "g": 127, "b": 255 }
                        }
                    }
                ]
            }
        ]"#;

        let decoded = internal_decode_fixtures(json.as_bytes()).unwrap();
        assert_eq!(decoded.as_slice().len(), 1);
        assert_eq!(decoded.as_slice()[0].name().as_str(), "onboard");
        assert_eq!(decoded.as_slice()[0].spans().len(), 2);
        assert_eq!(
            *decoded.as_slice()[0].spans()[0].brightness_limit(),
            BrightnessLimit::default()
        );
        assert_eq!(
            *decoded.as_slice()[0].spans()[1].brightness_limit(),
            BrightnessLimit::new(BrightnessLimitMode::Rescale, RGB8::new(63, 127, 255))
        );
    }

    #[test]
    fn test_fixtures_postcard_decoding() {
        let fixture = Fixture::new(
            "test-fixture".try_into().unwrap(),
            PixelLayout::LinearArray(LinearArray::default()),
            [PixelSpan::new(
                "a".try_into().unwrap(),
                ChannelNumber::new(0),
                0,
                4,
                BrightnessLimit::default(),
            )]
            .try_into()
            .unwrap(),
        );
        let fixtures = Fixtures::new([fixture].into());

        let mut buffer = [0u8; 512];
        let len = bled_core::io::encode_postcard(&fixtures, &mut buffer).unwrap();

        let decoded = internal_decode_fixtures(&buffer[..len]).unwrap();
        assert_eq!(decoded, fixtures);
    }

    #[test]
    fn test_playlist_decoding() {
        use bled_core::effect::{EffectPlaylist, EffectPlaylistEntry, NextPlaylistEntryAction};
        use core::time::Duration;

        let json = r#"[
            { "path": "/effects/a.wasm", "duration": 15000 },
            { "path": "/effects/b.json", "after": "random" }
        ]"#;

        let decoded_json = internal_decode_playlist(json.as_bytes()).unwrap();
        assert_eq!(decoded_json.len(), 2);
        assert_eq!(decoded_json[0].path().as_str(), "/effects/a.wasm");
        assert_eq!(
            *decoded_json[0].duration(),
            Some(Duration::from_millis(15000))
        );
        assert_eq!(*decoded_json[0].after(), NextPlaylistEntryAction::Shift(1));
        assert_eq!(decoded_json[1].path().as_str(), "/effects/b.json");
        assert_eq!(*decoded_json[1].duration(), None);
        assert_eq!(*decoded_json[1].after(), NextPlaylistEntryAction::Random);

        let playlist = EffectPlaylist::new(
            [EffectPlaylistEntry::new(
                "/effects/demo.wasm".try_into().unwrap(),
                Some(Duration::from_millis(5000)),
                NextPlaylistEntryAction::Shift(1),
            )]
            .into(),
        );
        let mut buffer = [0u8; 512];
        let len = bled_core::io::encode_postcard(&playlist, &mut buffer).unwrap();

        let decoded_postcard = internal_decode_playlist(&buffer[..len]).unwrap();
        assert_eq!(decoded_postcard, playlist);
    }

    #[test]
    fn test_validate_and_encode_fixtures() {
        let valid_json = br#"[
            {
                "name": "strip",
                "layout": { "linear_array": {} },
                "spans": [
                    { "name": "a", "channel": 0, "start": 0, "length": 10 }
                ]
            }
        ]"#;
        let encoded = internal_validate_and_encode_fixtures(valid_json).unwrap();
        let round_trip = internal_decode_fixtures(&encoded).unwrap();
        assert_eq!(round_trip.as_slice().len(), 1);
        assert_eq!(round_trip.as_slice()[0].name().as_str(), "strip");

        let overlapping_json = br#"[
            {
                "name": "strip",
                "layout": { "linear_array": {} },
                "spans": [
                    { "name": "a", "channel": 0, "start": 0, "length": 10 },
                    { "name": "b", "channel": 0, "start": 5, "length": 5 }
                ]
            }
        ]"#;
        assert!(internal_validate_and_encode_fixtures(overlapping_json).is_err());

        let invalid_channel_json = br#"[
            {
                "name": "strip",
                "layout": { "linear_array": {} },
                "spans": [
                    { "name": "a", "channel": 4, "start": 0, "length": 1 }
                ]
            }
        ]"#;
        assert!(internal_validate_and_encode_fixtures(invalid_channel_json).is_err());
    }

    #[test]
    fn test_effect_preset_decoding() {
        let json = br#"{
            "name": "Pink Painter",
            "module": "span_painter.wasm",
            "command": [1, 0, 0],
            "parameters": [255, 0, 255]
        }"#;
        let preset = internal_decode_effect_preset(json).unwrap();
        assert_eq!(preset.name().as_str(), "Pink Painter");
        assert_eq!(preset.module().as_str(), "span_painter.wasm");
        assert_eq!(preset.command().as_slice(), &[1, 0, 0]);
        assert_eq!(preset.parameters().as_slice(), &[255, 0, 255]);
    }

    #[test]
    fn test_effect_preset_encoding() {
        let encoded =
            internal_encode_effect_preset("Pink Painter", "span_painter.wasm", &[1, 0], &[255, 0])
                .unwrap();
        let decoded = internal_decode_effect_preset(&encoded).unwrap();
        assert_eq!(decoded.name().as_str(), "Pink Painter");
        assert_eq!(decoded.module().as_str(), "span_painter.wasm");
        assert_eq!(decoded.command().as_slice(), &[1, 0]);
        assert_eq!(decoded.parameters().as_slice(), &[255, 0]);

        assert!(internal_encode_effect_preset("", "demo.wasm", &[], &[]).is_err());
        assert!(internal_encode_effect_preset("0123456789abcdefX", "demo.wasm", &[], &[]).is_err());
        assert!(internal_encode_effect_preset("Demo", "", &[], &[]).is_err());
        assert!(internal_encode_effect_preset("Demo", "demo.wasm", &[0; 513], &[]).is_err());
        assert!(internal_encode_effect_preset("Demo", "demo.wasm", &[], &[0; 513]).is_err());
    }
}
