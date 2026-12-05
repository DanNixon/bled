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

Open the [web UI](https://dannixon.github.io/bled/https://dannixon.github.io/bled/) in a supported browser.
For BLE, only Chrome flavoured browsers are known to work.
For USB, and recent browser should be fine.

Select the appropriate connection method and device.
You should then see the device information populated in the UI.

## Configuration

Configuration is currently only done by manually editing various [configuration files](./configuration-files.md).
These can be edited via the files page in the web UI, or via USB MSC.

To make the SD card appear as a storage device over USB, boot the board with the B button held down.

## Fixtures

TODO

## Effects, presets and playlists

TODO
