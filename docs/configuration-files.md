# Configuration Files

BLED reads its configuration from files at the root of the SD card.
You can edit them in the web UI's **SD card** panel or by mounting the card over USB MSC (boot with the B button held).

If a built-in configuration file is missing or invalid, BLED writes a default; an existing unreadable or invalid file is renamed to a corresponding `*-OLD.*` path when possible.
Reload settings or reboot as appropriate after editing.

## Device Name

Active file location on SD card: `/device-name.txt`

The file contains one device name as plain text.
The name must not be empty and can be up to 16 bytes.
It is used as the BLE advertising name and in device identification.

e.g.:
```text
bled-lamp
```

If the file is absent or invalid, the default is `bled-default`.

## BLE Passkey

Active file location on SD card: `/ble-passkey.txt`

The file contains a decimal integer from `000000` through `999999`.
It is the six-digit passkey used for BLE pairing; values with fewer than six digits are zero-padded when displayed (for example, `42` is shown as `000042`).

```text
123456
```

The default passkey is `123456`.
See [BLE Pairing](./ble-pairing.md) for pairing instructions and bond-storage details.

## Fixtures

Active file location on SD card: `/fixtures.json`

This JSON file is an array of up to 8 fixtures.
A fixture has a human-readable `name`, a pixel `layout`, and up to 8 physical `spans`.
Names are limited to 16 bytes.
Each span describes a contiguous range of pixels on one output channel:

- `channel`: zero-based output channel index.
- `start`: zero-based index of the first pixel on that channel.
- `length`: number of pixels in the span.
- `limit` (optional): per-channel RGB brightness limiting.
  Each `r`, `g`, and `b` value is from `0` to `255`.
  `clamp` caps values above the limit; `rescale` scales the full `0`–`255` range down to the limit.
  Omitting `limit` applies no limit.

Spans on the same channel must not overlap, even if they belong to different fixtures.
The complete configuration must fit the device's LED buffer; invalid configurations fall back to the default.
Pixel indices and lengths are counts of physical LEDs, not bytes.

The default configuration contains one `onboard` linear fixture, with one LED at index `0` on each of the four output channels.
Here is an example with linear, circular, and matrix layouts and both brightness-limit modes:

```json
[
  {
    "name": "strip",
    "layout": { "linear_array": {} },
    "spans": [
      { "name": "main", "channel": 0, "start": 0, "length": 60 },
      {
        "name": "accent",
        "channel": 0,
        "start": 60,
        "length": 12,
        "limit": {
          "mode": "rescale",
          "limit": { "r": 80, "g": 120, "b": 255 }
        }
      }
    ]
  },
  {
    "name": "ring",
    "layout": { "circular_array": { "degrees": 180.0 } },
    "spans": [
      {
        "name": "ring-leds",
        "channel": 1,
        "start": 0,
        "length": 24,
        "limit": {
          "mode": "clamp",
          "limit": { "r": 64, "g": 64, "b": 64 }
        }
      }
    ]
  },
  {
    "name": "matrix",
    "layout": {
      "matrix2d": {
        "width": 8,
        "height": 8,
        "origin": "TopLeft",
        "layout": "RowMajor",
        "wiring_order": "Serpentine"
      }
    },
    "spans": [
      { "name": "pixels", "channel": 2, "start": 0, "length": 64 }
    ]
  }
]
```

### Layouts

Choose exactly one layout variant for each fixture.

#### `linear_array`

A straight line; its value is `{}`.

#### `circular_array`

A circle or arc; `degrees` gives the arc angle (for example, `360.0` for a full circle).

#### `matrix2d`

A grid.
`width` and `height` describe its dimensions; `origin` is `TopLeft`, `BottomLeft`, `TopRight`, or `BottomRight`; `layout` is `RowMajor` or `ColumnMajor`; and `wiring_order` is `Linear` or `Serpentine`.
The matrix dimensions should match the pixel count in its span.

### Brightness limits

For `limit.mode`, use `clamp` or `rescale`.
For example, a clamp limit of `{ "r": 64, "g": 64, "b": 64 }` clips each color component at 64, while rescale maps full intensity to the corresponding limit.

## Playlists

Location of default playlist on SD card: `/playlist.json`

A playlist is a JSON array containing up to 16 entries.
Each entry has a `path` to a `.wasm` effect module or `.json` effect preset.
Paths may be absolute or relative to the playlist file's directory.
For example, `effects/chase.wasm` in `/playlists/evening.json` resolves to `/playlists/effects/chase.wasm`.

Optional `duration` is an integer number of milliseconds before automatically advancing; omit it or use `null` to keep the entry active until it is changed another way.
Optional `after` selects the next entry when the duration expires.
It can be `"random"` or an object such as `{ "shift": 1 }`.
A shift is a signed 8-bit integer (`-128`–`127`) relative to the current entry; it wraps around at the ends and defaults to `1` (the next entry).
Use a negative shift to go backwards, or `0` to repeat the same entry.

```json
[
  {
    "path": "/effects/matrix_colour_chase/matrix_colour_chase.wasm",
    "duration": 30000
  },
  {
    "path": "/effects/span_colour_chase/fast.json",
    "duration": 10000,
    "after": "random"
  },
  {
    "path": "/effects/matrix_game_of_life/matrix_game_of_life.wasm",
    "after": { "shift": -1 }
  }
]
```

The default playlist runs the `Fast` and `Slow` presets of `Span Colour Chase` for 10 seconds each (`Shift(1)` after each entry).
You can also create additional playlist JSON files and activate them by path in the web UI.

## Button Handlers

Active file location on SD card: `/buttons.json`

This JSON file is an array of up to 8 handlers that trigger actions from the three onboard buttons (`a`, `b`, `c`).
Each handler has a `button`, a `trigger`, and `actions`: a list of 1 to 4 actions run in order when the trigger fires.

`trigger` is one of:

- `"pressed"`: fires the instant the button is pushed down.
- `{ "held": <ms> }`: fires once the button has been held continuously for at least `<ms>` milliseconds; it only fires once per press, even if held longer.
- `{ "released": <ms> }`: fires when the button is released, but only if it had been held for at least `<ms>` milliseconds first.

Each action is one of:

- `{ "playlist_jump": <n> }`: moves the active playlist `<n>` entries relative to the current one (negative values move backwards), independent of each entry's own `after` action. Does nothing if no playlist is active.
- `"unload_playlist"`: unloads the active playlist, leaving the currently active effect running.
- `"unload_effect"`: unloads the active effect (and any active playlist).
- `"clear_output"`: clears the LED output.
- `"fixture_reload"`: reloads the fixture configuration (and active effect) from the SD card.
- `"reboot"`: reboots the device.

```json
[
  { "button": "a", "trigger": "pressed", "actions": [{ "playlist_jump": 1 }] },
  { "button": "b", "trigger": { "held": 3000 }, "actions": ["reboot"] },
  {
    "button": "c",
    "trigger": { "released": 5000 },
    "actions": ["clear_output", "unload_playlist"]
  }
]
```

The default configuration contains a single handler: pressing button A advances the active playlist to its next entry.
This is unrelated to the boot-time button holds described in [Getting Started](./getting-started.md) (button A to format the SD card, button B to mount it over USB MSC), which only apply during the short window immediately after power-on.

## Effect Presets

An effect preset is a JSON file with a `.json` extension.
It can be selected as an effect directly or referenced from a playlist.
Store it wherever convenient on the SD card; paths in its `module` field are resolved relative to the preset file unless they start with `/`.

The required `name` is a label (up to 16 bytes), and `module` is the path to the `.wasm` effect.
`command` and `parameters` are optional arrays of byte values (`0`–`255`), each up to 512 bytes; omitted arrays default to empty.
These bytes use the selected effect's command and parameter format, so their meaning is effect-specific.
The effect's manifest and documentation define those fields; see [Effects](./effects.md) for the bundled effects and for editing buffers in the web UI.

For example, the Matrix Colour Chase effect has a two-byte little-endian `Delay` parameter followed by a one-byte `Brightness` parameter.
This preset sets a 100 ms delay and brightness 15:

```json
{
  "name": "Slow chase",
  "module": "/effects/matrix_colour_chase/matrix_colour_chase.wasm",
  "parameters": [100, 0, 15]
}
```

`command` is omitted here because this effect has no commands.
For an effect that uses command bytes, include them as a JSON byte array, for example `"command": [1]`; check that effect's documentation before choosing values.
Preset JSON files are limited to 5 KiB.
