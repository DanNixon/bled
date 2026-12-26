//! A connected device: transport-agnostic RPC access plus cached configuration.

use super::{
    config::{DeviceConfig, decode_fixtures},
    rpc::{DeviceRpc, RpcError, read_in_chunks},
    transport::{
        ble::{BleConnection, BleFrameSink},
        rpc::FrameSink,
        serial::{SerialConnection, SerialFrameSink},
    },
};
use bled_core::api::DeviceInfo;

/// Erases which transport a device is connected over, so [`DeviceRpc`] can be used
/// uniformly regardless of how the device was connected.
#[derive(Clone)]
pub enum AnyFrameSink {
    Ble(BleFrameSink),
    Serial(SerialFrameSink),
}

impl FrameSink for AnyFrameSink {
    async fn send_frame(&self, frame: &[u8]) -> Result<(), String> {
        match self {
            Self::Ble(sink) => sink.send_frame(frame).await,
            Self::Serial(sink) => sink.send_frame(frame).await,
        }
    }
}

/// The transport-specific connection object, kept alive for the device's lifetime.
enum Connection {
    Ble(BleConnection),
    Serial(SerialConnection),
}

/// One connected BLED device, reachable over either Web Bluetooth or Web Serial.
pub struct Device {
    id: String,
    name: Option<String>,
    connection: Connection,
    rpc: DeviceRpc<AnyFrameSink>,
    config: Option<DeviceConfig>,
    config_error: Option<String>,
}

impl Device {
    pub fn from_ble(id: String, connection: BleConnection) -> Self {
        let rpc = DeviceRpc::new(connection.frames(), AnyFrameSink::Ble(connection.sink()));
        Self {
            id,
            name: None,
            connection: Connection::Ble(connection),
            rpc,
            config: None,
            config_error: None,
        }
    }

    pub fn from_serial(id: String, connection: SerialConnection) -> Self {
        let rpc = DeviceRpc::new(connection.frames(), AnyFrameSink::Serial(connection.sink()));
        Self {
            id,
            name: None,
            connection: Connection::Serial(connection),
            rpc,
            config: None,
            config_error: None,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// The device's configured name, once known from a device info read.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The most recently loaded fixture configuration, if any.
    pub fn config(&self) -> Option<&DeviceConfig> {
        self.config.as_ref()
    }

    /// Why the fixture configuration could not be loaded, if [`Self::config`] is `None`
    /// because loading failed (as opposed to having never been attempted).
    pub fn config_error(&self) -> Option<&str> {
        self.config_error.as_deref()
    }

    pub fn is_connected(&self) -> bool {
        match &self.connection {
            Connection::Ble(connection) => connection.is_connected(),
            Connection::Serial(_) => true,
        }
    }

    pub async fn disconnect(&self) {
        match &self.connection {
            Connection::Ble(connection) => connection.disconnect().await,
            Connection::Serial(connection) => connection.disconnect().await,
        }
    }

    pub async fn read_device_info(&mut self) -> Result<DeviceInfo, RpcError> {
        let info = self.rpc.read_device_info().await?;
        self.name = Some(info.name().to_string());
        Ok(info)
    }

    pub async fn reboot(&mut self) -> Result<(), RpcError> {
        self.rpc.reboot().await
    }

    /// Loads the active fixture configuration, reloading it from the SD card on the
    /// device first if `reload_on_device` is set. Reads the device's name first if it
    /// isn't already known. Always replaces any previously loaded configuration or error.
    pub async fn load_config(&mut self, reload_on_device: bool) {
        match self.try_load_config(reload_on_device).await {
            Ok(config) => {
                self.config = Some(config);
                self.config_error = None;
            }
            Err(error) => {
                self.config = None;
                self.config_error = Some(error);
            }
        }
    }

    async fn try_load_config(&mut self, reload_on_device: bool) -> Result<DeviceConfig, String> {
        if self.name.is_none() {
            self.read_device_info()
                .await
                .map_err(|error| error.to_string())?;
        }
        if reload_on_device {
            self.rpc
                .fixtures_reload()
                .await
                .map_err(|error| error.to_string())?;
        }

        let size = self
            .rpc
            .fixtures_stat()
            .await
            .map_err(|error| error.to_string())?;
        let rpc = &mut self.rpc;
        let bytes = read_in_chunks(size, async move |offset, length| {
            rpc.fixtures_read(offset, length).await
        })
        .await
        .map_err(|error| error.to_string())?;

        decode_fixtures(&bytes).map(DeviceConfig::new)
    }
}
