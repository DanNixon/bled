use super::{EffectError, EffectInstance, loader};
use crate::sdcard::SdCardStorage;
use bled_core::{
    PathString,
    api::{ApiError, Chunk, EffectFailure, EffectStatus, MAX_CHUNK_SIZE},
    effect::abi::export::RenderResult,
};
use defmt::{debug, info, warn};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, mutex::Mutex};
use embassy_time::Duration;

const DEFAULT_FRAME_INTERVAL: u64 = 100;

pub(super) struct RenderedFrame {
    pub(super) draw_time_ms: u64,
    pub(super) changed: bool,
}

struct ActiveEffect {
    /// Path used for activation: either a `.wasm` module or a `.json` preset.
    effect_path: PathString,
    /// Resolved `.wasm` module path backing the loaded instance.
    module_path: PathString,
    instance: EffectInstance,
}

enum RuntimeCommand {
    Unload,
    Activate(Option<PathString>),
    ActivePath,
    ManifestStat,
    ManifestRead { offset: u32, length: u32 },
    CommandStat,
    CommandRead,
    CommandWrite(Chunk),
    ParameterStat,
    ParameterRead,
    ParameterWrite(Chunk),
    Status,
    SetRenderDelay(u64),
    Render { now_ms: i32 },
}

enum RuntimeResponse {
    Path(Option<PathString>),
    Status(Result<(), ()>),
    Size(Result<usize, ()>),
    Chunk(Result<Chunk, ()>),
    ManifestStat(Option<usize>),
    ManifestChunk(Result<Chunk, ApiError>),
    EffectStatus(EffectStatus),
    Rendered(Result<RenderedFrame, EffectFailure>),
}

static RUNTIME_MUTEX: Mutex<CriticalSectionRawMutex, ()> = Mutex::new(());
static COMMAND_CHANNEL: Channel<CriticalSectionRawMutex, RuntimeCommand, 1> = Channel::new();
static RESPONSE_CHANNEL: Channel<CriticalSectionRawMutex, RuntimeResponse, 1> = Channel::new();

async fn send_runtime_command(command: RuntimeCommand) -> RuntimeResponse {
    let _guard = RUNTIME_MUTEX.lock().await;
    COMMAND_CHANNEL.send(command).await;
    embassy_time::with_timeout(Duration::from_secs(1), RESPONSE_CHANNEL.receive())
        .await
        .unwrap()
}

/// Unloads the currently active effect, if any, and returns its path.
pub(super) async fn unload_active_effect() -> Option<PathString> {
    match send_runtime_command(RuntimeCommand::Unload).await {
        RuntimeResponse::Path(path) => path,
        _ => unreachable!(),
    }
}

/// Activates an effect given a path to either a WASM module or JSON preset.
pub(super) async fn activate_effect_direct(path: Option<PathString>) -> Result<(), ()> {
    match send_runtime_command(RuntimeCommand::Activate(path)).await {
        RuntimeResponse::Status(result) => result,
        _ => unreachable!(),
    }
}

pub(crate) async fn effect_status() -> EffectStatus {
    match send_runtime_command(RuntimeCommand::Status).await {
        RuntimeResponse::EffectStatus(status) => status,
        _ => unreachable!(),
    }
}

pub(super) async fn set_render_delay(delay_ms: u64) {
    match send_runtime_command(RuntimeCommand::SetRenderDelay(delay_ms)).await {
        RuntimeResponse::Status(Ok(())) => {}
        _ => unreachable!(),
    }
}

pub(crate) async fn active_effect_path() -> Option<PathString> {
    match send_runtime_command(RuntimeCommand::ActivePath).await {
        RuntimeResponse::Path(path) => path,
        _ => unreachable!(),
    }
}

pub(crate) async fn effect_manifest_size() -> Option<usize> {
    match send_runtime_command(RuntimeCommand::ManifestStat).await {
        RuntimeResponse::ManifestStat(size) => size,
        _ => unreachable!(),
    }
}

pub(crate) async fn read_effect_manifest(offset: u32, length: u32) -> Result<Chunk, ApiError> {
    match send_runtime_command(RuntimeCommand::ManifestRead { offset, length }).await {
        RuntimeResponse::ManifestChunk(result) => result,
        _ => unreachable!(),
    }
}

pub(crate) async fn effect_command_size() -> Result<usize, ()> {
    match send_runtime_command(RuntimeCommand::CommandStat).await {
        RuntimeResponse::Size(result) => result,
        _ => unreachable!(),
    }
}

pub(crate) async fn read_effect_command() -> Result<Chunk, ()> {
    match send_runtime_command(RuntimeCommand::CommandRead).await {
        RuntimeResponse::Chunk(result) => result,
        _ => unreachable!(),
    }
}

pub(crate) async fn write_effect_command(data: Chunk) -> Result<(), ()> {
    match send_runtime_command(RuntimeCommand::CommandWrite(data)).await {
        RuntimeResponse::Status(result) => result,
        _ => unreachable!(),
    }
}

pub(crate) async fn effect_parameter_size() -> Result<usize, ()> {
    match send_runtime_command(RuntimeCommand::ParameterStat).await {
        RuntimeResponse::Size(result) => result,
        _ => unreachable!(),
    }
}

pub(crate) async fn read_effect_parameters() -> Result<Chunk, ()> {
    match send_runtime_command(RuntimeCommand::ParameterRead).await {
        RuntimeResponse::Chunk(result) => result,
        _ => unreachable!(),
    }
}

pub(crate) async fn write_effect_parameters(data: Chunk) -> Result<(), ()> {
    match send_runtime_command(RuntimeCommand::ParameterWrite(data)).await {
        RuntimeResponse::Status(result) => result,
        _ => unreachable!(),
    }
}

/// Queries the active effect's next frame draw time, renders the frame for that target time,
/// and copies changed pixel data into the LED buffer.
///
/// If the active effect fails at any point, it is unloaded and the failure mode is returned.
pub(super) async fn render_active_effect(now_ms: i32) -> Result<RenderedFrame, EffectFailure> {
    match send_runtime_command(RuntimeCommand::Render { now_ms }).await {
        RuntimeResponse::Rendered(result) => result,
        _ => unreachable!(),
    }
}

/// Runs the WASM effect runtime loop on Core 1.
#[embassy_executor::task]
pub(crate) async fn runtime_task(sd: SdCardStorage) -> ! {
    let mut active_effect: Option<ActiveEffect> = None;
    let mut status = EffectStatus::default();

    loop {
        let command = COMMAND_CHANNEL.receive().await;
        let response = handle_runtime_command(&sd, &mut active_effect, &mut status, command).await;
        RESPONSE_CHANNEL.send(response).await;
    }
}

async fn handle_runtime_command(
    sd: &SdCardStorage,
    active_effect: &mut Option<ActiveEffect>,
    status: &mut EffectStatus,
    command: RuntimeCommand,
) -> RuntimeResponse {
    match command {
        RuntimeCommand::Unload => {
            status.set_running(false);
            RuntimeResponse::Path(active_effect.take().map(|effect| effect.effect_path))
        }
        RuntimeCommand::Activate(path) => {
            if path.is_some() {
                status.clear_failure();
                status.set_last_delay_ms(0);
            }
            status.set_running(false);
            let result = handle_activate(sd, active_effect, path).await;
            if let Err(()) = result {
                status.set_failure(EffectFailure::Load);
            } else if active_effect.is_some() {
                status.set_running(true);
            }
            RuntimeResponse::Status(result)
        }
        RuntimeCommand::Status => RuntimeResponse::EffectStatus(*status),
        RuntimeCommand::SetRenderDelay(delay_ms) => {
            status.set_last_delay_ms(delay_ms);
            RuntimeResponse::Status(Ok(()))
        }
        RuntimeCommand::ActivePath => RuntimeResponse::Path(
            active_effect
                .as_ref()
                .map(|effect| effect.effect_path.clone()),
        ),
        RuntimeCommand::ManifestStat => RuntimeResponse::ManifestStat(
            active_effect
                .as_ref()
                .map(|effect| effect.instance.manifest_bytes().len()),
        ),
        RuntimeCommand::ManifestRead { offset, length } => {
            RuntimeResponse::ManifestChunk(crate::api::read_window(
                active_effect
                    .as_ref()
                    .map(|effect| effect.instance.manifest_bytes()),
                offset,
                length,
                ApiError::NoActiveEffect,
            ))
        }
        RuntimeCommand::CommandStat => {
            RuntimeResponse::Size(with_active_effect(active_effect, |effect| {
                effect.command_size()
            }))
        }
        RuntimeCommand::CommandRead => {
            RuntimeResponse::Chunk(with_active_effect(active_effect, |effect| {
                read_chunk(|buf| effect.read_command_data(buf))
            }))
        }
        RuntimeCommand::CommandWrite(data) => {
            RuntimeResponse::Status(with_active_effect(active_effect, |effect| {
                effect.write_command_data(&data)
            }))
        }
        RuntimeCommand::ParameterStat => {
            RuntimeResponse::Size(with_active_effect(active_effect, |effect| {
                effect.parameter_size()
            }))
        }
        RuntimeCommand::ParameterRead => {
            RuntimeResponse::Chunk(with_active_effect(active_effect, |effect| {
                read_chunk(|buf| effect.read_parameter_data(buf))
            }))
        }
        RuntimeCommand::ParameterWrite(data) => {
            RuntimeResponse::Status(with_active_effect(active_effect, |effect| {
                effect.write_parameter_data(&data)
            }))
        }
        RuntimeCommand::Render { now_ms } => {
            RuntimeResponse::Rendered(handle_render(active_effect, status, now_ms).await)
        }
    }
}

#[inline(never)]
async fn handle_activate(
    sd: &SdCardStorage,
    active_effect: &mut Option<ActiveEffect>,
    path: Option<PathString>,
) -> Result<(), ()> {
    let Some(effect_path) = path else {
        *active_effect = None;
        return Ok(());
    };

    let loader::EffectRequest {
        module_path,
        preset,
    } = loader::resolve_request(sd, &effect_path).await?;

    if let Some(mut active) = active_effect.take()
        && active.module_path == module_path
    {
        // The same WASM module is already loaded: keep it loaded and reinitialise it
        // in place instead of reading and recompiling the module.
        let mut reused = true;
        if let Err(error) = active.instance.reinit() {
            warn!(
                "Failed to reinitialise effect '{}': {}",
                module_path.as_str(),
                defmt::Debug2Format(&error)
            );
            reused = false;
        } else if let Some(preset) = preset.as_ref()
            && loader::apply_preset_data(&mut active.instance, preset).is_err()
        {
            reused = false;
        }

        if reused {
            info!("Reinitialised effect: {}", effect_path.as_str());
            active.effect_path = effect_path;
            *active_effect = Some(active);
            return Ok(());
        }
        // Reuse failed; the stale instance is dropped and a fresh load is attempted below.
    }

    let instance = loader::load(sd, &module_path, preset.as_ref()).await?;
    info!("Loaded effect: {}", effect_path.as_str());
    *active_effect = Some(ActiveEffect {
        effect_path,
        module_path,
        instance,
    });
    Ok(())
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

fn with_active_effect<T>(
    active_effect: &mut Option<ActiveEffect>,
    operation: impl FnOnce(&mut EffectInstance) -> Result<T, EffectError>,
) -> Result<T, ()> {
    let effect = active_effect.as_mut().ok_or(())?;
    operation(&mut effect.instance).map_err(|error| {
        warn!(
            "Effect data exchange failed: {}",
            defmt::Debug2Format(&error)
        );
    })
}

async fn handle_render(
    active_effect: &mut Option<ActiveEffect>,
    status: &mut EffectStatus,
    now_ms: i32,
) -> Result<RenderedFrame, EffectFailure> {
    let Some(effect) = active_effect.as_mut() else {
        return Ok(RenderedFrame {
            draw_time_ms: (now_ms as u64).saturating_add(DEFAULT_FRAME_INTERVAL),
            changed: false,
        });
    };

    match render_instance(&mut effect.instance, now_ms).await {
        Ok(frame) => Ok(frame),
        Err(failure) => {
            *active_effect = None;
            status.set_failure(failure);
            Err(failure)
        }
    }
}

async fn render_instance(
    instance: &mut EffectInstance,
    now_ms: i32,
) -> Result<RenderedFrame, EffectFailure> {
    let next_frame_time = instance.next_frame_time().map_err(|error| {
        warn!(
            "Active effect failed while reading its next frame time: {}",
            defmt::Debug2Format(&error)
        );
        EffectFailure::NextFrameTime
    })?;

    let target_ms = next_frame_time.max(now_ms);
    debug!("Rendering effect for {}ms", target_ms);

    let render_result = instance.render(target_ms).map_err(|error| {
        warn!(
            "Active effect failed while rendering: {}",
            defmt::Debug2Format(&error)
        );
        EffectFailure::Render
    })?;

    match render_result {
        RenderResult::Changed => {
            debug!("Pixels changed after render, copying frame");
            copy_frame_to_leds(instance)
                .await
                .map_err(|_| EffectFailure::FrameBuffer)?;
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
            Err(EffectFailure::Render)
        }
    }
}

async fn copy_frame_to_leds(instance: &mut EffectInstance) -> Result<(), ()> {
    let guest_len = instance.frame_size().map_err(|error| {
        warn!(
            "Failed to read effect frame length: {}",
            defmt::Debug2Format(&error)
        );
    })?;

    let mut channel_data = crate::leds::data().await;
    let host_len = channel_data.len();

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
