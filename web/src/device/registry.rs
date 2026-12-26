//! Reactive registry of connected devices, for use as a Leptos context value.

use super::{
    config::DeviceConfig,
    handle::Device,
    transport::{ble, serial},
};
use leptos::prelude::*;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
};

/// Shorthand for a signal holding a value that isn't `Send`/`Sync`, as is universal here:
/// this is a single-threaded, browser-only app.
type LocalSignal<T> = RwSignal<T, LocalStorage>;

static NEXT_SERIAL_ID: AtomicU32 = AtomicU32::new(0);

/// One entry in the device list: a handle to the underlying [`Device`] plus reactive
/// signals mirroring the state the UI needs to render.
#[derive(Clone)]
pub struct DeviceEntry {
    pub id: String,
    pub device: LocalSignal<Rc<RefCell<Device>>>,
    pub name: LocalSignal<String>,
    pub config: LocalSignal<Option<Rc<DeviceConfig>>>,
    pub config_error: LocalSignal<Option<String>>,
}

/// Registry of connected devices, provided as a Leptos context value.
#[derive(Clone, Copy)]
pub struct DeviceRegistry {
    pub devices: LocalSignal<Vec<DeviceEntry>>,
}

impl Default for DeviceRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceRegistry {
    pub fn new() -> Self {
        Self {
            devices: LocalSignal::new_local(Vec::new()),
        }
    }

    pub fn is_ble_supported() -> bool {
        ble::is_supported()
    }

    pub fn is_serial_supported() -> bool {
        serial::is_supported()
    }

    /// Asks the user to pick a Bluetooth device advertising the emulated serial
    /// service, connects to it, and adds it to the registry.
    pub async fn connect_ble(&self) -> Result<(), String> {
        let service_uuid = bled_core::ble::SERIAL_SERVICE_UUID.to_string();
        let rx_uuid = bled_core::ble::SERIAL_RX_UUID.to_string();
        let tx_uuid = bled_core::ble::SERIAL_TX_UUID.to_string();

        let js_device = ble::request_device(&service_uuid).await?;
        let id = js_device.id();
        if self.contains(&id) {
            return Ok(());
        }

        let connection =
            ble::BleConnection::connect(&js_device, &service_uuid, &rx_uuid, &tx_uuid).await?;
        self.add_device(id, Device::from_ble(js_device.id(), connection))
            .await;
        Ok(())
    }

    /// Asks the user to pick a serial port matching BLED's USB vendor/product ID,
    /// connects to it, and adds it to the registry.
    pub async fn connect_serial(&self) -> Result<(), String> {
        let port = serial::request_port(bled_core::usb::USB_VID, bled_core::usb::USB_PID).await?;
        let connection = serial::SerialConnection::open(port).await?;
        let id = format!("serial-{}", NEXT_SERIAL_ID.fetch_add(1, Ordering::Relaxed));
        self.add_device(id.clone(), Device::from_serial(id, connection))
            .await;
        Ok(())
    }

    fn contains(&self, id: &str) -> bool {
        self.devices
            .with_untracked(|devices| devices.iter().any(|entry| entry.id == id))
    }

    async fn add_device(&self, id: String, mut device: Device) {
        device.load_config(false).await;
        let name = device
            .name()
            .map(str::to_string)
            .unwrap_or_else(|| id.clone());
        let config = device.config().cloned().map(Rc::new);
        let config_error = device.config_error().map(str::to_string);

        let entry = DeviceEntry {
            id,
            device: LocalSignal::new_local(Rc::new(RefCell::new(device))),
            name: LocalSignal::new_local(name),
            config: LocalSignal::new_local(config),
            config_error: LocalSignal::new_local(config_error),
        };
        self.devices.update(|devices| devices.push(entry));
    }

    /// Disconnects and removes a device from the registry.
    #[allow(clippy::await_holding_refcell_ref)]
    pub fn disconnect(&self, id: &str) {
        let removed = self.devices.try_update(|devices| {
            devices
                .iter()
                .position(|entry| entry.id == id)
                .map(|index| devices.remove(index))
        });
        if let Some(Some(entry)) = removed {
            leptos::task::spawn_local(async move {
                // Safe to hold across the await: this entry has just been removed from
                // the registry, so nothing else can reach (and borrow) this Device.
                entry.device.get_untracked().borrow().disconnect().await;
            });
        }
    }
}
