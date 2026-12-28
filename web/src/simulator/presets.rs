//! Built-in fixture templates and default files for the simulator.

/// A named, selectable fixture configuration template.
pub struct FixturePreset {
    pub key: &'static str,
    pub label: &'static str,
    pub fixtures_json: &'static str,
}

pub const FIXTURE_PRESETS: &[FixturePreset] = &[
    FixturePreset {
        key: "combo",
        label: "Matrix + Ring + Strip (Default)",
        fixtures_json: COMBO_FIXTURES_JSON,
    },
    FixturePreset {
        key: "badge",
        label: "BLED Badge (50×12 Matrix)",
        fixtures_json: BADGE_FIXTURES_JSON,
    },
    FixturePreset {
        key: "matrix16x16",
        label: "16×16 Matrix",
        fixtures_json: MATRIX16X16_FIXTURES_JSON,
    },
    FixturePreset {
        key: "rings",
        label: "Concentric Rings + Arc",
        fixtures_json: RINGS_FIXTURES_JSON,
    },
    FixturePreset {
        key: "onboard",
        label: "Onboard 4-LED Default",
        fixtures_json: ONBOARD_FIXTURES_JSON,
    },
];

pub fn find_preset(key: &str) -> Option<&'static FixturePreset> {
    FIXTURE_PRESETS.iter().find(|preset| preset.key == key)
}

const COMBO_FIXTURES_JSON: &str = r#"[
    {
        "name": "matrix",
        "layout": {
            "matrix2d": {
                "width": 16,
                "height": 12,
                "origin": "TopLeft",
                "layout": "RowMajor",
                "wiring_order": "Serpentine"
            }
        },
        "spans": [
            { "name": "top-half", "channel": 0, "start": 0, "length": 96 },
            { "name": "bottom-half", "channel": 0, "start": 96, "length": 96 }
        ]
    },
    {
        "name": "ring",
        "layout": { "circular_array": { "degrees": 360.0 } },
        "spans": [
            {
                "name": "ring-leds",
                "channel": 1,
                "start": 0,
                "length": 24,
                "limit": { "mode": "rescale", "limit": { "r": 200, "g": 200, "b": 255 } }
            }
        ]
    },
    {
        "name": "strip",
        "layout": { "linear_array": {} },
        "spans": [
            { "name": "left", "channel": 2, "start": 0, "length": 16 },
            {
                "name": "right",
                "channel": 2,
                "start": 16,
                "length": 16,
                "limit": { "mode": "clamp", "limit": { "r": 180, "g": 180, "b": 180 } }
            }
        ]
    }
]"#;

const BADGE_FIXTURES_JSON: &str = r#"[
    {
        "name": "badge",
        "layout": {
            "matrix2d": {
                "width": 50,
                "height": 12,
                "origin": "TopLeft",
                "layout": "RowMajor",
                "wiring_order": "Serpentine"
            }
        },
        "spans": [
            { "name": "ch0", "channel": 0, "start": 0, "length": 150 },
            { "name": "ch1", "channel": 1, "start": 0, "length": 150 },
            { "name": "ch2", "channel": 2, "start": 0, "length": 150 },
            { "name": "ch3", "channel": 3, "start": 0, "length": 150 }
        ]
    }
]"#;

const MATRIX16X16_FIXTURES_JSON: &str = r#"[
    {
        "name": "panel",
        "layout": {
            "matrix2d": {
                "width": 16,
                "height": 16,
                "origin": "TopLeft",
                "layout": "RowMajor",
                "wiring_order": "Serpentine"
            }
        },
        "spans": [{ "name": "pixels", "channel": 0, "start": 0, "length": 256 }]
    }
]"#;

const RINGS_FIXTURES_JSON: &str = r#"[
    {
        "name": "outer-ring",
        "layout": { "circular_array": { "degrees": 360.0 } },
        "spans": [{ "name": "outer", "channel": 0, "start": 0, "length": 24 }]
    },
    {
        "name": "inner-ring",
        "layout": { "circular_array": { "degrees": 360.0 } },
        "spans": [{ "name": "inner", "channel": 1, "start": 0, "length": 12 }]
    },
    {
        "name": "arch",
        "layout": { "circular_array": { "degrees": 180.0 } },
        "spans": [{ "name": "arc", "channel": 2, "start": 0, "length": 16 }]
    }
]"#;

const ONBOARD_FIXTURES_JSON: &str = r#"[
    {
        "name": "onboard",
        "layout": { "linear_array": {} },
        "spans": [
            { "name": "led", "channel": 0, "start": 0, "length": 1 },
            { "name": "led", "channel": 1, "start": 0, "length": 1 },
            { "name": "led", "channel": 2, "start": 0, "length": 1 },
            { "name": "led", "channel": 3, "start": 0, "length": 1 }
        ]
    }
]"#;

/// The default playlist written to `/playlist.json` on a fresh simulator.
pub const DEFAULT_PLAYLIST_JSON: &str = r#"[
    { "path": "/effects/matrix_text/matrix_text.wasm", "duration": 15000 },
    { "path": "/effects/matrix_game_of_life/matrix_game_of_life.wasm", "duration": 15000 },
    { "path": "/effects/matrix_colour_chase/matrix_colour_chase.wasm", "duration": 10000 },
    { "path": "/effects/span_colour_chase/fast.json", "duration": 10000 },
    { "path": "/effects/span_colour_chase/slow.json", "duration": 10000 }
]"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::config::decode_fixtures;

    #[test]
    fn every_fixture_preset_decodes_and_validates() {
        for preset in FIXTURE_PRESETS {
            let fixtures =
                decode_fixtures(preset.fixtures_json.as_bytes()).unwrap_or_else(|error| {
                    panic!("preset \"{}\" failed to decode: {error}", preset.key)
                });
            fixtures
                .validate::<{ crate::device::config::CHANNEL_COUNT }>()
                .unwrap_or_else(|error| {
                    panic!("preset \"{}\" failed to validate: {error}", preset.key)
                });
        }
    }

    #[test]
    fn find_preset_looks_up_by_key() {
        assert!(find_preset("combo").is_some());
        assert!(find_preset("unknown").is_none());
    }

    #[test]
    fn default_playlist_decodes() {
        let playlist: bled_core::effect::EffectPlaylist =
            bled_core::io::decode_json(DEFAULT_PLAYLIST_JSON.as_bytes()).unwrap();
        assert_eq!(playlist.as_slice().len(), 5);
    }
}
