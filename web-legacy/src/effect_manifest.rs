//! Active effect manifest Postcard decoder.

use bled_core::effect::EffectManifest;
use wasm_bindgen::prelude::*;

/// Pure Rust decoding of the effect's Postcard-encoded manifest.
pub fn internal_decode_effect_manifest(data: &[u8]) -> Result<EffectManifest, String> {
    bled_core::io::decode_postcard(data)
        .map_err(|e| format!("failed to decode EffectManifest: {e}"))
}

/// Decodes the Postcard manifest into its name and typed buffer field descriptors.
#[wasm_bindgen]
pub fn decode_effect_manifest(data: &[u8]) -> Result<JsValue, JsError> {
    let manifest = internal_decode_effect_manifest(data).map_err(|e| JsError::new(&e))?;
    serde_wasm_bindgen::to_value(&manifest)
        .map_err(|e| JsError::new(&format!("failed to serialize EffectManifest: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bled_core::{
        RGB8, buffer_enum,
        effect::{Field, FieldType, ManifestDef, Utf8},
    };

    buffer_enum! {
        enum DemoMode {
            0 => Static ("Static", "Hold current frame"),
            1 => Chase ("Chase"),
        }
    }

    #[test]
    fn manifest_postcard_decodes_field_descriptors() {
        const MODE: Field<DemoMode> = Field::at_byte(0)
            .with_name("Mode")
            .with_description("Effect mode");
        const TRIGGER: Field<bool> = Field::at_bit(1, 3);
        const COLOUR: Field<RGB8> = Field::at_byte(0).with_name("Colour");
        const LABEL: Field<Utf8<32>> = Field::at_byte(3)
            .with_name("Label")
            .with_description("Display text");

        const DEF: ManifestDef<'static> = ManifestDef::new("Demo")
            .commands(&[MODE.manifest(), TRIGGER.manifest()])
            .parameters(&[COLOUR.manifest(), LABEL.manifest()]);
        const LEN: usize = DEF.encoded_len();
        const BYTES: [u8; LEN] = DEF.encode_postcard();

        let manifest = internal_decode_effect_manifest(&BYTES).unwrap();
        assert_eq!(manifest.name().as_str(), "Demo");

        assert_eq!(manifest.command_descriptors().len(), 2);
        let cmd_mode = &manifest.command_descriptors()[0];
        assert_eq!(cmd_mode.name().as_deref(), Some("Mode"));
        assert_eq!(cmd_mode.description().as_deref(), Some("Effect mode"));
        assert_eq!(*cmd_mode.bit_offset(), 0);
        match cmd_mode.ty() {
            FieldType::Enum { variants } => {
                assert_eq!(variants.len(), 2);
                assert_eq!(*variants[0].value(), 0);
                assert_eq!(variants[0].name().as_str(), "Static");
                assert_eq!(
                    variants[0].description().as_deref(),
                    Some("Hold current frame")
                );
                assert_eq!(*variants[1].value(), 1);
                assert_eq!(variants[1].name().as_str(), "Chase");
                assert_eq!(*variants[1].description(), None);
            }
            other => panic!("unexpected command field type: {other:?}"),
        }

        let cmd_trigger = &manifest.command_descriptors()[1];
        assert_eq!(*cmd_trigger.name(), None);
        assert_eq!(*cmd_trigger.description(), None);
        assert_eq!(*cmd_trigger.bit_offset(), 11);
        assert_eq!(*cmd_trigger.ty(), FieldType::Bool);

        assert_eq!(manifest.parameter_descriptors().len(), 2);
        assert_eq!(
            manifest.parameter_descriptors()[0].name().as_deref(),
            Some("Colour")
        );
        assert_eq!(*manifest.parameter_descriptors()[0].ty(), FieldType::Rgb8);
        assert_eq!(
            *manifest.parameter_descriptors()[1].ty(),
            FieldType::Utf8 { max_bytes: 32 }
        );
    }

    #[test]
    fn invalid_manifest_is_rejected() {
        assert!(internal_decode_effect_manifest(b"").is_err());
        assert!(internal_decode_effect_manifest(b"\xff\xff\xff").is_err());
    }
}
