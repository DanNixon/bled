//! A connected device: either a real device reachable over RPC, or an in-browser simulator,
//! unified behind one API returning `String` errors.

use super::{
    config::{DeviceConfig, decode_fixtures},
    rpc::{DeviceRpc, RpcError, read_in_chunks},
    transport::{
        ble::{BleConnection, BleFrameSink},
        rpc::FrameSink,
        serial::{SerialConnection, SerialFrameSink},
    },
};
use crate::simulator::device::SimulatedDevice;
use bled_core::{
    PathString, RGB8,
    api::{ActivePlaylistInfo, DeviceInfo, DirEntry, DirEntryType, EffectStatus},
    effect::{EffectManifest, EffectPlaylist, EffectPlaylistEntry},
    power_management::BatteryStatusResponse,
};
use std::{future::Future, ops::Range, pin::Pin};

/// Erases which transport a device is connected over,
/// so [`DeviceRpc`] can be used uniformly regardless of how the device was connected.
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

/// One device reachable over either Web Bluetooth or Web Serial.
pub struct RpcDevice {
    id: String,
    name: Option<String>,
    connection: Connection,
    rpc: DeviceRpc<AnyFrameSink>,
    config: Option<DeviceConfig>,
    config_error: Option<String>,
}

impl RpcDevice {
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

    /// Why the fixture configuration could not be loaded,
    /// if [`Self::config`] is `None` because loading failed (as opposed to having never been attempted).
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

    pub async fn read_battery_status(&mut self) -> Result<BatteryStatusResponse, RpcError> {
        self.rpc.read_battery_status().await
    }

    pub async fn reboot(&mut self) -> Result<(), RpcError> {
        self.rpc.reboot().await
    }

    /// Loads the active fixture configuration, reloading it from the SD card on the device first if `reload_on_device` is set.
    /// Reads the device's name first if it isn't already known.
    /// Always replaces any previously loaded configuration or error.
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

    /// Reads a whole file from the device's SD card.
    pub async fn read_file(&mut self, path: &str) -> Result<Vec<u8>, RpcError> {
        let size = self.rpc.file_stat(path).await?;
        let rpc = &mut self.rpc;
        read_in_chunks(size, async move |offset, length| {
            rpc.file_read(path, offset, length).await
        })
        .await
    }

    /// Writes a whole file to the device's SD card, creating or overwriting it.
    pub async fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), RpcError> {
        let size = u32::try_from(data.len())
            .map_err(|_| RpcError::InvalidArgument("file is too large for the device API"))?;
        self.rpc.file_create(path, size).await?;

        for offset in (0..data.len()).step_by(bled_core::api::MAX_CHUNK_SIZE) {
            let end = (offset + bled_core::api::MAX_CHUNK_SIZE).min(data.len());
            self.rpc
                .file_write(path, offset as u32, &data[offset..end])
                .await?;
        }
        Ok(())
    }

    pub async fn delete_file(&mut self, path: &str) -> Result<(), RpcError> {
        self.rpc.file_delete(path).await
    }

    /// Lists the entries of a directory on the device's SD card.
    pub async fn list_directory(&mut self, path: &str) -> Result<Vec<DirEntry>, RpcError> {
        let mut entries = Vec::new();
        let mut index = 0u32;
        while let Some(entry) = self.rpc.read_dir_entry(path, index).await? {
            entries.push(entry);
            index += 1;
        }
        Ok(entries)
    }

    /// Recursively deletes a directory and everything in it.
    pub fn delete_directory<'a>(
        &'a mut self,
        path: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<(), RpcError>> + 'a>> {
        Box::pin(async move {
            let entries = self.list_directory(path).await?;
            let dir = path.trim_end_matches('/');
            for entry in entries {
                let child_path = format!("{dir}/{}", entry.name().as_str().trim_start_matches('/'));
                match entry.kind() {
                    DirEntryType::Directory => self.delete_directory(&child_path).await?,
                    DirEntryType::File { .. } => self.rpc.file_delete(&child_path).await?,
                }
            }
            self.rpc.file_delete(path).await
        })
    }

    pub async fn get_active_effect(&mut self) -> Result<Option<PathString>, RpcError> {
        self.rpc.get_active_effect().await
    }

    /// Loads an effect or preset, or unloads the active effect if `path` is `None`.
    pub async fn set_active_effect(&mut self, path: Option<&str>) -> Result<(), RpcError> {
        self.rpc.set_active_effect(path).await
    }

    pub async fn get_effect_status(&mut self) -> Result<EffectStatus, RpcError> {
        self.rpc.get_effect_status().await
    }

    pub async fn read_effect_manifest(&mut self) -> Result<EffectManifest, String> {
        let size = self
            .rpc
            .effect_manifest_stat()
            .await
            .map_err(|error| error.to_string())?;
        let rpc = &mut self.rpc;
        let bytes = read_in_chunks(size, async move |offset, length| {
            rpc.effect_manifest_read(offset, length).await
        })
        .await
        .map_err(|error| error.to_string())?;

        bled_core::io::decode_postcard(&bytes)
            .map_err(|error| format!("failed to decode effect manifest: {error}"))
    }

    pub async fn read_effect_command(&mut self) -> Result<Vec<u8>, RpcError> {
        self.rpc.effect_command_read().await
    }

    pub async fn write_effect_command(&mut self, data: &[u8]) -> Result<(), RpcError> {
        self.rpc.effect_command_write(data).await
    }

    pub async fn read_effect_parameters(&mut self) -> Result<Vec<u8>, RpcError> {
        self.rpc.effect_parameter_read().await
    }

    pub async fn write_effect_parameters(&mut self, data: &[u8]) -> Result<(), RpcError> {
        self.rpc.effect_parameter_write(data).await
    }

    pub async fn get_active_playlist(&mut self) -> Result<Option<ActivePlaylistInfo>, RpcError> {
        self.rpc.get_active_playlist().await
    }

    /// Loads a playlist, or unloads the active playlist if `path` is `None`.
    pub async fn set_active_playlist(&mut self, path: Option<&str>) -> Result<(), RpcError> {
        self.rpc.set_active_playlist(path).await
    }

    pub async fn read_playlist(&mut self) -> Result<EffectPlaylist, String> {
        let size = self
            .rpc
            .playlist_stat()
            .await
            .map_err(|error| error.to_string())?;
        let rpc = &mut self.rpc;
        let bytes = read_in_chunks(size, async move |offset, length| {
            rpc.playlist_read(offset, length).await
        })
        .await
        .map_err(|error| error.to_string())?;

        bled_core::io::decode_postcard(&bytes)
            .map_err(|error| format!("failed to decode playlist: {error}"))
    }

    pub async fn commit(&mut self) -> Result<(), RpcError> {
        self.rpc.commit().await
    }

    /// Sets `count` pixels to `colour` starting at span-local pixel index `start`, then commits.
    pub async fn set_span_pixels(
        &mut self,
        fixture_index: usize,
        span_index: usize,
        start: u32,
        count: u32,
        colour: RGB8,
    ) -> Result<(), RpcError> {
        let range = self
            .config
            .as_ref()
            .and_then(|config| {
                config.span_pixel_byte_range(fixture_index, span_index, start, count)
            })
            .ok_or(RpcError::InvalidArgument("unknown fixture or span"))?;
        self.write_pixel_range(range, colour).await?;
        self.commit().await?;
        Ok(())
    }

    /// Sets `count` pixels to `colour` starting at fixture-local pixel index `start` (the fixture's spans concatenated in definition order),
    /// then commits.
    pub async fn set_fixture_pixels(
        &mut self,
        fixture_index: usize,
        start: u32,
        count: u32,
        colour: RGB8,
    ) -> Result<(), RpcError> {
        let ranges = self
            .config
            .as_ref()
            .map(|config| config.fixture_pixel_byte_ranges(fixture_index, start, count))
            .unwrap_or_default();
        for range in ranges {
            self.write_pixel_range(range, colour).await?;
        }
        self.commit().await?;
        Ok(())
    }

    /// Fills a byte range of the LED data buffer with repeated `colour` pixels.
    async fn write_pixel_range(
        &mut self,
        range: Range<usize>,
        colour: RGB8,
    ) -> Result<(), RpcError> {
        let offset = u32::try_from(range.start)
            .map_err(|_| RpcError::InvalidArgument("pixel offset is out of range"))?;
        let byte_len = range.end.saturating_sub(range.start);
        let pixel_data: Vec<u8> = [colour.r, colour.g, colour.b]
            .into_iter()
            .cycle()
            .take(byte_len)
            .collect();

        for chunk_offset in (0..pixel_data.len()).step_by(bled_core::api::MAX_CHUNK_SIZE) {
            let end = (chunk_offset + bled_core::api::MAX_CHUNK_SIZE).min(pixel_data.len());
            self.rpc
                .led_buffer_write(offset + chunk_offset as u32, &pixel_data[chunk_offset..end])
                .await?;
        }
        Ok(())
    }
}

/// One connected device: a real device reachable over RPC, or an in-browser simulator.
/// All public methods return `String` errors, so UI panels never need to branch on which kind of device they're talking to.
pub enum Device {
    Rpc(RpcDevice),
    Simulated(SimulatedDevice),
}

impl Device {
    pub fn from_ble(id: String, connection: BleConnection) -> Self {
        Self::Rpc(RpcDevice::from_ble(id, connection))
    }

    pub fn from_serial(id: String, connection: SerialConnection) -> Self {
        Self::Rpc(RpcDevice::from_serial(id, connection))
    }

    pub fn from_simulated(device: SimulatedDevice) -> Self {
        Self::Simulated(device)
    }

    /// Accesses simulator-only state and playback controls; `None` for real devices.
    pub fn as_simulated(&self) -> Option<&SimulatedDevice> {
        match self {
            Self::Rpc(_) => None,
            Self::Simulated(device) => Some(device),
        }
    }

    /// Accesses simulator-only state and playback controls; `None` for real devices.
    pub fn as_simulated_mut(&mut self) -> Option<&mut SimulatedDevice> {
        match self {
            Self::Rpc(_) => None,
            Self::Simulated(device) => Some(device),
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::Rpc(device) => device.id(),
            Self::Simulated(device) => device.id(),
        }
    }

    /// The device's configured name, once known from a device info read.
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Rpc(device) => device.name(),
            Self::Simulated(device) => device.name(),
        }
    }

    /// The most recently loaded fixture configuration, if any.
    pub fn config(&self) -> Option<&DeviceConfig> {
        match self {
            Self::Rpc(device) => device.config(),
            Self::Simulated(device) => device.config(),
        }
    }

    /// Why the fixture configuration could not be loaded,
    /// if [`Self::config`] is `None` because loading failed (as opposed to having never been attempted).
    pub fn config_error(&self) -> Option<&str> {
        match self {
            Self::Rpc(device) => device.config_error(),
            Self::Simulated(device) => device.config_error(),
        }
    }

    pub fn is_connected(&self) -> bool {
        match self {
            Self::Rpc(device) => device.is_connected(),
            Self::Simulated(_) => true,
        }
    }

    pub async fn disconnect(&self) {
        match self {
            Self::Rpc(device) => device.disconnect().await,
            Self::Simulated(_) => {}
        }
    }

    pub async fn read_device_info(&mut self) -> Result<DeviceInfo, String> {
        match self {
            Self::Rpc(device) => device
                .read_device_info()
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.read_device_info().await,
        }
    }

    pub async fn read_battery_status(&mut self) -> Result<BatteryStatusResponse, String> {
        match self {
            Self::Rpc(device) => device
                .read_battery_status()
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.read_battery_status().await,
        }
    }

    pub async fn reboot(&mut self) -> Result<(), String> {
        match self {
            Self::Rpc(device) => device.reboot().await.map_err(|error| error.to_string()),
            Self::Simulated(device) => device.reboot().await,
        }
    }

    /// Loads the active fixture configuration, reloading it from the SD card on the device first if `reload_on_device` is set.
    /// Always replaces any previously loaded configuration or error.
    pub async fn load_config(&mut self, reload_on_device: bool) {
        match self {
            Self::Rpc(device) => device.load_config(reload_on_device).await,
            Self::Simulated(device) => device.load_config(reload_on_device).await,
        }
    }

    /// Reads a whole file from the device's SD card.
    pub async fn read_file(&mut self, path: &str) -> Result<Vec<u8>, String> {
        match self {
            Self::Rpc(device) => device
                .read_file(path)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.read_file(path).await,
        }
    }

    /// Writes a whole file to the device's SD card, creating or overwriting it.
    pub async fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        match self {
            Self::Rpc(device) => device
                .write_file(path, data)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.write_file(path, data).await,
        }
    }

    pub async fn delete_file(&mut self, path: &str) -> Result<(), String> {
        match self {
            Self::Rpc(device) => device
                .delete_file(path)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.delete_file(path).await,
        }
    }

    /// Lists the entries of a directory on the device's SD card.
    pub async fn list_directory(&mut self, path: &str) -> Result<Vec<DirEntry>, String> {
        match self {
            Self::Rpc(device) => device
                .list_directory(path)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.list_directory(path).await,
        }
    }

    /// Recursively deletes a directory and everything in it.
    pub async fn delete_directory(&mut self, path: &str) -> Result<(), String> {
        match self {
            Self::Rpc(device) => device
                .delete_directory(path)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.delete_directory(path).await,
        }
    }

    pub async fn get_active_effect(&mut self) -> Result<Option<String>, String> {
        match self {
            Self::Rpc(device) => device
                .get_active_effect()
                .await
                .map(|path| path.map(|path| path.as_str().to_string()))
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.get_active_effect().await,
        }
    }

    /// Loads an effect or preset, or unloads the active effect if `path` is `None`.
    pub async fn set_active_effect(&mut self, path: Option<&str>) -> Result<(), String> {
        match self {
            Self::Rpc(device) => device
                .set_active_effect(path)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.set_active_effect(path).await,
        }
    }

    pub async fn get_effect_status(&mut self) -> Result<EffectStatus, String> {
        match self {
            Self::Rpc(device) => device
                .get_effect_status()
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.get_effect_status().await,
        }
    }

    pub async fn read_effect_manifest(&mut self) -> Result<EffectManifest, String> {
        match self {
            Self::Rpc(device) => device.read_effect_manifest().await,
            Self::Simulated(device) => device.read_effect_manifest().await,
        }
    }

    pub async fn read_effect_command(&mut self) -> Result<Vec<u8>, String> {
        match self {
            Self::Rpc(device) => device
                .read_effect_command()
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.read_effect_command().await,
        }
    }

    pub async fn write_effect_command(&mut self, data: &[u8]) -> Result<(), String> {
        match self {
            Self::Rpc(device) => device
                .write_effect_command(data)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.write_effect_command(data).await,
        }
    }

    pub async fn read_effect_parameters(&mut self) -> Result<Vec<u8>, String> {
        match self {
            Self::Rpc(device) => device
                .read_effect_parameters()
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.read_effect_parameters().await,
        }
    }

    pub async fn write_effect_parameters(&mut self, data: &[u8]) -> Result<(), String> {
        match self {
            Self::Rpc(device) => device
                .write_effect_parameters(data)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.write_effect_parameters(data).await,
        }
    }

    pub async fn get_active_playlist(&mut self) -> Result<Option<ActivePlaylistInfo>, String> {
        match self {
            Self::Rpc(device) => device
                .get_active_playlist()
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.get_active_playlist().await,
        }
    }

    /// Loads a playlist, or unloads the active playlist if `path` is `None`.
    pub async fn set_active_playlist(&mut self, path: Option<&str>) -> Result<(), String> {
        match self {
            Self::Rpc(device) => device
                .set_active_playlist(path)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => device.set_active_playlist(path).await,
        }
    }

    pub async fn read_playlist(&mut self) -> Result<Vec<EffectPlaylistEntry>, String> {
        match self {
            Self::Rpc(device) => device
                .read_playlist()
                .await
                .map(|playlist| playlist.as_slice().to_vec()),
            Self::Simulated(device) => device.read_playlist().await,
        }
    }

    /// Sets `count` pixels to `colour` starting at span-local pixel index `start`, then commits.
    pub async fn set_span_pixels(
        &mut self,
        fixture_index: usize,
        span_index: usize,
        start: u32,
        count: u32,
        colour: RGB8,
    ) -> Result<(), String> {
        match self {
            Self::Rpc(device) => device
                .set_span_pixels(fixture_index, span_index, start, count, colour)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => {
                device
                    .set_span_pixels(fixture_index, span_index, start, count, colour)
                    .await
            }
        }
    }

    /// Sets `count` pixels to `colour` starting at fixture-local pixel index `start` (the fixture's spans concatenated in definition order),
    /// then commits.
    pub async fn set_fixture_pixels(
        &mut self,
        fixture_index: usize,
        start: u32,
        count: u32,
        colour: RGB8,
    ) -> Result<(), String> {
        match self {
            Self::Rpc(device) => device
                .set_fixture_pixels(fixture_index, start, count, colour)
                .await
                .map_err(|error| error.to_string()),
            Self::Simulated(device) => {
                device
                    .set_fixture_pixels(fixture_index, start, count, colour)
                    .await
            }
        }
    }
}
