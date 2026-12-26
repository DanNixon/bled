//! Playlist state and progression task.
#![cfg_attr(not(feature = "_wireless"), allow(unused_imports))]

use crate::sdcard::SdCardStorage;
use bled_core::{
    PathString,
    api::ActivePlaylistInfo,
    effect::{EffectPlaylist, NextPlaylistEntryAction},
    util::resolve_relative_path,
};
use core::future::pending;
use defmt::{debug, info, warn};
use embassy_futures::select::{Either3, select3};
use embassy_rp::clocks::RoscRng;
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, mutex::Mutex, signal::Signal,
};
use embassy_time::{Instant, Timer};

enum ControlRequest {
    Activate(Option<PathString>),
    Unload,
    Shift(i8),
}

static CONTROL_MUTEX: Mutex<CriticalSectionRawMutex, ()> = Mutex::new(());
static CONTROL_REQUEST: Channel<CriticalSectionRawMutex, ControlRequest, 1> = Channel::new();
static CONTROL_COMPLETE: Signal<CriticalSectionRawMutex, Result<(), ()>> = Signal::new();
static EFFECT_FAILED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

async fn send_control_request(request: ControlRequest) -> Result<(), ()> {
    let _guard = CONTROL_MUTEX.lock().await;
    CONTROL_REQUEST.send(request).await;
    CONTROL_COMPLETE.wait().await
}

/// Requests the playlist task to activate a playlist given a path to a JSON playlist file, or unload the current playlist.
pub(crate) async fn activate_playlist(path: Option<PathString>) -> Result<(), ()> {
    send_control_request(ControlRequest::Activate(path)).await
}

/// Unloads the active playlist without unloading the active effect.
pub(crate) async fn unload_playlist() {
    let _ = send_control_request(ControlRequest::Unload).await;
}

/// Moves the active playlist entry by `offset` relative to the current entry,
/// independent of each entry's own `after` action.
///
/// Does nothing if no playlist is active or no entry is currently loaded.
pub(crate) async fn shift_active_entry(offset: i8) {
    let _ = send_control_request(ControlRequest::Shift(offset)).await;
}

/// Notifies the playlist task that the currently active effect failed.
pub(crate) fn notify_effect_failed() {
    EFFECT_FAILED.signal(());
}

struct ActivePlaylist {
    path: PathString,
    playlist: EffectPlaylist,
    position: Option<usize>,
    entry_started_at: Instant,
}

impl ActivePlaylist {
    fn new(path: PathString, playlist: EffectPlaylist) -> Self {
        if playlist.is_empty() {
            info!("Loaded empty playlist: {}", path.as_str());
        } else {
            info!(
                "Loaded playlist '{}' with {} entries",
                path.as_str(),
                playlist.len()
            );
        }
        Self {
            path,
            playlist,
            position: None,
            entry_started_at: Instant::now(),
        }
    }

    /// Returns the remaining time in milliseconds for the current entry, if it has a finite duration.
    fn remaining_ms(&self, now: Instant) -> Option<u64> {
        let pos = self.position?;
        let entry = self.playlist.get(pos)?;
        let duration = (*entry.duration())?;
        let duration_ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
        let elapsed_ms = now.duration_since(self.entry_started_at).as_millis();
        Some(duration_ms.saturating_sub(elapsed_ms))
    }

    /// Resolves the next playlist index according to the current entry's `after` action.
    fn next_index(&self) -> Option<usize> {
        let current_index = self.position?;
        let entry = self.playlist.get(current_index)?;
        let mut rng = RoscRng;
        entry
            .after()
            .resolve_index(current_index, self.playlist.len(), &mut rng)
    }

    /// Resolves the index `offset` entries away from the current position, independent of
    /// the current entry's own `after` action.
    fn shifted_index(&self, offset: i8) -> Option<usize> {
        let current_index = self.position?;
        let mut rng = RoscRng;
        NextPlaylistEntryAction::Shift(offset).resolve_index(
            current_index,
            self.playlist.len(),
            &mut rng,
        )
    }

    /// Removes the entry at `index` and resolves the next entry index.
    fn remove_entry(&mut self, index: usize) -> Option<usize> {
        if index >= self.playlist.len() {
            return None;
        }
        let removed = self.playlist.remove(index);
        let mut rng = RoscRng;
        removed
            .after()
            .resolve_index_after_removal(index, self.playlist.len(), &mut rng)
    }
}

static ACTIVE_PLAYLIST: Mutex<CriticalSectionRawMutex, Option<ActivePlaylist>> = Mutex::new(None);

#[inline(never)]
async fn load_default_playlist(sd: &SdCardStorage) {
    let Ok(path) = PathString::try_from(crate::config::DEFAULT_PLAYLIST_PATH) else {
        return;
    };
    let playlist = crate::config::load_default_playlist(sd).await;
    start_playlist(path, playlist).await;
}

#[inline(never)]
async fn activate_playlist_direct(sd: &SdCardStorage, path: Option<PathString>) -> Result<(), ()> {
    let Some(path) = path else {
        *ACTIVE_PLAYLIST.lock().await = None;
        EFFECT_FAILED.reset();
        let _ = crate::effect::activate_effect_from_playlist(None).await;
        return Ok(());
    };

    let playlist = crate::config::load_playlist_from_path(sd, path.as_str()).await?;
    start_playlist(path, playlist).await;
    Ok(())
}

async fn start_playlist(path: PathString, playlist: EffectPlaylist) {
    let has_entries = !playlist.is_empty();
    *ACTIVE_PLAYLIST.lock().await = Some(ActivePlaylist::new(path, playlist));
    EFFECT_FAILED.reset();
    if has_entries {
        load_playlist_entry_at(0).await;
    } else {
        let _ = crate::effect::activate_effect_from_playlist(None).await;
    }
}

/// Attempts to load the playlist entry at `target_index`.
///
/// If an entry fails to load, it is removed from the in-memory playlist and its `after`
/// action is evaluated to select the next entry. If the playlist becomes empty, the
/// playlist and active effect are unloaded.
#[inline(never)]
async fn load_playlist_entry_at(mut target_index: usize) {
    loop {
        let (index, playlist_path, entry_path) = {
            let mut guard = ACTIVE_PLAYLIST.lock().await;
            let Some(active) = guard.as_mut() else {
                return;
            };
            if active.playlist.is_empty() {
                *guard = None;
                drop(guard);
                let _ = crate::effect::activate_effect_from_playlist(None).await;
                return;
            }
            let index = target_index % active.playlist.len();
            let entry = &active.playlist[index];
            (index, active.path.clone(), entry.path().clone())
        };

        let load_ok = match resolve_relative_path(playlist_path.as_str(), entry_path.as_str()) {
            Ok(resolved_path) => crate::effect::activate_effect_from_playlist(Some(resolved_path))
                .await
                .is_ok(),
            Err(_) => {
                warn!("Playlist entry path '{}' is too long", entry_path.as_str());
                false
            }
        };

        if load_ok {
            if let Some(active) = ACTIVE_PLAYLIST.lock().await.as_mut() {
                active.position = Some(index);
                active.entry_started_at = Instant::now();
            }
            EFFECT_FAILED.reset();
            return;
        }

        warn!(
            "Failed to load playlist entry {} ('{}'), removing from playlist",
            index,
            entry_path.as_str()
        );

        let Some(next_index) = remove_failed_playlist_entry(index).await else {
            return;
        };

        target_index = next_index;
    }
}

/// Removes the entry at `index` from the active playlist and resolves the next entry index.
///
/// If the playlist becomes empty, the active playlist and active effect are unloaded and
/// `None` is returned.
async fn remove_failed_playlist_entry(index: usize) -> Option<usize> {
    let mut guard = ACTIVE_PLAYLIST.lock().await;
    let active = guard.as_mut()?;
    match active.remove_entry(index) {
        Some(next) => Some(next),
        None => {
            info!("Playlist is now empty after removing failed entry, unloading playlist");
            *guard = None;
            drop(guard);
            let _ = crate::effect::activate_effect_from_playlist(None).await;
            None
        }
    }
}

/// Removes the currently active playlist entry after a runtime failure and advances to the next entry.
#[inline(never)]
async fn handle_playlist_entry_failure() {
    let current_index = ACTIVE_PLAYLIST
        .lock()
        .await
        .as_ref()
        .and_then(|active| active.position);

    let Some(index) = current_index else {
        return;
    };
    warn!(
        "Active playlist entry {} failed, removing from playlist",
        index
    );
    if let Some(next_index) = remove_failed_playlist_entry(index).await {
        load_playlist_entry_at(next_index).await;
    }
}

/// Checks if the current playlist entry's duration has elapsed, and if so, advances to the next entry.
async fn check_playlist_duration(now: Instant) {
    let next_index = {
        let guard = ACTIVE_PLAYLIST.lock().await;
        match guard.as_ref() {
            Some(active) if active.remaining_ms(now) == Some(0) => active.next_index(),
            _ => None,
        }
    };

    if let Some(next_index) = next_index {
        debug!("Playlist entry duration elapsed, advancing playlist");
        load_playlist_entry_at(next_index).await;
    }
}

/// Returns the remaining time in milliseconds for the active playlist entry, if it has a finite duration.
async fn playlist_remaining_ms(now: Instant) -> Option<u64> {
    ACTIVE_PLAYLIST
        .lock()
        .await
        .as_ref()
        .and_then(|active| active.remaining_ms(now))
}

/// Shifts the active playlist entry by `offset`, loading the resolved entry if there is one.
async fn shift_active_entry_direct(offset: i8) {
    let next_index = {
        let guard = ACTIVE_PLAYLIST.lock().await;
        guard
            .as_ref()
            .and_then(|active| active.shifted_index(offset))
    };

    if let Some(next_index) = next_index {
        load_playlist_entry_at(next_index).await;
    }
}

async fn handle_control_request(sd: &SdCardStorage, request: ControlRequest) {
    let result = match request {
        ControlRequest::Activate(path) => activate_playlist_direct(sd, path).await,
        ControlRequest::Unload => {
            *ACTIVE_PLAYLIST.lock().await = None;
            EFFECT_FAILED.reset();
            Ok(())
        }
        ControlRequest::Shift(offset) => {
            shift_active_entry_direct(offset).await;
            Ok(())
        }
    };
    CONTROL_COMPLETE.signal(result);
}

#[embassy_executor::task]
pub(crate) async fn task(sd: SdCardStorage) -> ! {
    load_default_playlist(&sd).await;

    loop {
        while let Ok(request) = CONTROL_REQUEST.try_receive() {
            handle_control_request(&sd, request).await;
        }

        if EFFECT_FAILED.signaled() {
            EFFECT_FAILED.reset();
            handle_playlist_entry_failure().await;
            continue;
        }

        let now = Instant::now();
        check_playlist_duration(now).await;

        let remaining_ms = playlist_remaining_ms(Instant::now()).await;

        let timer_future = async {
            match remaining_ms {
                Some(ms) => Timer::after_millis(ms).await,
                None => pending::<()>().await,
            }
        };

        match select3(
            CONTROL_REQUEST.receive(),
            EFFECT_FAILED.wait(),
            timer_future,
        )
        .await
        {
            Either3::First(request) => {
                handle_control_request(&sd, request).await;
            }
            Either3::Second(()) => {
                handle_playlist_entry_failure().await;
            }
            Either3::Third(()) => {}
        }
    }
}

pub(crate) async fn active_playlist_info() -> Option<ActivePlaylistInfo> {
    ACTIVE_PLAYLIST.lock().await.as_ref().map(|active| {
        ActivePlaylistInfo::new(
            active.path.clone(),
            active.position.and_then(|pos| u8::try_from(pos).ok()),
        )
    })
}

pub(crate) async fn with_active_playlist<T>(
    operation: impl FnOnce(Option<&EffectPlaylist>) -> T,
) -> T {
    let active = ACTIVE_PLAYLIST.lock().await;
    operation(active.as_ref().map(|p| &p.playlist))
}
