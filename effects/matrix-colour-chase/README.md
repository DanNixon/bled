# Matrix Colour Chase

Steps a single lit pixel through every fixture with a `Matrix2d` layout.
Each pass visits the matrix one column at a time with an increasing row index, then moves to the next matrix.
After all matrices have been covered, the next colour is used: red, green, blue, cyan, magenta, yellow, white, then off.

## Requirements

At least one fixture with a `matrix2d` layout.
All matrix fixtures are used in configuration order; fixtures with other layouts are ignored.

## Commands

Command buffer: none.

## Parameters

Parameter buffer: 3 bytes.

| Field | Offset | Type | Default | Description |
| :-- | :-- | :-- | :-- | :-- |
| Delay | 0–1 | `u16` little-endian | 100 ms | Time between pixel steps. Values below 1 are treated as 1 ms. |
| Brightness | 2 | `u8` | 15 | Maximum channel intensity used for the lit pixel. |

For example, `parameters: [100, 0, 15]` in a preset sets a 100 ms delay and brightness 15.

## Presets

No bundled presets.
