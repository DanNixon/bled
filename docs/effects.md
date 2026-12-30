# Effects

An effect is a WebAssembly module (`.wasm`) that renders pixels on a BLED controller.
Only one effect can be active at a time, and it is responsible for the entire LED output.
Effects that need to know about geometry select the fixtures they understand by layout; for example, the matrix effects only use fixtures with a `Matrix2d` layout.

## Getting effects

Pre-built effects are available from the latest CI build [Effects (WebAssembly modules and presets)](https://nightly.link/dannixon/bled/workflows/ci/main/effects.zip).
Each effect has its own directory containing the module and any bundled presets.

Copy the effect directories into an `effects` directory at the root of the SD card, so that modules and presets live at paths such as `/effects/matrix_text/matrix_text.wasm` and `/effects/span_painter/pink-painter.json`.
You can also upload `effects.zip` directly from the web UI's **SD card** panel by setting the extract directory to `/effects`.
The bundled presets refer to their `.wasm` modules by relative filename, so they work wherever the effect directory is placed on the SD card as long as the preset and module stay in the same directory.
Modules and presets can be loaded from any path; all paths are limited to 64 bytes.

The web UI's built-in simulator bundles the same effects, so you can try them without hardware.

## Loading and unloading

With a device connected:

1. Select the device, then **Effects** in the device tree.
2. Enter a Wasm module or preset path.
3. Select **Load effect**.
4. Use **Unload** to stop the effect.

The panel shows the active effect, its running or failure status, the last render delay used by the scheduler, and its command and parameter buffers.
Failures remain visible after an effect stops or is unloaded, and are cleared when another effect load is attempted.
Loading an effect replaces any currently active one.
Effects and presets can also be loaded directly from the file browser in the **SD card** panel using the **Load effect** and **Load preset** action buttons.

At boot the firmware loads `/playlist.json` and starts its first entry if it has any.
If the playlist is empty or all of its entries fail to load, no effect is active until you load one.

In the simulator, **Start Simulator** creates a device with a small demo playlist that starts automatically.
The **Effects** panel works the same way, and the simulator controls also allow uploading a `.wasm` module or `.json` preset from disk.

## Commands and parameters

Effects expose two byte buffers:

- **Command buffer**: one-shot actions, such as resetting a simulation or painting a span.
- **Parameter buffer**: persistent configuration, such as speed, colours, and text.

Both buffers have a fixed length chosen by the effect.
The web UI renders a field table from the effect's manifest with each field's name, type, and description, along with appropriate controls (checkboxes, number inputs, colour pickers, enum selectors, and text boxes).
Edit the values, then use **Write command buffer** or **Write parameter buffer** to send them to the device.
The command buffer is consumed by the effect, so a one-shot action generally needs to be written again for each trigger.

Multi-byte integers are little-endian.
Preset files use exactly the same byte layout in their `command` and `parameters` arrays; see [Effect Presets](./configuration-files.md#effect-presets).

## Presets

A preset is a JSON file that names an effect module and supplies initial command and parameter bytes.
Presets are loaded in place of a module path from the **Effects** panel, or referenced from a playlist.
Bundled presets live in the same directory as their `.wasm` effect module and refer to it with a relative `module` path (`<name>.wasm`), so they only need updating if moved to a different directory than the module.
In the **Effects** panel, you can save the current command and parameter buffer values as a preset directly to the device SD card or copy the preset JSON to the clipboard.
The full JSON format is documented in [Effect Presets](./configuration-files.md#effect-presets).

## Playlists

A playlist is a list of effects and presets with optional durations and advance rules.
The default playlist at `/playlist.json` starts automatically at boot.
Other playlists can be loaded by path from the **Playlist** panel in the web UI, or directly from the file browser in the **SD card** panel using the **Load playlist** action button.
If a playlist entry fails to load, it is removed and the playlist advances; when the playlist becomes empty, the effect is unloaded.
If an entry uses the same Wasm module as the currently loaded effect, the firmware keeps the module loaded and reinitialises it in place instead of reloading and recompiling it, so transitions between presets of one effect are fast.
The file format is documented in [Playlists](./configuration-files.md#playlists).

## Effect catalog

See the [effects index](../effects/README.md) for a list of effects.
