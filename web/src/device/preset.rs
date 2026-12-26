//! Effect preset encoding and decoding.
//!
//! A preset is a small JSON file naming an effect's `.wasm` module plus the command and
//! parameter buffer values to set when it loads.

use bled_core::effect::{EffectPreset, MAX_EFFECT_PRESET_JSON_SIZE};

/// Decodes an `EffectPreset` from JSON, as stored on the SD card.
pub fn decode_effect_preset(data: &[u8]) -> Result<EffectPreset, String> {
    bled_core::io::decode_json(data).map_err(|error| format!("failed to decode preset: {error}"))
}

/// Validates and JSON-encodes an `EffectPreset`.
pub fn encode_effect_preset(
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

    let name = name
        .try_into()
        .map_err(|_| "preset name must be 1 to 16 UTF-8 bytes".to_string())?;
    let module = module
        .try_into()
        .map_err(|_| "module path must be 1 to 64 UTF-8 bytes".to_string())?;
    let command = command
        .try_into()
        .map_err(|_| "command buffer exceeds the maximum preset size of 512 bytes".to_string())?;
    let parameters = parameters
        .try_into()
        .map_err(|_| "parameter buffer exceeds the maximum preset size of 512 bytes".to_string())?;

    let preset = EffectPreset::new(name, module, command, parameters);
    let mut buf = vec![0u8; MAX_EFFECT_PRESET_JSON_SIZE];
    let len = bled_core::io::encode_json(&preset, &mut buf)
        .map_err(|error| format!("failed to encode preset: {error}"))?;
    buf.truncate(len);
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_reads_name_module_and_buffers() {
        let json = br#"{
            "name": "Pink Painter",
            "module": "span_painter.wasm",
            "command": [1, 0, 0],
            "parameters": [255, 0, 255]
        }"#;
        let preset = decode_effect_preset(json).unwrap();
        assert_eq!(preset.name().as_str(), "Pink Painter");
        assert_eq!(preset.module().as_str(), "span_painter.wasm");
        assert_eq!(preset.command().as_slice(), &[1, 0, 0]);
        assert_eq!(preset.parameters().as_slice(), &[255, 0, 255]);
    }

    #[test]
    fn encode_then_decode_round_trips() {
        let encoded =
            encode_effect_preset("Pink Painter", "span_painter.wasm", &[1, 0], &[255, 0]).unwrap();
        let decoded = decode_effect_preset(&encoded).unwrap();
        assert_eq!(decoded.name().as_str(), "Pink Painter");
        assert_eq!(decoded.module().as_str(), "span_painter.wasm");
        assert_eq!(decoded.command().as_slice(), &[1, 0]);
        assert_eq!(decoded.parameters().as_slice(), &[255, 0]);
    }

    #[test]
    fn encode_rejects_invalid_input() {
        assert!(encode_effect_preset("", "demo.wasm", &[], &[]).is_err());
        assert!(encode_effect_preset("0123456789abcdefX", "demo.wasm", &[], &[]).is_err());
        assert!(encode_effect_preset("Demo", "", &[], &[]).is_err());
        assert!(encode_effect_preset("Demo", "demo.wasm", &[0; 513], &[]).is_err());
        assert!(encode_effect_preset("Demo", "demo.wasm", &[], &[0; 513]).is_err());
    }
}
