use super::EffectInstance;
use crate::sdcard::SdCardStorage;
use alloc::vec::Vec;
use bled_core::{
    PathString,
    effect::{EffectPreset, MAX_EFFECT_PRESET_JSON_SIZE},
    util::{has_extension, resolve_relative_path},
};
use defmt::{error, warn};

const MAX_WASM_MODULE_BYTES: usize = 64 * 1024;

/// An effect activation request resolved to the WASM module it activates.
pub(super) struct EffectRequest {
    /// Path of the WASM module that will back the activated effect.
    pub(super) module_path: PathString,
    /// Command and parameter data to apply on load, if the request was a `.json` preset.
    pub(super) preset: Option<EffectPreset>,
}

/// Resolves an effect path (a `.wasm` module or a `.json` preset) into an [`EffectRequest`].
#[inline(never)]
pub(super) async fn resolve_request(
    sd: &SdCardStorage,
    path: &PathString,
) -> Result<EffectRequest, ()> {
    if has_extension(path.as_str(), "wasm") {
        Ok(EffectRequest {
            module_path: path.clone(),
            preset: None,
        })
    } else if has_extension(path.as_str(), "json") {
        let preset = read_preset_file(sd, path.as_str()).await?;
        let module_path =
            resolve_relative_path(path.as_str(), preset.module().as_str()).map_err(|_| {
                warn!("Effect JSON preset module path is too long");
            })?;
        Ok(EffectRequest {
            module_path,
            preset: Some(preset),
        })
    } else {
        error!(
            "Unable to determine effect file type for '{}'; expected .wasm or .json",
            path.as_str()
        );
        Err(())
    }
}

/// Loads a fresh [`EffectInstance`] for a resolved request, applying any preset data.
#[inline(never)]
pub(super) async fn load(
    sd: &SdCardStorage,
    module_path: &PathString,
    preset: Option<&EffectPreset>,
) -> Result<EffectInstance, ()> {
    let mut instance = load_wasm(sd, module_path.as_str()).await?;
    if let Some(preset) = preset {
        apply_preset_data(&mut instance, preset)?;
    }
    Ok(instance)
}

/// Applies a preset's command and parameter data to an initialised effect instance,
/// skipping empty buffers. Returns `Err` if either write fails.
pub(super) fn apply_preset_data(
    instance: &mut EffectInstance,
    preset: &EffectPreset,
) -> Result<(), ()> {
    if !preset.command().is_empty() {
        instance
            .write_command_data(preset.command())
            .map_err(|error| {
                warn!(
                    "Failed to apply effect preset command: {}",
                    defmt::Debug2Format(&error)
                );
            })?;
    }
    if !preset.parameters().is_empty() {
        instance
            .write_parameter_data(preset.parameters())
            .map_err(|error| {
                warn!(
                    "Failed to apply effect preset parameters: {}",
                    defmt::Debug2Format(&error)
                );
            })?;
    }
    Ok(())
}

async fn read_preset_file(sd: &SdCardStorage, preset_path: &str) -> Result<EffectPreset, ()> {
    let mut buf = [0; MAX_EFFECT_PRESET_JSON_SIZE];
    let len = sd.read_file(preset_path, &mut buf).await.map_err(|error| {
        warn!("Failed to read effect JSON preset: {}", error);
    })?;

    bled_core::io::decode_json::<EffectPreset>(&buf[..len]).map_err(|error| {
        warn!("Failed to parse effect JSON preset: {}", error);
    })
}

#[inline(never)]
async fn load_wasm(sd: &SdCardStorage, module_path: &str) -> Result<EffectInstance, ()> {
    let raw_size = sd.stat_file(module_path).await.map_err(|error| {
        warn!("Failed to stat effect Wasm module: {}", error);
    })?;

    let module_size = usize::try_from(raw_size)
        .ok()
        .filter(|&size| size <= MAX_WASM_MODULE_BYTES)
        .ok_or_else(|| {
            warn!(
                "Effect Wasm module exceeds the {} byte limit",
                MAX_WASM_MODULE_BYTES
            );
        })?;

    let mut wasm_bytes = Vec::new();
    wasm_bytes.try_reserve_exact(module_size).map_err(|_| {
        error!("Failed to allocate memory for effect Wasm module");
    })?;
    wasm_bytes.resize(module_size, 0);

    let len = sd
        .read_file(module_path, &mut wasm_bytes)
        .await
        .map_err(|error| {
            warn!("Failed to read effect Wasm module: {}", error);
        })?;
    wasm_bytes.truncate(len);

    crate::config::with_fixtures(|fixtures| EffectInstance::load(&wasm_bytes, fixtures, sd.clone()))
        .await
        .map_err(|error| {
            error!(
                "Failed to initialize effect: {}",
                defmt::Debug2Format(&error)
            );
        })
}
