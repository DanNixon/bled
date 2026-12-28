//! In-browser BLED device emulator:
//! hosts real effect `.wasm` modules and renders them to a virtual LED buffer, without any physical hardware.

pub mod bundled_effects;
pub mod device;
pub mod effect_host;
pub mod geometry;
pub mod path;
pub mod presets;
pub mod render;
