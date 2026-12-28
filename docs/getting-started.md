# Getting Started

## Flashing

Firstly, download the latest firmware from [here](https://nightly.link/dannixon/bled/workflows/ci/main/firmware.zip).
This download contains the `.uf2` files for each board variant that BLED supports.
Flashing is the usual process of plugging in the board via USB with the bootloader button pressed and dropping the appropriate file into the virtual storage device.

Note that while BLED is still in heavy development, the web config tool may not work on every version of the firmware.
If you get errors that are not known issues, try updating to the latest firmware.

## First Boot

Insert a micro SD card and power the board on with the A button held down.
This will format the SD card as exFAT in a way that is known to work with the firmware (formatting it as exFAT elsewhere *should* work, but formatting it in the device *will* work).
Once formatting is done, you should see a steady blink from the status LED every second.

## Connecting

You can connect to the board via either USB or Bluetooth LE.
For BLE, see [BLE Pairing](./ble-pairing.md) for instructions on pairing various devices.
For USB, simply connect the board via USB.

Open the [web UI](https://dannixon.github.io/bled/) in a supported browser.
For BLE, only Chrome flavoured browsers are known to work.
For USB, any recent browser should be fine.

Select the appropriate connection method and device.
You should then see the device information populated in the UI.

## Configuration

Configuration lives in files on the SD card, described in [Configuration Files](./configuration-files.md).
You can edit them in the web UI's **SD card** panel or by mounting the card over USB MSC.

To make the SD card appear as a storage device over USB, boot the board with the B button held down.

## Fixtures

Fixtures are complete lighting items, think of them as the equivalent of a fixture in a stage lighting setup.
They may be made up of several chunks of contiguous pixels, on any combination of output channels.

A fixture has a layout that defines how the pixels are arranged.
Effects may determine how to light, or whether to light at all, the pixels based on the layout.

## Effects, presets and playlists

An effect is a lighting effect, compiled to a WebAssembly module, that can be run on a BLED controller.
Effects take control of the entire board, and only a single effect can be active at a time.

An effect has command and parameter buffers which may be used to control the effect.
Commands are one shot items that modify the state of the effect in a one time manner, parameters are values that are part of the effect's state.
e.g. in [Matrix Game of Life](../effects/matrix-game-of-life), resetting the game to a new random state is a command, while the speed at which the game runs is a parameter.

Presets are simply files that provide the filename of an effect and a command and parameter buffer that are set when the effect is loaded.

Playlists are a collection of effects or presets and instructions defining how they are selected and played.

See [Effects](./effects.md) for how to install, load, and control effects, presets, and playlists, including the bundled effects and their parameters.
