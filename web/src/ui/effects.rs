//! Effects panel: load/unload an effect, inspect its status, and edit its command and parameter buffers via a manifest-driven form.

use crate::{
    device::{
        field::{FieldValue, read_field, write_field},
        handle::Device,
        preset,
        registry::{DeviceEntry, LocalSignal},
    },
    format,
};
use bled_core::{
    api::EffectStatus,
    effect::{EffectManifest, FieldDescriptor, FieldType},
};
use leptos::{ev::Event, prelude::*};

/// The parent directory of `path`, or `""` for a path with no directory component.
fn parent_dir(path: &str) -> &str {
    match path.rfind('/') {
        Some(index) => &path[..index],
        None => "",
    }
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Resolves the underlying `.wasm` module path for the active effect,
/// following a `.json` preset's `module` field (relative to the preset's own path) if needed.
async fn resolve_module_path(device: &mut Device, active_path: &str) -> Result<String, String> {
    let lower = active_path.to_lowercase();
    if lower.ends_with(".wasm") {
        return Ok(active_path.to_string());
    }
    if !lower.ends_with(".json") {
        return Err(format!(
            "unsupported effect file extension for \"{active_path}\" (expected .wasm or .json)"
        ));
    }
    let bytes = device.read_file(active_path).await?;
    let preset = preset::decode_effect_preset(&bytes)?;
    Ok(crate::simulator::path::resolve_relative(
        active_path,
        preset.module().as_str(),
    ))
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn parent_dir_returns_the_directory_component() {
        assert_eq!(parent_dir("/effects/demo/effect.wasm"), "/effects/demo");
        assert_eq!(parent_dir("/effect.wasm"), "");
        assert_eq!(parent_dir("effect.wasm"), "");
    }

    #[test]
    fn base_name_returns_the_final_component() {
        assert_eq!(base_name("/effects/demo/effect.wasm"), "effect.wasm");
        assert_eq!(base_name("effect.wasm"), "effect.wasm");
    }
}

fn type_label(ty: &FieldType) -> String {
    match ty {
        FieldType::Bool => "Bool".to_string(),
        FieldType::U8 => "u8".to_string(),
        FieldType::I8 => "i8".to_string(),
        FieldType::U16 => "u16".to_string(),
        FieldType::I16 => "i16".to_string(),
        FieldType::U32 => "u32".to_string(),
        FieldType::I32 => "i32".to_string(),
        FieldType::F32 => "f32".to_string(),
        FieldType::Rgb8 => "RGB8".to_string(),
        FieldType::Utf8 { max_bytes } => format!("UTF-8 ({max_bytes} B max)"),
        FieldType::Bytes { len } => format!("Bytes ({len} B)"),
        FieldType::Enum { .. } => "Enum (u8)".to_string(),
    }
}

#[component]
fn BufferFields(
    descriptors: Vec<FieldDescriptor>,
    buffer: LocalSignal<Vec<u8>>,
    error: RwSignal<Option<String>>,
) -> impl IntoView {
    let indexed: Vec<(usize, FieldDescriptor)> = descriptors.into_iter().enumerate().collect();
    view! {
        <table class="dir-table">
            <thead>
                <tr>
                    <th>"Field"</th>
                    <th>"Value"</th>
                    <th>"Type"</th>
                </tr>
            </thead>
            <tbody>
                <For
                    each=move || indexed.clone()
                    key=|(index, _)| *index
                    children=move |(index, field)| {
                        view! { <FieldRow index=index field=field buffer=buffer error=error/> }
                    }
                />
            </tbody>
        </table>
    }
}

#[component]
fn FieldRow(
    index: usize,
    field: FieldDescriptor,
    buffer: LocalSignal<Vec<u8>>,
    error: RwSignal<Option<String>>,
) -> impl IntoView {
    let name = field
        .name()
        .clone()
        .unwrap_or_else(|| format!("Field {}", index + 1));
    let description = field.description().clone();
    let ty_label = type_label(field.ty());
    let ty = field.ty().clone();

    let current = {
        let field = field.clone();
        move || read_field(&buffer.get(), &field, index).ok()
    };

    let commit = move |value: FieldValue| {
        let mut result = Ok(());
        buffer.update(|buf| result = write_field(buf, &field, index, &value));
        match result {
            Ok(()) => error.set(None),
            Err(message) => error.set(Some(message)),
        }
    };

    let value_cell = match ty {
        FieldType::Bool => {
            view! {
                <input
                    type="checkbox"
                    prop:checked=move || matches!(current(), Some(FieldValue::Bool(true)))
                    on:change=move |ev| commit(FieldValue::Bool(event_target_checked(&ev)))
                />
            }
            .into_any()
        }
        FieldType::U8 | FieldType::I8 | FieldType::U16 | FieldType::I16 | FieldType::U32 | FieldType::I32 => {
            view! {
                <input
                    type="number"
                    class="field-input"
                    prop:value=move || match current() {
                        Some(FieldValue::Int(value)) => value.to_string(),
                        _ => String::new(),
                    }
                    on:change=move |ev| {
                        if let Ok(value) = event_target_value(&ev).parse::<i64>() {
                            commit(FieldValue::Int(value));
                        }
                    }
                />
            }
            .into_any()
        }
        FieldType::F32 => {
            view! {
                <input
                    type="number"
                    step="any"
                    class="field-input"
                    prop:value=move || match current() {
                        Some(FieldValue::Float(value)) => value.to_string(),
                        _ => String::new(),
                    }
                    on:change=move |ev| {
                        if let Ok(value) = event_target_value(&ev).parse::<f32>() {
                            commit(FieldValue::Float(value));
                        }
                    }
                />
            }
            .into_any()
        }
        FieldType::Rgb8 => {
            view! {
                <input
                    type="color"
                    prop:value=move || match current() {
                        Some(FieldValue::Rgb(rgb)) => crate::ui::colour::to_hex(rgb.r, rgb.g, rgb.b),
                        _ => "#000000".to_string(),
                    }
                    on:input=move |ev| {
                        if let Some((r, g, b)) = crate::ui::colour::parse_hex(&event_target_value(&ev)) {
                            commit(FieldValue::Rgb(bled_core::RGB8::new(r, g, b)));
                        }
                    }
                />
            }
            .into_any()
        }
        FieldType::Utf8 { .. } => {
            view! {
                <input
                    type="text"
                    class="field-input"
                    prop:value=move || match current() {
                        Some(FieldValue::Text(text)) => text,
                        _ => String::new(),
                    }
                    on:change=move |ev| commit(FieldValue::Text(event_target_value(&ev)))
                />
            }
            .into_any()
        }
        FieldType::Bytes { .. } => {
            view! {
                <input
                    type="text"
                    class="field-input hex-input"
                    prop:value=move || match current() {
                        Some(FieldValue::Bytes(bytes)) => format::bytes_to_hex(&bytes),
                        _ => String::new(),
                    }
                    on:change=move |ev| {
                        match format::hex_to_bytes(&event_target_value(&ev)) {
                            Ok(bytes) => commit(FieldValue::Bytes(bytes)),
                            Err(message) => error.set(Some(message)),
                        }
                    }
                />
            }
            .into_any()
        }
        FieldType::Enum { variants } => {
            let options = variants.clone();
            view! {
                <select
                    class="field-input"
                    prop:value=move || match current() {
                        Some(FieldValue::Enum(value)) => value.to_string(),
                        _ => String::new(),
                    }
                    on:change=move |ev| {
                        if let Ok(value) = event_target_value(&ev).parse::<u8>() {
                            commit(FieldValue::Enum(value));
                        }
                    }
                >
                    {options
                        .iter()
                        .map(|variant| {
                            let value = variant.value().to_string();
                            let label = format!("{} ({})", variant.name(), variant.value());
                            view! { <option value=value.clone()>{label}</option> }
                        })
                        .collect::<Vec<_>>()}
                </select>
            }
            .into_any()
        }
    };

    view! {
        <tr>
            <td>{name}</td>
            <td>{value_cell}</td>
            <td>
                {ty_label}
                {description.map(|text| view! { <div class="card-subtitle">{text}</div> })}
            </td>
        </tr>
    }
}

#[component]
pub fn EffectsPanel(entry: DeviceEntry) -> impl IntoView {
    let device = entry.device;
    let path_input = RwSignal::new(String::new());
    let active_path = RwSignal::new_local(None::<String>);
    let status = RwSignal::new_local(None::<EffectStatus>);
    let manifest = RwSignal::new_local(None::<EffectManifest>);
    let command_buffer = RwSignal::new_local(Vec::<u8>::new());
    let parameter_buffer = RwSignal::new_local(Vec::<u8>::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let preset_name = RwSignal::new(String::new());
    let preset_path = RwSignal::new(String::new());

    let refresh = move || {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };

            if let Ok(value) = device.get_effect_status().await {
                status.set(Some(value));
            }

            match device.get_active_effect().await {
                Ok(Some(path)) => {
                    active_path.set(Some(path.clone()));
                    path_input.set(path);
                }
                Ok(None) => {
                    active_path.set(None);
                    manifest.set(None);
                    command_buffer.set(Vec::new());
                    parameter_buffer.set(Vec::new());
                    busy.set(false);
                    return;
                }
                Err(message) => {
                    error.set(Some(message));
                    busy.set(false);
                    return;
                }
            }

            manifest.set(device.read_effect_manifest().await.ok());

            if let Ok(bytes) = device.read_effect_command().await {
                command_buffer.set(bytes);
            }
            if let Ok(bytes) = device.read_effect_parameters().await {
                parameter_buffer.set(bytes);
            }
            error.set(None);
            busy.set(false);
        });
    };

    Effect::new(move |_| refresh());

    let load = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let path = path_input.get_untracked();
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };
            let result = device.set_active_effect(Some(&path)).await;
            if let Err(message) = result {
                error.set(Some(message));
            }
            busy.set(false);
            refresh();
        });
    };

    let unload = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };
            let result = device.set_active_effect(None).await;
            if let Err(message) = result {
                error.set(Some(message));
            }
            busy.set(false);
            refresh();
        });
    };

    let write_command = move |_| {
        if busy.get_untracked() {
            return;
        }
        let bytes = command_buffer.get_untracked();
        busy.set(true);
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };
            let result = device.write_effect_command(&bytes).await;
            if let Err(message) = result {
                error.set(Some(message));
            }
            busy.set(false);
            refresh();
        });
    };

    let write_parameters = move |_| {
        if busy.get_untracked() {
            return;
        }
        let bytes = parameter_buffer.get_untracked();
        busy.set(true);
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };
            let result = device.write_effect_parameters(&bytes).await;
            if let Err(message) = result {
                error.set(Some(message));
            }
            busy.set(false);
            refresh();
        });
    };

    /// Builds the preset JSON bytes for the active effect,
    /// resolving its module path (following a preset's own `module` field if the active effect is itself a preset)
    /// and using just the module's base name when it sits alongside `target_preset_path`.
    async fn build_preset_bytes(
        device: &mut Device,
        active_path: &str,
        name: &str,
        command: &[u8],
        parameters: &[u8],
        target_preset_path: Option<&str>,
    ) -> Result<Vec<u8>, String> {
        let module_path = resolve_module_path(device, active_path).await?;
        let module_field = match target_preset_path {
            Some(target) if parent_dir(target) == parent_dir(&module_path) => {
                base_name(&module_path)
            }
            Some(_) => &module_path,
            None => base_name(&module_path),
        };
        preset::encode_effect_preset(name, module_field, command, parameters)
    }

    let save_preset = move |_| {
        let Some(active) = active_path.get_untracked() else {
            error.set(Some("Load an effect before saving a preset.".to_string()));
            return;
        };
        let name = preset_name.get_untracked();
        let mut path = preset_path.get_untracked();
        if path.is_empty() {
            path = format!("/{}.json", name.to_lowercase().replace(' ', "-"));
            preset_path.set(path.clone());
        }
        let command = command_buffer.get_untracked();
        let parameters = parameter_buffer.get_untracked();
        busy.set(true);
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };
            let result = build_preset_bytes(
                &mut device,
                &active,
                &name,
                &command,
                &parameters,
                Some(&path),
            )
            .await;
            match result {
                Ok(bytes) => {
                    let write_result = device.write_file(&path, &bytes).await;
                    if let Err(message) = write_result {
                        error.set(Some(message));
                    } else {
                        error.set(None);
                    }
                }
                Err(message) => error.set(Some(message)),
            }
            busy.set(false);
        });
    };

    let copy_preset = move |_| {
        let Some(active) = active_path.get_untracked() else {
            error.set(Some("Load an effect before saving a preset.".to_string()));
            return;
        };
        let name = preset_name.get_untracked();
        let target_path = preset_path.get_untracked();
        let command = command_buffer.get_untracked();
        let parameters = parameter_buffer.get_untracked();
        busy.set(true);
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };
            let target = (!target_path.is_empty()).then_some(target_path.as_str());
            let result =
                build_preset_bytes(&mut device, &active, &name, &command, &parameters, target)
                    .await;
            drop(device);
            match result {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(json) => {
                        if let Some(window) = web_sys::window() {
                            let _ = wasm_bindgen_futures::JsFuture::from(
                                window.navigator().clipboard().write_text(&json),
                            )
                            .await;
                            error.set(None);
                        }
                    }
                    Err(_) => error.set(Some("preset JSON was not valid UTF-8".to_string())),
                },
                Err(message) => error.set(Some(message)),
            }
            busy.set(false);
        });
    };

    view! {
        <section class="card full-width">
            <div class="card-header">
                <h2>"Effects"</h2>
            </div>

            <Show when=move || error.get().is_some()>
                <p class="alert">{move || error.get()}</p>
            </Show>

            <div class="form-row">
                <label class="field" style="flex: 1;">
                    "Effect module or preset path"
                    <input
                        type="text"
                        prop:value=move || path_input.get()
                        on:change=move |ev: Event| path_input.set(event_target_value(&ev))
                    />
                </label>
                <button disabled=busy on:click=load>
                    "Load effect"
                </button>
                <button disabled=busy on:click=unload>
                    "Unload"
                </button>
            </div>

            <p class="card-subtitle">
                {move || match active_path.get() {
                    Some(path) => format!("Active: {path}"),
                    None => "No active effect loaded.".to_string(),
                }}
                " — "
                {move || match status.get() {
                    Some(status) if *status.running() => "Running".to_string(),
                    Some(status) => {
                        match status.failure() {
                            Some(failure) => format!("Failed: {failure:?}"),
                            None => "Stopped".to_string(),
                        }
                    }
                    None => "Unknown".to_string(),
                }} " (last delay: "
                {move || status.get().map(|s| *s.last_delay_ms()).unwrap_or(0)} " ms)"
            </p>

            <div class="effect-buffers">
                <div>
                    <h3>"Command buffer (" {move || command_buffer.get().len()} " bytes)"</h3>
                    {move || match manifest.get() {
                        Some(manifest) if !manifest.command_descriptors().is_empty() => {
                            view! {
                                <BufferFields
                                    descriptors=manifest.command_descriptors().clone()
                                    buffer=command_buffer
                                    error=error
                                />
                                <button disabled=busy on:click=write_command>
                                    "Write command buffer"
                                </button>
                            }
                                .into_any()
                        }
                        _ => view! { <p class="card-subtitle">"No command fields."</p> }.into_any(),
                    }}
                </div>
                <div>
                    <h3>"Parameter buffer (" {move || parameter_buffer.get().len()} " bytes)"</h3>
                    {move || match manifest.get() {
                        Some(manifest) if !manifest.parameter_descriptors().is_empty() => {
                            view! {
                                <BufferFields
                                    descriptors=manifest.parameter_descriptors().clone()
                                    buffer=parameter_buffer
                                    error=error
                                />
                                <button disabled=busy on:click=write_parameters>
                                    "Write parameter buffer"
                                </button>
                            }
                                .into_any()
                        }
                        _ => view! { <p class="card-subtitle">"No parameter fields."</p> }.into_any(),
                    }}
                </div>
            </div>

            <div class="effect-preset-save">
                <h3>"Save as preset"</h3>
                <div class="form-row">
                    <label class="field">
                        "Preset name"
                        <input
                            type="text"
                            maxlength="16"
                            prop:value=move || preset_name.get()
                            on:input=move |ev: Event| preset_name.set(event_target_value(&ev))
                        />
                    </label>
                    <label class="field" style="flex: 1;">
                        "Preset file path on SD card"
                        <input
                            type="text"
                            prop:value=move || preset_path.get()
                            on:input=move |ev: Event| preset_path.set(event_target_value(&ev))
                        />
                    </label>
                    <button disabled=busy on:click=save_preset>
                        "Save preset to SD card"
                    </button>
                    <button disabled=busy on:click=copy_preset>
                        "Copy preset JSON"
                    </button>
                </div>
            </div>
        </section>
    }
}
