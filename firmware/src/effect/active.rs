use super::{EffectError, EffectInstance, loader};
use crate::sdcard::SdCardStorage;
use bled_core::{
    PathString,
    api::{Chunk, MAX_CHUNK_SIZE},
    effect::abi::export::RenderResult,
};
use defmt::{debug, info, warn};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, mutex::Mutex};

const DEFAULT_FRAME_INTERVAL: u64 = 100;

pub(super) struct RenderedFrame {
    pub(super) draw_time_ms: u64,
    pub(super) changed: bool,
}

struct ActiveEffect {
    module_path: PathString,
    instance: EffectInstance,
}

static ACTIVE_EFFECT: Mutex<CriticalSectionRawMutex, Option<ActiveEffect>> = Mutex::new(None);

/// Unloads the currently active effect, if any, and returns its path.
#[inline(never)]
pub(super) async fn unload_active_effect() -> Option<PathString> {
    ACTIVE_EFFECT
        .lock()
        .await
        .take()
        .map(|effect| effect.module_path)
}

/// Activates an effect given a path to either a WASM module or JSON preset.
#[inline(never)]
pub(super) async fn activate_effect_direct(
    sd: &SdCardStorage,
    path: Option<PathString>,
) -> Result<(), ()> {
    *ACTIVE_EFFECT.lock().await = None;

    if let Some(module_path) = path {
        let instance = loader::load(sd, module_path.as_str()).await?;
        info!("Loaded effect: {}", module_path.as_str());
        *ACTIVE_EFFECT.lock().await = Some(ActiveEffect {
            module_path,
            instance,
        });
    }

    Ok(())
}

pub(crate) async fn active_effect_path() -> Option<PathString> {
    ACTIVE_EFFECT
        .lock()
        .await
        .as_ref()
        .map(|effect| effect.module_path.clone())
}

/// Access manifest bytes only while holding the active effect lock, without copying the manifest.
pub(crate) async fn with_active_effect_manifest<T>(
    operation: impl FnOnce(Option<&[u8]>) -> T,
) -> T {
    let active = ACTIVE_EFFECT.lock().await;
    operation(
        active
            .as_ref()
            .map(|effect| effect.instance.manifest_bytes()),
    )
}

pub(crate) async fn effect_command_size() -> Result<usize, ()> {
    with_active_effect(|effect| effect.command_size()).await
}

pub(crate) async fn read_effect_command() -> Result<Chunk, ()> {
    with_active_effect(|effect| read_chunk(|buf| effect.read_command_data(buf))).await
}

pub(crate) async fn write_effect_command(buf: &[u8]) -> Result<(), ()> {
    with_active_effect(|effect| effect.write_command_data(buf)).await
}

pub(crate) async fn effect_parameter_size() -> Result<usize, ()> {
    with_active_effect(|effect| effect.parameter_size()).await
}

pub(crate) async fn read_effect_parameters() -> Result<Chunk, ()> {
    with_active_effect(|effect| read_chunk(|buf| effect.read_parameter_data(buf))).await
}

pub(crate) async fn write_effect_parameters(buf: &[u8]) -> Result<(), ()> {
    with_active_effect(|effect| effect.write_parameter_data(buf)).await
}

fn read_chunk(
    reader: impl FnOnce(&mut [u8]) -> Result<usize, EffectError>,
) -> Result<Chunk, EffectError> {
    let mut chunk = Chunk::new();
    chunk
        .resize(MAX_CHUNK_SIZE, 0)
        .map_err(|_| EffectError::InvalidBuffer)?;
    let length = reader(&mut chunk)?;
    chunk.truncate(length);
    Ok(chunk)
}

async fn with_active_effect<T>(
    operation: impl FnOnce(&mut EffectInstance) -> Result<T, EffectError>,
) -> Result<T, ()> {
    let mut active = ACTIVE_EFFECT.lock().await;
    let effect = active.as_mut().ok_or(())?;
    operation(&mut effect.instance).map_err(|error| {
        warn!(
            "Effect data exchange failed: {}",
            defmt::Debug2Format(&error)
        );
    })
}

/// Queries the active effect's next frame draw time, renders the frame for that target time,
/// and copies changed pixel data into the LED buffer.
///
/// If the active effect fails at any point, it is unloaded and `Err(())` is returned.
pub(super) async fn render_active_effect(now_ms: i32) -> Result<RenderedFrame, ()> {
    let mut active_effect = ACTIVE_EFFECT.lock().await;
    let Some(effect) = active_effect.as_mut() else {
        return Ok(RenderedFrame {
            draw_time_ms: (now_ms as u64).saturating_add(DEFAULT_FRAME_INTERVAL),
            changed: false,
        });
    };

    let result = render_instance(&mut effect.instance, now_ms).await;
    if result.is_err() {
        *active_effect = None;
    }
    result
}

async fn render_instance(instance: &mut EffectInstance, now_ms: i32) -> Result<RenderedFrame, ()> {
    let next_frame_time = instance.next_frame_time().map_err(|error| {
        warn!(
            "Active effect failed while reading its next frame time: {}",
            defmt::Debug2Format(&error)
        );
    })?;

    let target_ms = next_frame_time.max(now_ms);
    debug!("Rendering effect for {}ms", target_ms);

    let render_result = instance.render(target_ms).map_err(|error| {
        warn!(
            "Active effect failed while rendering: {}",
            defmt::Debug2Format(&error)
        );
    })?;

    match render_result {
        RenderResult::Changed => {
            debug!("Pixels changed after render, copying frame");
            copy_frame_to_leds(instance).await?;
            Ok(RenderedFrame {
                draw_time_ms: target_ms as u64,
                changed: true,
            })
        }
        RenderResult::Unchanged => {
            debug!("Pixels unchanged after render");
            Ok(RenderedFrame {
                draw_time_ms: target_ms as u64,
                changed: false,
            })
        }
        RenderResult::Error => {
            warn!("Active effect reported an error while rendering");
            Err(())
        }
    }
}

async fn copy_frame_to_leds(instance: &mut EffectInstance) -> Result<(), ()> {
    let mut channel_data = crate::leds::data().await;
    let host_len = channel_data.len();

    let guest_len = instance.frame_size().map_err(|error| {
        warn!(
            "Failed to read effect frame length: {}",
            defmt::Debug2Format(&error)
        );
    })?;

    if guest_len != host_len {
        warn!(
            "Invalid effect frame length: guest={} host={}",
            guest_len, host_len
        );
        return Err(());
    }

    let read_len = instance
        .read_frame_data(channel_data.inner_mut())
        .map_err(|error| {
            warn!(
                "Failed to read effect frame: {}",
                defmt::Debug2Format(&error)
            );
        })?;

    if read_len != host_len {
        warn!(
            "Effect returned an incomplete frame: guest={} host={}",
            read_len, host_len
        );
        return Err(());
    }

    Ok(())
}
