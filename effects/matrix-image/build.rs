use bled_effect::bled_core::effect::{EffectPreset, Field, TypedBufferMut, Utf8};
use std::{fs, io, path::PathBuf};

const MAX_PATH_BYTES: usize = 64;
const PARAM_PATH: Field<Utf8<MAX_PATH_BYTES>> = Field::at_byte(0);

fn preset_for_path(name: &str, image_path: &str) -> EffectPreset {
    let mut raw = [0u8; MAX_PATH_BYTES];
    let mut buf = TypedBufferMut::new(&mut raw);
    buf.set(&PARAM_PATH, image_path).unwrap();

    EffectPreset::new(
        name.try_into().unwrap(),
        "matrix_image.wasm".try_into().unwrap(),
        [].into(),
        raw.as_slice().try_into().unwrap(),
    )
}

fn generate_demo_ppm(width: u32, height: u32) -> Vec<u8> {
    let header = format!("P6\n{width} {height}\n255\n");
    let mut bytes = Vec::with_capacity(header.len() + (width * height * 3) as usize);
    bytes.extend_from_slice(header.as_bytes());

    let max_x = width.saturating_sub(1).max(1);
    let max_y = height.saturating_sub(1).max(1);

    for y in 0..height {
        for x in 0..width {
            let r = ((x * 255) / max_x) as u8;
            let g = ((y * 255) / max_y) as u8;
            let b = (((max_x - x + max_y - y) * 255) / (max_x + max_y)) as u8;
            bytes.extend_from_slice(&[r, g, b]);
        }
    }

    bytes
}

fn write_demo_assets() -> io::Result<()> {
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let output_dir = out_dir
        .ancestors()
        .nth(3)
        .expect("Cargo OUT_DIR should be under the target profile directory");
    let assets_dir = output_dir.join("assets");
    fs::create_dir_all(&assets_dir)?;

    for (name, width, height) in [
        ("demo-16x12.ppm", 16, 12),
        ("demo-16x16.ppm", 16, 16),
        ("demo-50x12.ppm", 50, 12),
    ] {
        fs::write(assets_dir.join(name), generate_demo_ppm(width, height))?;
    }

    Ok(())
}

fn main() {
    bled_effect::presets::write_presets(&[
        preset_for_path("Demo 16x12", "demo-16x12.ppm"),
        preset_for_path("Demo 16x16", "demo-16x16.ppm"),
        preset_for_path("Demo 50x12", "demo-50x12.ppm"),
    ])
    .unwrap();

    write_demo_assets().unwrap();
}
