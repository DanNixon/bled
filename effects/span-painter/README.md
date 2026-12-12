# Span Painter

Paints one selected span a solid colour.
This is mainly a demonstration of the effect API: it uses initialization, renders both changed and unchanged frames, and exposes commands and parameters.

## Requirements

A fixture and span index that exist in `/fixtures.json`.
Span indices are scoped to their fixture.

## Commands

Command buffer: 3 bytes.
The command is one-shot: `Draw` is cleared after the span is painted.

| Field | Offset | Type | Default | Description |
| :-- | :-- | :-- | :-- | :-- |
| Draw | bit 0 of byte 0 | `bool` | false | Set to paint the selected span. |
| Fixture | 1 | `u8` | 0 | Zero-based target fixture index. |
| Span | 2 | `u8` | 0 | Zero-based span index within the fixture. |

For example, to paint fixture 0, span 0 red, write command `[1, 0, 0]` and parameters `[255, 0, 0]`.

## Parameters

Parameter buffer: 3 bytes.

| Field | Offset | Type | Default | Description |
| :-- | :-- | :-- | :-- | :-- |
| Colour | 0–2 | RGB | `#ffffff` | Colour painted onto the selected span. |

## Presets

| Preset | Parameters | Notes |
| :-- | :-- | :-- |
| Pink Painter (`pink-painter.json`) | `[255, 0, 255]` | Paints the selected span pink when a draw command is sent. |
