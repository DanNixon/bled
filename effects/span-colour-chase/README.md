# Span Colour Chase

Cycles through every span of every fixture and fills it with red, green, blue, cyan, magenta, yellow, white, then off.
A simple way to check an LED setup and fixture configuration.

## Requirements

At least one configured span.
Spans are visited in configuration order.

## Commands

Command buffer: none.

## Parameters

Parameter buffer: 3 bytes.

| Field | Offset | Type | Default | Description |
| :-- | :-- | :-- | :-- | :-- |
| Delay | 0–1 | `u16` little-endian | 500 ms | Time between colour steps. Values below 1 are treated as 1 ms. |
| Brightness | 2 | `u8` | 255 | Maximum channel intensity used for the lit span. |

## Presets

| Preset | Notes |
| :-- | :-- |
| Slow (`slow.json`) | 1000 ms (1 s) per step and full brightness. |
| Fast (`fast.json`) | 250 ms per step and full brightness. |
