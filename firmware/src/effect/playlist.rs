use super::active::{activate_effect_direct, unload_active_effect};
use crate::sdcard::SdCardStorage;
use bled_core::{
    PathString, api::ActivePlaylistInfo, effect::EffectPlaylist, util::resolve_relative_path,
};
use defmt::{debug, info, warn};
use embassy_rp::clocks::RoscRng;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, mutex::Mutex};
use embassy_time::Instant;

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
pub(super) async fn load_default_playlist(sd: &SdCardStorage) {
    let Ok(path) = PathString::try_from(crate::config::DEFAULT_PLAYLIST_PATH) else {
        return;
    };
    let playlist = crate::config::load_default_playlist(sd).await;
    start_playlist(sd, path, playlist).await;
}

#[inline(never)]
pub(super) async fn activate_playlist_direct(
    sd: &SdCardStorage,
    path: Option<PathString>,
) -> Result<(), ()> {
    let Some(path) = path else {
        *ACTIVE_PLAYLIST.lock().await = None;
        let _ = unload_active_effect().await;
        return Ok(());
    };

    let playlist = crate::config::load_playlist_from_path(sd, path.as_str()).await?;
    start_playlist(sd, path, playlist).await;
    Ok(())
}

async fn start_playlist(sd: &SdCardStorage, path: PathString, playlist: EffectPlaylist) {
    let has_entries = !playlist.is_empty();
    *ACTIVE_PLAYLIST.lock().await = Some(ActivePlaylist::new(path, playlist));
    let _ = unload_active_effect().await;
    if has_entries {
        load_playlist_entry_at(sd, 0).await;
    }
}

pub(super) async fn unload_active_playlist() {
    *ACTIVE_PLAYLIST.lock().await = None;
}

/// Attempts to load the playlist entry at `target_index`.
///
/// If an entry fails to load, it is removed from the in-memory playlist and its `after`
/// action is evaluated to select the next entry. If the playlist becomes empty, the
/// playlist and active effect are unloaded.
#[inline(never)]
async fn load_playlist_entry_at(sd: &SdCardStorage, mut target_index: usize) {
    loop {
        let (index, playlist_path, entry_path) = {
            let mut guard = ACTIVE_PLAYLIST.lock().await;
            let Some(active) = guard.as_mut() else {
                return;
            };
            if active.playlist.is_empty() {
                *guard = None;
                drop(guard);
                let _ = unload_active_effect().await;
                return;
            }
            let index = target_index % active.playlist.len();
            let entry = &active.playlist[index];
            (index, active.path.clone(), entry.path().clone())
        };

        let load_ok = match resolve_relative_path(playlist_path.as_str(), entry_path.as_str()) {
            Ok(resolved_path) => activate_effect_direct(sd, Some(resolved_path))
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
            let _ = unload_active_effect().await;
            None
        }
    }
}

/// Removes the currently active playlist entry after a runtime failure and advances to the next entry.
#[inline(never)]
pub(super) async fn handle_playlist_entry_failure(sd: &SdCardStorage) {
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
        load_playlist_entry_at(sd, next_index).await;
    }
}

/// Checks if the current playlist entry's duration has elapsed, and if so, advances to the next entry.
pub(super) async fn check_playlist_duration(sd: &SdCardStorage, now: Instant) {
    let next_index = {
        let guard = ACTIVE_PLAYLIST.lock().await;
        match guard.as_ref() {
            Some(active) if active.remaining_ms(now) == Some(0) => active.next_index(),
            _ => None,
        }
    };

    if let Some(next_index) = next_index {
        debug!("Playlist entry duration elapsed, advancing playlist");
        load_playlist_entry_at(sd, next_index).await;
    }
}

/// Returns the remaining time in milliseconds for the active playlist entry, if it has a finite duration.
pub(super) async fn playlist_remaining_ms(now: Instant) -> Option<u64> {
    ACTIVE_PLAYLIST
        .lock()
        .await
        .as_ref()
        .and_then(|active| active.remaining_ms(now))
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
