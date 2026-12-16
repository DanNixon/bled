# Matrix Image

Reads a binary PPM (`P6`) image from the SD card in chunks and displays it on the first fixture with a `Matrix2d` layout.

## Requirements

A fixture with a `matrix2d` layout.
The first matrix in the configuration is used; fixtures with other layouts and later matrices are ignored.

The image must use the binary Portable PixMap (`P6`) format with an 8-bit maximum value (`255`), and its pixel dimensions must match the target matrix exactly.
If the file cannot be read, is not a valid `P6` image, or does not match the matrix dimensions, rendering fails with an error.

## Commands

Command buffer: none.

## Parameters

Parameter buffer: 64 bytes.

| Field | Offset | Type | Default | Description |
| :-- | :-- | :-- | :-- | :-- |
| Image Path | 0–63 | UTF-8 | `""` (empty) | Path to a binary PPM (`P6`) image on the SD card, up to 64 bytes, NUL-padded. While empty, the effect remains idle. |

## Presets

Bundled with demo images (`demo-16x12.ppm`, `demo-16x16.ppm`, and `demo-50x12.ppm`):

| Preset | Image Path | Notes |
| :-- | :-- | :-- |
| Demo 16x12 (`demo-16x12.json`) | `/effects/matrix_image/demo-16x12.ppm` | 16×12 gradient image matching the default simulator matrix. |
| Demo 16x16 (`demo-16x16.json`) | `/effects/matrix_image/demo-16x16.ppm` | 16×16 gradient image for 16×16 panels. |
| Demo 50x12 (`demo-50x12.json`) | `/effects/matrix_image/demo-50x12.ppm` | 50×12 gradient image for the BLED Badge. |
