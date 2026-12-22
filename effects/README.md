# Effects

WebAssembly effects built with [`bled-effect`](../lib/effect).

Each subdirectory is a self-contained Cargo crate with its own README, and builds to a `.wasm` module plus any presets it generates.
The `just -f effects/Justfile dist` recipe (run as part of `just build`) builds all of them and assembles `effects/dist`, which is also the contents of the pre-built effects download.

| Effect | Module | Requires | Summary |
| :-- | :-- | :-- | :-- |
| [Matrix Colour Chase](matrix-colour-chase/README.md) | `matrix_colour_chase/matrix_colour_chase.wasm` | At least one `Matrix2d` fixture | Steps one lit pixel through every matrix, cycling colours |
| [Matrix Game of Life](matrix-game-of-life/README.md) | `matrix_game_of_life/matrix_game_of_life.wasm` | A `Matrix2d` fixture | Three colour-channel Game of Life simulations |
| [Matrix Image](matrix-image/README.md) | `matrix_image/matrix_image.wasm` | A `Matrix2d` fixture | Reads and displays a binary PPM (`P6`) image from the SD card |
| [Matrix Nexus](matrix-nexus/README.md) | `matrix_nexus/matrix_nexus.wasm` | A `Matrix2d` fixture | Simulates the original Android Nexus live wallpaper |
| [Matrix Pride Flags](matrix-pride-flags/README.md) | `matrix_pride_flags/matrix_pride_flags.wasm` | A `Matrix2d` fixture | Displays up to five pride flags side by side |
| [Matrix Text](matrix-text/README.md) | `matrix_text/matrix_text.wasm` | A `Matrix2d` fixture | Renders static or scrolling text |
| [Span Colour Chase](span-colour-chase/README.md) | `span_colour_chase/span_colour_chase.wasm` | At least one span | Cycles colours across every span |
| [Span Painter](span-painter/README.md) | `span_painter/span_painter.wasm` | A valid fixture and span | Paints a single span a solid colour |

For installing, loading, and controlling effects, see [Effects](../docs/effects.md).
For the effect file formats, see [Configuration Files](../docs/configuration-files.md).

Each effect's manifest is the authoritative description of its buffers: the web UI displays the same field names, types, offsets, and descriptions that the effect declares.
