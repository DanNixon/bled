use bled_effect::bled_core::effect::{EffectPreset, Field, TypedBufferMut};

const PARAM_DELAY: Field<u16> = Field::at_byte(0);
const PARAM_BRIGHTNESS: Field<u8> = Field::at_byte(2);

fn preset_for_delay(name: &str, delay_ms: u16) -> EffectPreset {
    let mut raw = [0u8; 3];
    let mut buf = TypedBufferMut::new(&mut raw);
    buf.set(&PARAM_DELAY, delay_ms).unwrap();
    buf.set(&PARAM_BRIGHTNESS, 0xFF).unwrap();

    EffectPreset::new(
        name.try_into().unwrap(),
        "span_colour_chase.wasm".try_into().unwrap(),
        [].into(),
        raw.into(),
    )
}

fn main() {
    bled_effect::presets::write_presets(&[
        preset_for_delay("Slow", 1000),
        preset_for_delay("Fast", 250),
    ])
    .unwrap();
}
