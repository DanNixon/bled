# Matrix Text

Renders static or horizontally scrolling UTF-8 text on the first fixture with a `Matrix2d` layout.

## Requirements

A fixture with a `matrix2d` layout.
The first matrix in the configuration is used; fixtures with other layouts and later matrices are ignored.
Characters the selected font cannot render are skipped.

## Commands

Command buffer: none.

## Parameters

Parameter buffer: 73 bytes.

| Field | Offset | Type | Default | Description |
| :-- | :-- | :-- | :-- | :-- |
| Font | 0 | enum (`u8`) | 0 (Helvetica 8) | Font used to render the text. Unknown values fall back to Helvetica 8. |
| Scroll Speed | 1 | `u8` | 10 | Horizontal scroll speed in pixels per second. `0` renders the text statically. |
| Scroll Step | 2 | `u8` | 1 | Horizontal scroll step in pixels per render. `0` renders the text statically. |
| Text Colour | 3–5 | RGB | `#ffffff` | Foreground colour. |
| Background Colour | 6–8 | RGB | `#000000` | Background colour. |
| Text | 9–72 | UTF-8 | `Hello, BLED!` | Up to 64 bytes, NUL-padded. |

### Fonts

| Value | Name | Description |
| :-- | :-- | :-- |
| 0 | Helvetica 8 | 10px Helvetica regular (extended Latin) |
| 1 | Helvetica Bold 8 | 10px Helvetica bold |
| 2 | New Century 8 | 10px New Century Schoolbook regular |
| 3 | New Century Bold 8 | 10px New Century Schoolbook bold |
| 4 | Times 8 | 10px Times New Roman regular |
| 5 | Times Bold 8 | 10px Times New Roman bold |
| 6 | Ten Fat Guys | 10px bold pixel font |
| 7 | Ten Thin Guys | 10px thin pixel font |
| 8 | Helvetica 10 | 12px Helvetica regular |
| 9 | Helvetica Bold 10 | 12px Helvetica bold |
| 10 | New Century 10 | 12px New Century Schoolbook regular |
| 11 | New Century Bold 10 | 12px New Century Schoolbook bold |
| 12 | Times 10 | 12px Times New Roman regular |
| 13 | Times Bold 10 | 12px Times New Roman bold |
| 14 | Digital Disco | 12px bold display font |
| 15 | Digital Disco Thin | 12px thin display font |

## Presets

No bundled presets.
