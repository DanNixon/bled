//! WebAssembly backed lighting effects.
#![cfg_attr(not(feature = "_wireless"), allow(unused_imports))]

mod active;
mod instance;
mod loader;
mod playlist;

pub(crate) use active::{
    active_effect_path, effect_command_size, effect_parameter_size, read_effect_command,
    read_effect_parameters, with_active_effect_manifest, write_effect_command,
    write_effect_parameters,
};
use instance::{EffectError, EffectInstance};
pub(crate) use playlist::{active_playlist_info, with_active_playlist};

use crate::sdcard::SdCardStorage;
use active::{activate_effect_direct, render_active_effect, unload_active_effect};
use bled_core::PathString;
use defmt::{debug, warn};
use embassy_futures::select::{Either, select};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, mutex::Mutex, signal::Signal,
};
use embassy_time::{Instant, Timer};
use playlist::{
    activate_playlist_direct, check_playlist_duration, handle_playlist_entry_failure,
    load_default_playlist, playlist_remaining_ms, unload_active_playlist,
};

enum ControlRequest {
    ActivateEffect(Option<PathString>),
    ActivatePlaylist(Option<PathString>),
    ReloadFixtures,
}

static CONTROL_MUTEX: Mutex<CriticalSectionRawMutex, ()> = Mutex::new(());
static CONTROL_REQUEST: Channel<CriticalSectionRawMutex, ControlRequest, 1> = Channel::new();
static CONTROL_COMPLETE: Signal<CriticalSectionRawMutex, Result<(), ()>> = Signal::new();

async fn send_control_request(request: ControlRequest) -> Result<(), ()> {
    let _guard = CONTROL_MUTEX.lock().await;
    CONTROL_REQUEST.send(request).await;
    CONTROL_COMPLETE.wait().await
}

/// Requests the effect task to activate an effect given a path to either a WASM module or JSON preset.
pub(crate) async fn activate_effect(path: Option<PathString>) -> Result<(), ()> {
    send_control_request(ControlRequest::ActivateEffect(path)).await
}

/// Requests the effect task to activate a playlist given a path to a JSON playlist file, or unload the current playlist.
pub(crate) async fn activate_playlist(path: Option<PathString>) -> Result<(), ()> {
    send_control_request(ControlRequest::ActivatePlaylist(path)).await
}

/// Requests the effect task to reload the fixture configuration and active effect from the SD card.
pub(crate) async fn reload_fixtures() {
    let _ = send_control_request(ControlRequest::ReloadFixtures).await;
}

async fn handle_control_request(sd: &SdCardStorage, request: ControlRequest) {
    let result = match request {
        ControlRequest::ActivateEffect(path) => {
            unload_active_playlist().await;
            activate_effect_direct(sd, path).await
        }
        ControlRequest::ActivatePlaylist(path) => activate_playlist_direct(sd, path).await,
        ControlRequest::ReloadFixtures => {
            reload_fixtures_and_effect(sd).await;
            Ok(())
        }
    };
    CONTROL_COMPLETE.signal(result);
}

#[inline(never)]
async fn reload_fixtures_and_effect(sd: &SdCardStorage) {
    let active_effect = unload_active_effect().await;
    crate::config::reload_fixtures(sd).await;
    if let Some(path) = active_effect
        && activate_effect_direct(sd, Some(path)).await.is_err()
    {
        warn!("Failed to reload active effect after fixture reload");
        handle_playlist_entry_failure(sd).await;
    }
}

#[embassy_executor::task]
pub(crate) async fn task(sd: SdCardStorage) -> ! {
    crate::config::reload_fixtures(&sd).await;
    load_default_playlist(&sd).await;

    let start = Instant::now();

    loop {
        while let Ok(request) = CONTROL_REQUEST.try_receive() {
            handle_control_request(&sd, request).await;
        }

        check_playlist_duration(&sd, Instant::now()).await;

        let now_ms = Instant::now()
            .duration_since(start)
            .as_millis()
            .min(i32::MAX as u64) as i32;

        let Ok(frame) = render_active_effect(now_ms).await else {
            handle_playlist_entry_failure(&sd).await;
            continue;
        };

        let after_render = Instant::now();
        let elapsed_ms = after_render.duration_since(start).as_millis();
        let frame_delay_ms = frame.draw_time_ms.saturating_sub(elapsed_ms);

        let (delay_ms, playlist_expires_first) = match playlist_remaining_ms(after_render).await {
            Some(remaining_ms) if remaining_ms < frame_delay_ms => (remaining_ms, true),
            _ => (frame_delay_ms, false),
        };

        debug!("Next frame in: {}ms", delay_ms);

        if delay_ms > 0
            && let Either::First(request) =
                select(CONTROL_REQUEST.receive(), Timer::after_millis(delay_ms)).await
        {
            handle_control_request(&sd, request).await;
            continue;
        }

        if !playlist_expires_first && frame.changed {
            crate::leds::draw().await;
        }
    }
}
