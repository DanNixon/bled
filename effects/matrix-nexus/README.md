# Matrix Nexus

Simulates the original Android Nexus live wallpaper on the first fixture with a `Matrix2d` layout.
Glowing colour pulses with fading trails spawn at random intervals along the matrix edges (and occasionally as 4-way bursts from an interior point), travelling horizontally or vertically across the matrix and blending additively where they cross.

## Requirements

A fixture with a `matrix2d` layout.
The first matrix in the configuration is used; fixtures with other layouts and later matrices are ignored.

## Commands

Command buffer: none.

## Parameters

Parameter buffer: 22 bytes.

| Field | Offset | Type | Default | Description |
| :-- | :-- | :-- | :-- | :-- |
| Frame Interval | 0–1 | `u16` little-endian | 100 ms | Time between animation frames in milliseconds. Values below 1 are treated as 1 ms. |
| Spawn Interval | 2–3 | `u16` little-endian | 500 ms | Approximate time between pulse spawns in milliseconds (`0` disables new spawns). |
| Trail Length | 4 | `u8` | 8 | Length of each pulse's fading tail in pixels. |
| Speed | 5 | `u8` | 15 | Base pulse speed in pixels per second (each pulse varies between `0.7×` and `1.7×` of this speed). |
| Brightness | 6 | `u8` | 255 | Maximum pulse brightness (`0`–`255`). |
| Background Colour | 7–9 | `RGB8` | `#000000` | Background RGB colour. |
| Colour 1 | 10–12 | `RGB8` | `#FF0000` | First pulse RGB colour (Nexus Red). |
| Colour 2 | 13–15 | `RGB8` | `#00CC00` | Second pulse RGB colour (Nexus Green). |
| Colour 3 | 16–18 | `RGB8` | `#0066E6` | Third pulse RGB colour (Nexus Blue). |
| Colour 4 | 19–21 | `RGB8` | `#FFCC00` | Fourth pulse RGB colour (Nexus Yellow). |

## Presets

No bundled presets.
