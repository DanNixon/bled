//! Reactive registry of connected devices, for use as a Leptos context value.

use super::{
    config::DeviceConfig,
    handle::Device,
    transport::{ble, serial, sleep::sleep},
};
use crate::{activity_log::ActivityLog, simulator::device::SimulatedDevice};
use leptos::prelude::*;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

/// Shorthand for a signal holding a value that isn't `Send`/`Sync`, as is universal here:
/// this is a single-threaded, browser-only app.
pub type LocalSignal<T> = RwSignal<T, LocalStorage>;

static NEXT_SERIAL_ID: AtomicU32 = AtomicU32::new(0);
static NEXT_SIMULATOR_ID: AtomicU32 = AtomicU32::new(0);

/// What's currently selected in the device tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Device {
        device_id: String,
    },
    Simulator {
        device_id: String,
    },
    SdCard {
        device_id: String,
    },
    Effect {
        device_id: String,
    },
    Playlist {
        device_id: String,
    },
    Fixture {
        device_id: String,
        fixture: usize,
    },
    Span {
        device_id: String,
        fixture: usize,
        span: usize,
    },
}

impl Selection {
    pub fn device_id(&self) -> &str {
        match self {
            Self::Device { device_id }
            | Self::Simulator { device_id }
            | Self::SdCard { device_id }
            | Self::Effect { device_id }
            | Self::Playlist { device_id }
            | Self::Fixture { device_id, .. }
            | Self::Span { device_id, .. } => device_id,
        }
    }
}

/// One entry in the device list: a handle to the underlying [`Device`] plus reactive signals mirroring the state the UI needs to render.
#[derive(Clone)]
pub struct DeviceEntry {
    pub id: String,
    pub device: LocalSignal<Rc<RefCell<Device>>>,
    pub name: LocalSignal<String>,
    pub config: LocalSignal<Option<Rc<DeviceConfig>>>,
    pub config_error: LocalSignal<Option<String>>,
    /// Whether this device is an in-browser simulator.
    /// Fixed at connect time (the `Device` variant never changes afterwards),
    /// so the UI can tell without borrowing the device, which the simulator's animation loop holds for most of every frame.
    pub is_simulated: bool,
}

impl DeviceEntry {
    /// Refreshes `config`/`config_error` from an already-borrowed `device`'s current state.
    /// Call this after any operation that may have changed the device's fixture configuration
    /// (reloading fixtures, uploading a new `/fixtures.json`, applying a fixture preset in the simulator),
    /// passing the same borrow used for that operation rather than acquiring a new one,
    /// since the device's own state and these signals are otherwise only ever synced once, when the device is first connected.
    /// The simulator's animation loop holds its own borrow for most of every frame,
    /// so a second, independent borrow attempt here would routinely (if briefly) fail.
    pub fn sync_config(&self, device: &Device) {
        self.config.set(device.config().cloned().map(Rc::new));
        self.config_error
            .set(device.config_error().map(str::to_string));
    }
}

/// Registry of connected devices, provided as a Leptos context value.
#[derive(Clone, Copy)]
pub struct DeviceRegistry {
    pub devices: LocalSignal<Vec<DeviceEntry>>,
    pub selection: RwSignal<Option<Selection>>,
    pub log: ActivityLog,
}

impl DeviceRegistry {
    pub fn new(log: ActivityLog) -> Self {
        Self {
            devices: LocalSignal::new_local(Vec::new()),
            selection: RwSignal::new(None),
            log,
        }
    }

    /// The entry for `id`, if it's still connected.
    pub fn get(&self, id: &str) -> Option<DeviceEntry> {
        self.devices
            .with(|devices| devices.iter().find(|entry| entry.id == id).cloned())
    }

    pub fn select(&self, selection: Selection) {
        self.selection.set(Some(selection));
    }

    pub fn is_ble_supported() -> bool {
        ble::is_supported()
    }

    pub fn is_serial_supported() -> bool {
        serial::is_supported()
    }

    /// Asks the user to pick a Bluetooth device advertising the emulated serial service,
    /// connects to it, and adds it to the registry.
    pub async fn connect_ble(&self) -> Result<(), String> {
        let service_uuid = bled_core::ble::SERIAL_SERVICE_UUID.to_string();
        let rx_uuid = bled_core::ble::SERIAL_RX_UUID.to_string();
        let tx_uuid = bled_core::ble::SERIAL_TX_UUID.to_string();

        self.log.info("Requesting Bluetooth device…");
        let js_device = ble::request_device(&service_uuid)
            .await
            .inspect_err(|error| {
                self.log
                    .error(format!("Bluetooth connection failed: {error}"));
            })?;
        let id = js_device.id();
        if self.contains(&id) {
            self.log.info("That device is already connected.");
            return Ok(());
        }

        let mut connection =
            ble::BleConnection::connect(&js_device, &service_uuid, &rx_uuid, &tx_uuid)
                .await
                .inspect_err(|error| {
                    self.log
                        .error(format!("Bluetooth connection failed: {error}"));
                })?;
        connection.on_disconnected({
            let registry = *self;
            let disconnect_id = id.clone();
            move || registry.handle_transport_disconnect(&disconnect_id, "Bluetooth")
        });
        self.log.success("Connected over Bluetooth.");
        self.add_device(id, Device::from_ble(js_device.id(), connection))
            .await;
        Ok(())
    }

    /// Asks the user to pick a serial port matching BLED's USB vendor/product ID,
    /// connects to it, and adds it to the registry.
    pub async fn connect_serial(&self) -> Result<(), String> {
        self.log.info("Requesting USB serial port…");
        let port = serial::request_port(bled_core::usb::USB_VID, bled_core::usb::USB_PID)
            .await
            .inspect_err(|error| {
                self.log
                    .error(format!("USB serial connection failed: {error}"));
            })?;
        let id = format!("serial-{}", NEXT_SERIAL_ID.fetch_add(1, Ordering::Relaxed));
        let mut connection = serial::SerialConnection::open(port)
            .await
            .inspect_err(|error| {
                self.log
                    .error(format!("USB serial connection failed: {error}"));
            })?;
        connection.on_disconnect({
            let registry = *self;
            let disconnect_id = id.clone();
            move || registry.handle_transport_disconnect(&disconnect_id, "USB serial")
        });
        self.log.success("Connected over USB serial.");
        self.add_device(id.clone(), Device::from_serial(id, connection))
            .await;
        Ok(())
    }

    /// Adds a brand-new in-browser simulated device to the registry; no hardware or connection required.
    /// Loads the bundled effects (if built) and starts the default demo playlist automatically,
    /// mirroring a real device's boot behaviour.
    pub async fn connect_simulator(&self) -> Result<(), String> {
        let number = NEXT_SIMULATOR_ID.fetch_add(1, Ordering::Relaxed);
        let id = format!("simulator-{number}");
        let name = format!("bled-sim-{number}");
        let mut simulator = SimulatedDevice::new(id.clone(), name.clone());

        match simulator.load_bundled_effects().await {
            Ok(0) | Err(_) => {}
            Ok(count) => self.log.info(format!(
                "Loaded {count} bundled effect file(s) into the simulator."
            )),
        }
        simulator.load_config(false).await;
        let _ = simulator.set_active_playlist(Some("/playlist.json")).await;

        self.log.success(format!("Started simulator \"{name}\"."));
        self.add_device(id, Device::from_simulated(simulator)).await;
        Ok(())
    }

    fn contains(&self, id: &str) -> bool {
        self.devices
            .with_untracked(|devices| devices.iter().any(|entry| entry.id == id))
    }

    async fn add_device(&self, id: String, mut device: Device) {
        self.log.info("Reading active fixtures from device…");
        device.load_config(false).await;
        let name = device
            .name()
            .map(str::to_string)
            .unwrap_or_else(|| id.clone());
        let config = device.config().cloned().map(Rc::new);
        let config_error = device.config_error().map(str::to_string);

        match (&config, &config_error) {
            (Some(config), _) => self.log.success(format!(
                "Loaded {} fixture(s) for \"{name}\".",
                config.fixtures().as_slice().len()
            )),
            (None, Some(error)) => {
                self.log
                    .error(format!("Could not read active fixtures: {error}"));
            }
            (None, None) => {}
        }

        let is_simulated = device.as_simulated().is_some();
        let entry = DeviceEntry {
            id,
            device: LocalSignal::new_local(Rc::new(RefCell::new(device))),
            name: LocalSignal::new_local(name),
            config: LocalSignal::new_local(config),
            config_error: LocalSignal::new_local(config_error),
            is_simulated,
        };
        self.devices.update(|devices| devices.push(entry.clone()));
        self.select(Selection::Device {
            device_id: entry.id,
        });
    }

    /// Disconnects and removes a device from the registry.
    pub fn disconnect(&self, id: &str) {
        let Some(entry) = self.remove_entry(id) else {
            return;
        };
        let log = self.log;
        leptos::task::spawn_local(async move {
            // In-flight panel operations hold their own borrow of this device across their awaits,
            // so wait for them to finish instead of panicking on a conflicted borrow;
            // every device operation is bounded by an RPC timeout, so the borrow always becomes available eventually.
            let device_rc = entry.device.get_untracked();
            loop {
                match device_rc.try_borrow() {
                    Ok(device) => {
                        device.disconnect().await;
                        break;
                    }
                    Err(_) => sleep(Duration::from_millis(50)).await,
                }
            }
            log.info("Device disconnected.");
        });
    }

    /// Handles a transport reporting that its device disconnected on its own
    /// (e.g. a Bluetooth device moving out of range, or a USB cable being unplugged).
    /// Intentional disconnects remove the entry before the transport's disconnect event can fire,
    /// so anything reaching this path is a genuine surprise:
    /// drop the device and let any in-flight operations on it time out and surface their errors.
    fn handle_transport_disconnect(&self, id: &str, transport: &str) {
        if self.remove_entry(id).is_some() {
            self.log
                .error(format!("{transport} device disconnected unexpectedly."));
        }
    }

    /// Removes a device from the registry (and clears the selection if it pointed at that device),
    /// returning the removed entry, if there was one.
    fn remove_entry(&self, id: &str) -> Option<DeviceEntry> {
        let removed = self.devices.try_update(|devices| {
            devices
                .iter()
                .position(|entry| entry.id == id)
                .map(|index| devices.remove(index))
        });
        let entry = removed.flatten()?;
        if self
            .selection
            .with_untracked(|s| s.as_ref().is_some_and(|s| s.device_id() == id))
        {
            self.selection.set(None);
        }
        Some(entry)
    }
}
