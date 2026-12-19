//! WebAssembly backed lighting effects.
#![cfg_attr(not(feature = "_wireless"), allow(unused_imports))]

mod active;
mod instance;
mod loader;

pub(crate) use active::{
    active_effect_path, effect_command_size, effect_parameter_size, read_effect_command,
    read_effect_parameters, with_active_effect_manifest, write_effect_command,
    write_effect_parameters,
};
use instance::{EffectError, EffectInstance};

use crate::sdcard::SdCardStorage;
use active::{activate_effect_direct, render_active_effect, unload_active_effect};
use bled_core::PathString;
use defmt::{debug, warn};
use embassy_futures::select::{Either, select};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, mutex::Mutex, signal::Signal,
};
use embassy_time::{Instant, Timer};

enum ControlRequest {
    ActivateEffect(Option<PathString>),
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

/// Unloads any active playlist and requests the effect task to activate an effect given a path to either a WASM module or JSON preset.
pub(crate) async fn activate_effect(path: Option<PathString>) -> Result<(), ()> {
    crate::playlist::unload_playlist().await;
    send_control_request(ControlRequest::ActivateEffect(path)).await
}

/// Requests the effect task to activate an effect on behalf of the playlist runner without unloading the playlist.
pub(crate) async fn activate_effect_from_playlist(path: Option<PathString>) -> Result<(), ()> {
    send_control_request(ControlRequest::ActivateEffect(path)).await
}

/// Requests the effect task to reload the fixture configuration and active effect from the SD card.
pub(crate) async fn reload_fixtures() {
    let _ = send_control_request(ControlRequest::ReloadFixtures).await;
}

async fn handle_control_request(sd: &SdCardStorage, request: ControlRequest) {
    let result = match request {
        ControlRequest::ActivateEffect(path) => activate_effect_direct(sd, path).await,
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
        crate::playlist::notify_effect_failed();
    }
}

#[embassy_executor::task]
pub(crate) async fn task(sd: SdCardStorage) -> ! {
    let start = Instant::now();

    loop {
        while let Ok(request) = CONTROL_REQUEST.try_receive() {
            handle_control_request(&sd, request).await;
        }

        let now_ms = Instant::now()
            .duration_since(start)
            .as_millis()
            .min(i32::MAX as u64) as i32;

        let Ok(frame) = render_active_effect(now_ms).await else {
            crate::playlist::notify_effect_failed();
            continue;
        };

        let after_render = Instant::now();
        let elapsed_ms = after_render.duration_since(start).as_millis();
        let delay_ms = frame.draw_time_ms.saturating_sub(elapsed_ms);

        debug!("Next frame in: {}ms", delay_ms);

        if delay_ms > 0
            && let Either::First(request) =
                select(CONTROL_REQUEST.receive(), Timer::after_millis(delay_ms)).await
        {
            handle_control_request(&sd, request).await;
            continue;
        }

        if frame.changed {
            crate::leds::draw().await;
        }
    }
}
