use bled_core::{
    effect::{EffectPreset, MAX_EFFECT_PRESET_JSON_SIZE},
    io::encode_json,
};
use std::{
    fs,
    io::{self, ErrorKind},
    path::PathBuf,
    string::String,
};

/// Convert a preset name into a safe file name stem:
/// lower-cased, with every character that is not an ASCII letter, digit,
/// hyphen, or underscore replaced by a hyphen.
fn preset_file_name(name: &str) -> String {
    name.to_ascii_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '-'
            }
        })
        .collect()
}

/// Serialize presets into JSON files under `output_dir/presets`.
pub fn write_presets(presets: &[EffectPreset]) -> io::Result<()> {
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let output_dir = out_dir
        .ancestors()
        .nth(3)
        .expect("Cargo OUT_DIR should be under the target profile directory");
    let presets_dir = output_dir.join("presets");
    fs::create_dir_all(&presets_dir)?;

    let mut json = [0; MAX_EFFECT_PRESET_JSON_SIZE];
    for preset in presets {
        let file_name = preset_file_name(preset.name().as_str());
        let json_len = encode_json(preset, &mut json)
            .map_err(|error| io::Error::new(ErrorKind::InvalidData, std::format!("{error:?}")))?;
        fs::write(
            presets_dir.join(std::format!("{file_name}.json")),
            &json[..json_len],
        )?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowercases_and_replaces_unsafe_characters() {
        assert_eq!(preset_file_name("My Cool Effect"), "my-cool-effect");
        assert_eq!(preset_file_name("Demo 16x12"), "demo-16x12");
        assert_eq!(preset_file_name("Pride Flags!"), "pride-flags-");
    }

    #[test]
    fn keeps_hyphens_underscores_and_alphanumerics() {
        assert_eq!(preset_file_name("abc-123_XY"), "abc-123_xy");
        assert_eq!(preset_file_name("already-safe"), "already-safe");
    }

    #[test]
    fn replaces_non_ascii_characters() {
        assert_eq!(preset_file_name("Ünïcode!"), "-n-code-");
        assert_eq!(preset_file_name("日本語"), "---");
    }
}
