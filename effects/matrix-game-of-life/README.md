# Matrix Game of Life

Runs three concurrent instances of Conway's Game of Life on the red, green, and blue colour channels of the first fixture with a `Matrix2d` layout.
Each instance is independently randomized on startup and when reset.

## Requirements

A fixture with a `matrix2d` layout.
The first matrix in the configuration is used; fixtures with other layouts and later matrices are ignored.

## Parameters

Command buffer: 1 byte of bit flags.
Parameter buffer: 5 bytes.

| Field | Offset | Type | Default | Description |
| :-- | :-- | :-- | :-- | :-- |
| Step Interval | 0–1 | `u16` little-endian | 500 ms | Delay between simulation generations. |
| Brightness Red | 2 | `u8` | 255 | Brightness of live red cells. |
| Brightness Green | 3 | `u8` | 255 | Brightness of live green cells. |
| Brightness Blue | 4 | `u8` | 255 | Brightness of live blue cells. |

## Commands

A single byte at offset 0, interpreted as bit flags.
Set a bit to regenerate that channel's instance; clear it for no action.
The effect clears each bit after processing it.

| Bit | Mask | Description |
| :-- | :-- | :-- |
| 0 | `0x01` | Reset / regenerate the red instance. |
| 1 | `0x02` | Reset / regenerate the green instance. |
| 2 | `0x04` | Reset / regenerate the blue instance. |

## Presets

| Preset | Parameters | Notes |
| :-- | :-- | :-- |
| Dim GoL (`dim-gol.json`) | `[0, 240, 31, 31, 31]` | 240 ms per step and brightness 31 on every channel. |
