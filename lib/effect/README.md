# bled-effect

`bled-effect` is a helper library for building BLED effects in Rust and compiling them to WebAssembly.
It provides the guest effect trait, frame, file loading from SD card, matrix canvas, and command/parameter buffer helpers, a runtime, and the `wasm_effect!` macro that emits the exports and manifest expected by BLED.
