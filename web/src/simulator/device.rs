//! The simulated BLED device: virtual clock, playlist engine, LED buffer, and an in-memory filesystem,
//! implementing the same operations as a real device.

use super::{
    effect_host::{EffectInstance, SharedFiles},
    path, presets,
};
use crate::device::config::{
    CHANNEL_COUNT, DeviceConfig, decode_fixtures, validate_and_encode_fixtures,
};
use bled_core::{
    RGB8,
    api::{
        ActivePlaylistInfo, BootReason, DeviceInfo, DirEntry, DirEntryType, EffectFailure,
        EffectStatus, MAX_PATH_LEN,
    },
    effect::{EffectManifest, EffectPlaylist, EffectPlaylistEntry},
    power_management::BatteryStatusResponse,
};
use rand::RngCore;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

const LED_MEMORY: usize = 16 * 1024;
const DEFAULT_FRAME_INTERVAL_MS: f64 = 100.0;
const BYTES_PER_PIXEL: usize = 3;

/// A `rand::Rng` backed by `Math.random()`:
/// good enough for picking a random playlist entry, with no cryptographic or OS-entropy requirements.
struct JsRng;

impl RngCore for JsRng {
    fn next_u32(&mut self) -> u32 {
        (js_sys::Math::random() * f64::from(u32::MAX)) as u32
    }

    fn next_u64(&mut self) -> u64 {
        (u64::from(self.next_u32()) << 32) | u64::from(self.next_u32())
    }

    fn fill_bytes(&mut self, dest: &mut [u8]) {
        for chunk in dest.chunks_mut(4) {
            chunk.copy_from_slice(&self.next_u32().to_le_bytes()[..chunk.len()]);
        }
    }

    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rand::Error> {
        self.fill_bytes(dest);
        Ok(())
    }
}

fn now_ms() -> f64 {
    js_sys::Date::now()
}

struct ActivePlaylist {
    path: String,
    entries: Vec<EffectPlaylistEntry>,
    position: Option<usize>,
    entry_started_at_ms: f64,
}

/// An in-browser BLED device: no real hardware, but the same operations as a real one.
pub struct SimulatedDevice {
    id: String,
    name: String,
    files: SharedFiles,
    config: Option<DeviceConfig>,
    config_error: Option<String>,
    fixtures_postcard: Vec<u8>,
    led_buffer: Vec<u8>,
    led_buffer_size: usize,
    effect: Option<EffectInstance>,
    active_effect_path: String,
    active_playlist: Option<ActivePlaylist>,
    effect_failure: Option<EffectFailure>,
    last_effect_delay_ms: u64,
    next_effect_frame_ms: i64,
    frame_count: u64,
    running: bool,
    speed: f64,
    apply_brightness_limits: bool,
    virtual_time_ms: f64,
    last_wall_time_ms: f64,
    created_at_ms: f64,
}

impl SimulatedDevice {
    pub fn new(id: String, name: String) -> Self {
        let created_at_ms = now_ms();
        let mut device = Self {
            id,
            name: name.clone(),
            files: Rc::new(RefCell::new(BTreeMap::new())),
            config: None,
            config_error: None,
            fixtures_postcard: Vec::new(),
            led_buffer: vec![0u8; LED_MEMORY],
            led_buffer_size: 0,
            effect: None,
            active_effect_path: String::new(),
            active_playlist: None,
            effect_failure: None,
            last_effect_delay_ms: 0,
            next_effect_frame_ms: 0,
            frame_count: 0,
            running: true,
            speed: 1.0,
            apply_brightness_limits: true,
            virtual_time_ms: 0.0,
            last_wall_time_ms: created_at_ms,
            created_at_ms,
        };
        device.init_default_filesystem();
        device
    }

    fn init_default_filesystem(&mut self) {
        let mut files = self.files.borrow_mut();
        files.insert(
            "/device-name.txt".to_string(),
            format!("{}\n", self.name).into_bytes(),
        );
        files.insert("/ble-passkey.txt".to_string(), b"123456\n".to_vec());
        let combo = presets::find_preset("combo").expect("the combo preset is always present");
        files.insert(
            "/fixtures.json".to_string(),
            format!("{}\n", combo.fixtures_json).into_bytes(),
        );
        files.insert(
            "/playlist.json".to_string(),
            format!("{}\n", presets::DEFAULT_PLAYLIST_JSON).into_bytes(),
        );
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> Option<&str> {
        Some(&self.name)
    }

    pub fn config(&self) -> Option<&DeviceConfig> {
        self.config.as_ref()
    }

    pub fn config_error(&self) -> Option<&str> {
        self.config_error.as_deref()
    }

    // --- Device info & fixtures -------------------------------------------------

    pub async fn read_device_info(&mut self) -> Result<DeviceInfo, String> {
        let name: bled_core::DeviceName = core::str::FromStr::from_str(self.name.as_str())
            .map_err(|_| "invalid simulated device name".to_string())?;
        let git_revision = "simulator"
            .try_into()
            .map_err(|_| "invalid git revision".to_string())?;
        let uptime_ms = (now_ms() - self.created_at_ms).max(0.0) as u64;
        Ok(DeviceInfo::new(
            name,
            git_revision,
            // `BootReason` has no dedicated simulator variant; `Normal` is the closest fit.
            BootReason::Normal,
            uptime_ms,
            LED_MEMORY as u64,
            CHANNEL_COUNT as u8,
        ))
    }

    pub async fn reboot(&mut self) -> Result<(), String> {
        self.load_config(true).await;
        Ok(())
    }

    /// The simulator does not model a battery monitor.
    pub async fn read_battery_status(&mut self) -> Result<BatteryStatusResponse, String> {
        Ok(BatteryStatusResponse::NotSupported)
    }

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
        if reload_on_device || self.fixtures_postcard.is_empty() {
            self.reload_fixtures().await?;
        }
        decode_fixtures(&self.fixtures_postcard).map(DeviceConfig::new)
    }

    async fn reload_fixtures(&mut self) -> Result<(), String> {
        let raw = self
            .files
            .borrow()
            .get("/fixtures.json")
            .cloned()
            .ok_or("\"/fixtures.json\" not found on the simulated SD card")?;
        let postcard = validate_and_encode_fixtures(&raw)?;
        self.fixtures_postcard = postcard;

        let fixtures = decode_fixtures(&self.fixtures_postcard)?;
        let config = DeviceConfig::new(fixtures);
        self.led_buffer_size = config.total_buffer_len();
        self.led_buffer.fill(0);
        self.config = Some(config);

        // Reload the active effect against the updated fixtures, if any.
        if !self.active_effect_path.is_empty() {
            let path = self.active_effect_path.clone();
            if self.activate_effect_direct(&path).await.is_err() {
                // The activation already recorded the specific failure;
                // only default to a load failure if it somehow did not.
                self.effect_failure.get_or_insert(EffectFailure::Load);
                if self.active_playlist.is_some() {
                    self.handle_playlist_entry_failure().await;
                }
            }
        }
        Ok(())
    }

    pub async fn apply_fixture_preset(&mut self, key: &str) -> Result<(), String> {
        let preset =
            presets::find_preset(key).ok_or_else(|| format!("unknown fixture preset \"{key}\""))?;
        let json = format!("{}\n", preset.fixtures_json);
        self.write_file("/fixtures.json", json.as_bytes()).await?;
        self.load_config(true).await;
        if let Some(error) = &self.config_error {
            return Err(error.clone());
        }
        Ok(())
    }

    // --- Virtual SD card file operations -----------------------------------------

    pub async fn read_file(&mut self, remote_path: &str) -> Result<Vec<u8>, String> {
        let normalized = path::normalize(remote_path);
        self.files
            .borrow()
            .get(&normalized)
            .cloned()
            .ok_or_else(|| format!("file not found: \"{normalized}\""))
    }

    pub async fn write_file(&mut self, remote_path: &str, data: &[u8]) -> Result<(), String> {
        let normalized = path::normalize(remote_path);
        if normalized == "/" || normalized.ends_with('/') {
            return Err(format!("invalid file path: \"{remote_path}\""));
        }
        // The firmware's file API carries paths as `PathString`s capped at `MAX_PATH_LEN`;
        // mirror that limit here so a crafted upload (e.g. a ZIP with over-long entry names)
        // is rejected at write time instead of poisoning the virtual filesystem for later listing.
        if normalized.len() > MAX_PATH_LEN {
            return Err(format!(
                "path exceeds the {MAX_PATH_LEN}-byte limit: \"{remote_path}\""
            ));
        }
        self.files.borrow_mut().insert(normalized, data.to_vec());
        Ok(())
    }

    pub async fn delete_file(&mut self, remote_path: &str) -> Result<(), String> {
        let normalized = path::normalize(remote_path);
        self.files
            .borrow_mut()
            .remove(&normalized)
            .map(|_| ())
            .ok_or_else(|| format!("file not found: \"{normalized}\""))
    }

    pub async fn delete_directory(&mut self, remote_path: &str) -> Result<(), String> {
        let normalized = path::normalize(remote_path);
        let prefix = if normalized == "/" {
            "/".to_string()
        } else {
            format!("{normalized}/")
        };
        let mut files = self.files.borrow_mut();
        let to_remove: Vec<String> = files
            .keys()
            .filter(|key| **key == normalized || key.starts_with(&prefix))
            .cloned()
            .collect();
        if to_remove.is_empty() {
            return Err(format!("directory not found: \"{normalized}\""));
        }
        for key in to_remove {
            files.remove(&key);
        }
        Ok(())
    }

    /// All file paths currently on the simulated SD card, for building quick-select dropdowns in the simulator UI.
    pub fn file_paths(&self) -> Vec<String> {
        self.files.borrow().keys().cloned().collect()
    }

    /// Downloads the pre-built effects bundle (if one was built alongside this page) into the simulated SD card under `/effects/`.
    /// See [`super::bundled_effects`].
    pub async fn load_bundled_effects(&mut self) -> Result<usize, String> {
        super::bundled_effects::preload(&self.files).await
    }

    pub async fn list_directory(&mut self, remote_path: &str) -> Result<Vec<DirEntry>, String> {
        let dir = path::normalize(remote_path);
        let prefix = if dir == "/" {
            "/".to_string()
        } else {
            format!("{dir}/")
        };
        let mut entries: BTreeMap<String, DirEntry> = BTreeMap::new();

        for (file_path, bytes) in self.files.borrow().iter() {
            let Some(remainder) = file_path.strip_prefix(&prefix) else {
                continue;
            };
            if remainder.is_empty() {
                continue;
            }
            match remainder.find('/') {
                None => {
                    let name = remainder
                        .try_into()
                        .map_err(|_| "entry name too long".to_string())?;
                    entries.insert(
                        remainder.to_string(),
                        DirEntry::new(
                            name,
                            DirEntryType::File {
                                size: bytes.len() as u64,
                            },
                        ),
                    );
                }
                Some(slash) => {
                    let dir_name = &remainder[..slash];
                    let name = dir_name
                        .try_into()
                        .map_err(|_| "entry name too long".to_string())?;
                    entries
                        .entry(dir_name.to_string())
                        .or_insert_with(|| DirEntry::new(name, DirEntryType::Directory));
                }
            }
        }

        Ok(entries.into_values().collect())
    }

    // --- Effects ------------------------------------------------------------------

    pub async fn get_active_effect(&mut self) -> Result<Option<String>, String> {
        Ok((!self.active_effect_path.is_empty()).then(|| self.active_effect_path.clone()))
    }

    pub async fn get_effect_status(&mut self) -> Result<EffectStatus, String> {
        let mut status = EffectStatus::default();
        status.set_running(self.effect.is_some());
        if let Some(failure) = self.effect_failure {
            status.set_failure(failure);
        }
        status.set_last_delay_ms(self.last_effect_delay_ms);
        Ok(status)
    }

    pub async fn set_active_effect(&mut self, effect_path: Option<&str>) -> Result<(), String> {
        self.active_playlist = None;
        match effect_path {
            Some(target) => self.activate_effect_direct(target).await,
            None => self.activate_effect_direct("").await,
        }
    }

    async fn activate_effect_direct(&mut self, target: &str) -> Result<(), String> {
        self.effect = None;
        self.active_effect_path = String::new();

        let trimmed = target.trim();
        if trimmed.is_empty() {
            return Ok(());
        }

        self.effect_failure = None;
        self.last_effect_delay_ms = 0;
        let normalized = path::normalize(trimmed);
        let lower = normalized.to_lowercase();

        let instance = if lower.ends_with(".wasm") {
            self.load_effect_wasm(&normalized).await
        } else if lower.ends_with(".json") {
            self.load_effect_preset(&normalized).await
        } else {
            Err(format!(
                "unsupported effect file extension for \"{normalized}\" (expected .wasm or .json)"
            ))
        };

        let mut instance = match instance {
            Ok(instance) => instance,
            Err(error) => {
                self.effect_failure = Some(EffectFailure::Load);
                return Err(error);
            }
        };

        self.active_effect_path = normalized;
        self.next_effect_frame_ms = 0;
        // Render an initial frame immediately so the display updates without waiting for the next tick.
        // A failure unloads the effect and propagates,
        // so callers (e.g. playlist loading) skip the entry just as they do for load failures.
        let time_ms = self.virtual_time_ms as i32;
        self.render_effect_at(&mut instance, time_ms, true)?;
        self.effect = Some(instance);
        Ok(())
    }

    async fn load_effect_wasm(&self, module_path: &str) -> Result<EffectInstance, String> {
        let bytes = self
            .files
            .borrow()
            .get(module_path)
            .cloned()
            .ok_or_else(|| format!("effect WASM module \"{module_path}\" not found"))?;
        EffectInstance::load(&bytes, self.fixtures_postcard.clone(), self.files.clone()).await
    }

    async fn load_effect_preset(&mut self, preset_path: &str) -> Result<EffectInstance, String> {
        let bytes = self
            .files
            .borrow()
            .get(preset_path)
            .cloned()
            .ok_or_else(|| format!("effect preset \"{preset_path}\" not found"))?;
        let preset = crate::device::preset::decode_effect_preset(&bytes)?;
        let module_path = path::resolve_relative(preset_path, preset.module().as_str());
        let mut instance = self.load_effect_wasm(&module_path).await?;
        if !preset.command().is_empty() {
            let _ = instance.write_command_data(preset.command());
        }
        if !preset.parameters().is_empty() {
            let _ = instance.write_parameter_data(preset.parameters());
        }
        Ok(instance)
    }

    pub async fn read_effect_manifest(&mut self) -> Result<EffectManifest, String> {
        let effect = self.effect.as_ref().ok_or("no active effect loaded")?;
        bled_core::io::decode_postcard(effect.manifest_bytes())
            .map_err(|error| format!("failed to decode effect manifest: {error}"))
    }

    pub async fn read_effect_command(&mut self) -> Result<Vec<u8>, String> {
        self.effect
            .as_mut()
            .ok_or("no active effect loaded".to_string())?
            .read_command_data()
    }

    pub async fn write_effect_command(&mut self, data: &[u8]) -> Result<(), String> {
        self.effect
            .as_mut()
            .ok_or("no active effect loaded".to_string())?
            .write_command_data(data)?;
        self.next_effect_frame_ms = 0;
        Ok(())
    }

    pub async fn read_effect_parameters(&mut self) -> Result<Vec<u8>, String> {
        self.effect
            .as_mut()
            .ok_or("no active effect loaded".to_string())?
            .read_parameter_data()
    }

    pub async fn write_effect_parameters(&mut self, data: &[u8]) -> Result<(), String> {
        self.effect
            .as_mut()
            .ok_or("no active effect loaded".to_string())?
            .write_parameter_data(data)?;
        self.next_effect_frame_ms = 0;
        Ok(())
    }

    // --- Playlists ------------------------------------------------------------------

    pub async fn get_active_playlist(&mut self) -> Result<Option<ActivePlaylistInfo>, String> {
        Ok(self.active_playlist.as_ref().map(|playlist| {
            ActivePlaylistInfo::new(
                playlist.path.as_str().try_into().unwrap_or_default(),
                playlist.position.map(|p| p as u8),
            )
        }))
    }

    pub async fn set_active_playlist(&mut self, playlist_path: Option<&str>) -> Result<(), String> {
        let Some(playlist_path) = playlist_path.map(str::trim).filter(|p| !p.is_empty()) else {
            self.active_playlist = None;
            self.activate_effect_direct("").await?;
            return Ok(());
        };

        let normalized = path::normalize(playlist_path);
        let raw = self
            .files
            .borrow()
            .get(&normalized)
            .cloned()
            .ok_or_else(|| format!("playlist file \"{normalized}\" not found"))?;
        let decoded: EffectPlaylist = bled_core::io::decode_postcard(&raw)
            .or_else(|_| bled_core::io::decode_json(&raw))
            .map_err(|error| format!("failed to decode playlist: {error}"))?;
        let entries: Vec<EffectPlaylistEntry> = decoded.as_slice().to_vec();

        self.active_playlist = Some(ActivePlaylist {
            path: normalized,
            entries,
            position: None,
            entry_started_at_ms: self.virtual_time_ms,
        });
        self.activate_effect_direct("").await?;
        if self
            .active_playlist
            .as_ref()
            .is_some_and(|p| !p.entries.is_empty())
        {
            self.load_playlist_entry_at(0).await;
        }
        Ok(())
    }

    pub async fn read_playlist(&mut self) -> Result<Vec<EffectPlaylistEntry>, String> {
        self.active_playlist
            .as_ref()
            .map(|playlist| playlist.entries.clone())
            .ok_or_else(|| "no active playlist loaded".to_string())
    }

    pub async fn skip_playlist_entry(&mut self, offset: i32) {
        let Some(playlist) = &self.active_playlist else {
            return;
        };
        if playlist.entries.is_empty() {
            return;
        }
        let len = playlist.entries.len() as i32;
        let current = playlist.position.unwrap_or(0) as i32;
        let next = (((current + offset) % len) + len) % len;
        self.load_playlist_entry_at(next as usize).await;
    }

    async fn load_playlist_entry_at(&mut self, target_index: usize) {
        let mut index = target_index;
        loop {
            let Some(playlist) = &self.active_playlist else {
                return;
            };
            if playlist.entries.is_empty() {
                return;
            }
            let len = playlist.entries.len();
            let bounded = index % len;
            let entry = playlist.entries[bounded].clone();
            let playlist_path = playlist.path.clone();

            let resolved = path::resolve_relative(&playlist_path, entry.path().as_str());
            match self.activate_effect_direct(&resolved).await {
                Ok(()) => {
                    if let Some(playlist) = &mut self.active_playlist {
                        playlist.position = Some(bounded);
                        playlist.entry_started_at_ms = self.virtual_time_ms;
                    }
                    return;
                }
                Err(_) => match self.remove_failed_playlist_entry(bounded) {
                    Some(next_index) => index = next_index,
                    None => {
                        let _ = self.activate_effect_direct("").await;
                        return;
                    }
                },
            }
        }
    }

    fn remove_failed_playlist_entry(&mut self, index: usize) -> Option<usize> {
        let playlist = self.active_playlist.as_mut()?;
        if index >= playlist.entries.len() {
            return None;
        }
        let removed = playlist.entries.remove(index);
        let remaining = playlist.entries.len();
        if remaining == 0 {
            self.active_playlist = None;
            return None;
        }
        let mut rng = JsRng;
        removed
            .after()
            .resolve_index_after_removal(index, remaining, &mut rng)
    }

    async fn handle_playlist_entry_failure(&mut self) {
        let Some(index) = self.active_playlist.as_ref().and_then(|p| p.position) else {
            return;
        };
        match self.remove_failed_playlist_entry(index) {
            Some(next_index) => self.load_playlist_entry_at(next_index).await,
            None => {
                let _ = self.activate_effect_direct("").await;
            }
        }
    }

    async fn advance_playlist(&mut self) {
        let Some(playlist) = &self.active_playlist else {
            return;
        };
        let Some(position) = playlist.position else {
            return;
        };
        if playlist.entries.is_empty() {
            return;
        }
        let entry = playlist.entries[position].clone();
        let len = playlist.entries.len();
        let mut rng = JsRng;
        let Some(next_index) = entry.after().resolve_index(position, len, &mut rng) else {
            return;
        };
        self.load_playlist_entry_at(next_index).await;
    }

    // --- Simulation playback controls ----------------------------------------------

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn set_running(&mut self, running: bool) {
        if self.running == running {
            return;
        }
        self.running = running;
        self.last_wall_time_ms = now_ms();
    }

    pub fn toggle_running(&mut self) {
        self.set_running(!self.running);
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f64) {
        if speed.is_finite() && speed > 0.0 {
            self.speed = speed;
        }
    }

    pub fn apply_brightness_limits(&self) -> bool {
        self.apply_brightness_limits
    }

    pub fn set_apply_brightness_limits(&mut self, enabled: bool) {
        self.apply_brightness_limits = enabled;
    }

    pub fn virtual_time_ms(&self) -> u64 {
        self.virtual_time_ms.max(0.0) as u64
    }

    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    pub fn led_buffer(&self) -> &[u8] {
        &self.led_buffer[..self.led_buffer_size]
    }

    pub fn active_effect_path(&self) -> &str {
        &self.active_effect_path
    }

    pub async fn step_frame(&mut self) {
        self.set_running(false);
        if self.effect.is_some() {
            let desired = {
                let effect = self.effect.as_mut().expect("checked above");
                effect.next_frame_time().ok()
            };
            let target = match desired {
                Some(desired) if f64::from(desired) > self.virtual_time_ms => f64::from(desired),
                _ => self.virtual_time_ms + 16.0,
            };
            self.virtual_time_ms = target;
            self.render_current_effect_at(self.virtual_time_ms as i32, true);
            if self.effect.is_none() && self.active_playlist.is_some() {
                self.handle_playlist_entry_failure().await;
            }
        } else {
            self.virtual_time_ms += DEFAULT_FRAME_INTERVAL_MS;
        }
    }

    pub async fn reset_simulation(&mut self) {
        self.virtual_time_ms = 0.0;
        self.next_effect_frame_ms = 0;
        self.last_wall_time_ms = now_ms();
        self.frame_count = 0;
        self.led_buffer.fill(0);

        if let Some(path) = self.active_playlist.as_ref().map(|p| p.path.clone()) {
            let _ = self.set_active_playlist(Some(&path)).await;
        } else if !self.active_effect_path.is_empty() {
            let path = self.active_effect_path.clone();
            let _ = self.activate_effect_direct(&path).await;
        }
    }

    /// Advances the virtual clock from a `requestAnimationFrame` callback,
    /// driven by real wall-clock time (`now_ms`, e.g. from `performance.now()`).
    pub async fn tick(&mut self, wall_now_ms: f64) {
        if !self.running {
            self.last_wall_time_ms = wall_now_ms;
            return;
        }
        let dt = (wall_now_ms - self.last_wall_time_ms).max(0.0);
        self.last_wall_time_ms = wall_now_ms;
        self.virtual_time_ms += dt * self.speed;
        let now = self.virtual_time_ms as i32;

        if let Some(playlist) = &self.active_playlist
            && let Some(position) = playlist.position
            && let Some(duration) = playlist.entries[position].duration()
        {
            let elapsed = self.virtual_time_ms - playlist.entry_started_at_ms;
            if elapsed >= duration.as_millis() as f64 {
                self.advance_playlist().await;
                return;
            }
        }

        if self.effect.is_some() && i64::from(now) >= self.next_effect_frame_ms {
            self.render_current_effect_at(now, false);
            if self.effect.is_none() && self.active_playlist.is_some() {
                self.handle_playlist_entry_failure().await;
            }
        }
    }

    fn render_current_effect_at(&mut self, time_ms: i32, force: bool) {
        let Some(mut effect) = self.effect.take() else {
            return;
        };
        // Only keep the effect if the render succeeded:
        // a failed one is dropped, leaving `self.effect` as None so tick/step_frame can advance an active playlist past the broken entry
        // instead of retrying it every frame.
        if self.render_effect_at(&mut effect, time_ms, force).is_ok() {
            self.effect = Some(effect);
        }
    }

    fn render_effect_at(
        &mut self,
        effect: &mut EffectInstance,
        time_ms: i32,
        force: bool,
    ) -> Result<(), String> {
        let result: Result<(), String> = (|| {
            let next_time = effect.next_frame_time()?;
            if !force && time_ms < next_time {
                self.next_effect_frame_ms = i64::from(next_time);
                return Ok(());
            }

            let target_ms = time_ms.max(next_time);
            let result = effect.render(target_ms)?;
            if result == 1 {
                // Read the frame exactly once and validate its length here.
                // Asking `bled_frame_len` via `frame_size()` first and reading again afterwards would let a guest report two different lengths,
                // and a second, smaller one would panic this host-side slice (which aborts the whole page on wasm32).
                let frame = effect.read_frame_data()?;
                if frame.len() != self.led_buffer_size {
                    return Err(format!(
                        "effect frame size ({} B) does not match the configured LED buffer size ({} B)",
                        frame.len(),
                        self.led_buffer_size
                    ));
                }
                self.led_buffer[..self.led_buffer_size].copy_from_slice(&frame);
                self.frame_count += 1;
            } else if result == -1 {
                return Err("effect returned RenderResult::Error".to_string());
            }

            let upcoming = effect.next_frame_time()?;
            self.next_effect_frame_ms = i64::from(target_ms.max(target_ms + 1).max(upcoming));
            self.last_effect_delay_ms =
                (self.next_effect_frame_ms - i64::from(time_ms)).max(0) as u64;
            Ok(())
        })();

        match result {
            Ok(()) => Ok(()),
            Err(error) => {
                // The caller (tick/step_frame) is responsible for advancing an active playlist past a failed entry,
                // since that requires async file access this synchronous renderer cannot perform.
                self.effect_failure = Some(EffectFailure::Render);
                self.effect = None;
                self.active_effect_path = String::new();
                Err(error)
            }
        }
    }

    // --- Pixels & buffer --------------------------------------------------------

    pub async fn commit(&mut self) -> Result<(), String> {
        self.frame_count += 1;
        Ok(())
    }

    pub async fn set_fixture_pixels(
        &mut self,
        fixture_index: usize,
        start: u32,
        count: u32,
        colour: RGB8,
    ) -> Result<(), String> {
        let ranges = self
            .config
            .as_ref()
            .map(|config| config.fixture_pixel_byte_ranges(fixture_index, start, count))
            .unwrap_or_default();
        for range in ranges {
            self.fill_led_buffer(range, colour);
        }
        self.commit().await?;
        Ok(())
    }

    pub async fn set_span_pixels(
        &mut self,
        fixture_index: usize,
        span_index: usize,
        start: u32,
        count: u32,
        colour: RGB8,
    ) -> Result<(), String> {
        if let Some(range) = self.config.as_ref().and_then(|config| {
            config.span_pixel_byte_range(fixture_index, span_index, start, count)
        }) {
            self.fill_led_buffer(range, colour);
        }
        self.commit().await?;
        Ok(())
    }

    fn fill_led_buffer(&mut self, range: std::ops::Range<usize>, colour: RGB8) {
        let end = range.end.min(self.led_buffer.len());
        let mut offset = range.start;
        while offset + BYTES_PER_PIXEL <= end {
            self.led_buffer[offset] = colour.r;
            self.led_buffer[offset + 1] = colour.g;
            self.led_buffer[offset + 2] = colour.b;
            offset += BYTES_PER_PIXEL;
        }
    }
}
