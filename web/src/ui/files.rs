//! SD card file management: directory browser and a staged file editor.

use crate::{
    device::registry::DeviceEntry,
    format,
    ui::{disk_io, modal::ConfirmModal},
    zip,
};
use bled_core::api::{DirEntry, DirEntryType};
use leptos::{ev::Event, prelude::*};

fn join_path(dir: &str, name: &str) -> String {
    format!(
        "{}/{}",
        dir.trim_end_matches('/'),
        name.trim_start_matches('/')
    )
}

fn parent_dir(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(index) => trimmed[..index].to_string(),
    }
}

#[component]
pub fn FilesPanel(entry: DeviceEntry) -> impl IntoView {
    let device = entry.device;
    let dir_path = RwSignal::new("/".to_string());
    let entries = RwSignal::new_local(Vec::<DirEntry>::new());
    // Bumped on every successful listing so the table's `<For>` keys change and rows are rebuilt fresh:
    // `<For>` never re-invokes `children` for a key that persists, and each row captures its path/size at creation,
    // so navigating between two directories with same-named files would otherwise reuse the stale rows (and act on the previous directory's paths).
    // Same trick as the device tree's fixtures.
    let listing_generation = RwSignal::new_local(0u64);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let remote_path = RwSignal::new("/fixtures.json".to_string());
    let staged_data = RwSignal::new_local(Vec::<u8>::new());
    let staged_name = RwSignal::new(String::new());
    let is_hex_view = RwSignal::new(false);
    let zip_target_dir = RwSignal::new("/".to_string());
    let delete_target = RwSignal::new(None::<(String, bool)>);
    let show_delete_confirm = RwSignal::new(false);
    let delete_message = Signal::derive(move || match delete_target.get() {
        Some((path, true)) => {
            format!("Are you sure you want to delete directory \"{path}\" and all of its contents?")
        }
        Some((path, false)) => format!("Are you sure you want to delete \"{path}\"?"),
        None => String::new(),
    });

    let list_directory = move || {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let path = dir_path.get_untracked();
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };
            let result = device.list_directory(&path).await;
            match result {
                Ok(mut listed) => {
                    listed.sort_by(|a, b| {
                        let a_dir = matches!(a.kind(), DirEntryType::Directory);
                        let b_dir = matches!(b.kind(), DirEntryType::Directory);
                        b_dir
                            .cmp(&a_dir)
                            .then_with(|| a.name().as_str().cmp(b.name().as_str()))
                    });
                    entries.set(listed);
                    listing_generation.update(|generation| *generation += 1);
                    error.set(None);
                }
                Err(message) => error.set(Some(message)),
            }
            busy.set(false);
        });
    };

    Effect::new(move |_| list_directory());

    let read_into_staging = move |path: String| {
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
            let result = device.read_file(&path).await;
            match result {
                Ok(bytes) => {
                    staged_data.set(bytes);
                    staged_name.set(path.rsplit('/').next().unwrap_or(&path).to_string());
                    is_hex_view.set(false);
                    remote_path.set(path);
                    error.set(None);
                }
                Err(message) => error.set(Some(message)),
            }
            busy.set(false);
        });
    };

    let write_staged = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let path = remote_path.get_untracked();
        let bytes = staged_data.get_untracked();
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };
            let result = device.write_file(&path, &bytes).await;
            if let Err(message) = result {
                error.set(Some(message));
            }
            // `list_directory` bails out while `busy` is set, so clear it first.
            busy.set(false);
            list_directory();
        });
    };

    let load_from_disk = move |ev: Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let Some(file) = input.files().and_then(|files| files.get(0)) else {
            return;
        };
        let name = file.name();
        leptos::task::spawn_local(async move {
            match disk_io::read_file(&file).await {
                Ok(bytes) => {
                    staged_data.set(bytes);
                    staged_name.set(name.clone());
                    remote_path.set(format!("/{name}"));
                    is_hex_view.set(false);
                    error.set(None);
                }
                Err(message) => error.set(Some(message)),
            }
        });
        input.set_value("");
    };

    let save_to_disk = move |_| {
        let data = staged_data.get_untracked();
        if data.is_empty() {
            return;
        }
        let name = staged_name.get_untracked();
        let filename = if name.is_empty() {
            remote_path
                .get_untracked()
                .rsplit('/')
                .next()
                .unwrap_or("staged_file.bin")
                .to_string()
        } else {
            name
        };
        if let Err(message) = disk_io::save_file(&filename, &data) {
            error.set(Some(message));
        }
    };

    let clear_staging = move |_| {
        staged_data.set(Vec::new());
        staged_name.set(String::new());
        is_hex_view.set(false);
    };

    let upload_zip = move |ev: Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let Some(file) = input.files().and_then(|files| files.get(0)) else {
            return;
        };
        let target_dir = zip_target_dir.get_untracked();
        busy.set(true);
        leptos::task::spawn_local(async move {
            let result: Result<(), String> = async {
                let bytes = disk_io::read_file(&file).await?;
                let normalized = zip::normalize_target_dir(&target_dir)?;
                let archive_entries = zip::extract(&bytes, &normalized)?;
                let device_rc = device.get_untracked();
                let Ok(mut device) = device_rc.try_borrow_mut() else {
                    return Err("Device is busy; try again.".to_string());
                };
                for zip_entry in &archive_entries {
                    device.write_file(&zip_entry.path, &zip_entry.data).await?;
                }
                Ok(())
            }
            .await;
            if let Err(message) = result {
                error.set(Some(message));
            }
            // `list_directory` bails out while `busy` is set, so clear it first.
            busy.set(false);
            list_directory();
        });
        input.set_value("");
    };

    let confirm_delete = UnsyncCallback::new(move |()| {
        let Some((path, is_dir)) = delete_target.get_untracked() else {
            return;
        };
        busy.set(true);
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };
            let result = if is_dir {
                device_ref.delete_directory(&path).await
            } else {
                device_ref.delete_file(&path).await
            };
            drop(device_ref);
            if let Err(message) = result {
                error.set(Some(message));
            }
            // `list_directory` bails out while `busy` is set, so clear it first.
            busy.set(false);
            list_directory();
        });
    });

    let load_effect = move |path: String| {
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                return;
            };
            if let Err(message) = device.set_active_effect(Some(&path)).await {
                error.set(Some(message));
            }
        });
    };
    let load_playlist = move |path: String| {
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                return;
            };
            if let Err(message) = device.set_active_playlist(Some(&path)).await {
                error.set(Some(message));
            }
        });
    };

    let is_valid_utf8 = move || core::str::from_utf8(&staged_data.get()).is_ok();
    let show_hex = move || is_hex_view.get() || !is_valid_utf8();

    view! {
        <section class="card full-width">
            <div class="card-header">
                <h2>"File Management"</h2>
                <button disabled=busy on:click=move |_| list_directory()>
                    "Refresh"
                </button>
            </div>

            <Show when=move || error.get().is_some()>
                <p class="alert">{move || error.get()}</p>
            </Show>

            <div class="form-row">
                <label class="field">
                    "Directory"
                    <input
                        type="text"
                        prop:value=move || dir_path.get()
                        on:change=move |ev: Event| {
                            dir_path.set(event_target_value(&ev));
                            list_directory();
                        }
                    />
                </label>
                <button on:click=move |_| {
                    dir_path.update(|path| *path = parent_dir(path));
                    list_directory();
                }>"Up"</button>
            </div>

            <div class="dir-table-wrap">
                <table class="dir-table">
                    <thead>
                        <tr>
                            <th>"Name"</th>
                            <th>"Size"</th>
                            <th>"Actions"</th>
                        </tr>
                    </thead>
                    <tbody>
                        <For
                            each=move || {
                                let generation = listing_generation.get();
                                entries
                                    .get()
                                    .into_iter()
                                    .map(|entry| (generation, entry))
                                    .collect::<Vec<_>>()
                            }
                            key=|(generation, entry)| {
                                (*generation, entry.name().as_str().to_string())
                            }
                            children=move |(_, dir_entry)| {
                                let name = dir_entry.name().as_str().to_string();
                                let is_dir = matches!(dir_entry.kind(), DirEntryType::Directory);
                                let size = match dir_entry.kind() {
                                    DirEntryType::File { size } => format::bytes(*size),
                                    DirEntryType::Directory => "—".to_string(),
                                };
                                let full_path = join_path(&dir_path.get_untracked(), &name);
                                let lower = name.to_lowercase();
                                let open_path = full_path.clone();
                                view! {
                                    <tr>
                                        <td>
                                            <button
                                                class="dir-row-name"
                                                on:click=move |_| {
                                                    if is_dir {
                                                        dir_path.set(open_path.clone());
                                                        list_directory();
                                                    } else {
                                                        remote_path.set(open_path.clone());
                                                    }
                                                }
                                            >
                                                {if is_dir { format!("📁 {name}") } else { format!("📄 {name}") }}
                                            </button>
                                        </td>
                                        <td>{size}</td>
                                        <td class="dir-actions">
                                            {(!is_dir)
                                                .then(|| {
                                                    let path = full_path.clone();
                                                    view! {
                                                        <button on:click=move |_| read_into_staging(
                                                            path.clone(),
                                                        )>"Read"</button>
                                                    }
                                                })}
                                            {lower
                                                .ends_with(".wasm")
                                                .then(|| {
                                                    let path = full_path.clone();
                                                    view! {
                                                        <button on:click=move |_| load_effect(
                                                            path.clone(),
                                                        )>"Load effect"</button>
                                                    }
                                                })}
                                            {(lower.ends_with(".json") && !is_dir)
                                                .then(|| {
                                                    let preset_path = full_path.clone();
                                                    let playlist_path = full_path.clone();
                                                    view! {
                                                        <button on:click=move |_| load_effect(
                                                            preset_path.clone(),
                                                        )>"Load preset"</button>
                                                        <button on:click=move |_| load_playlist(
                                                            playlist_path.clone(),
                                                        )>"Load playlist"</button>
                                                    }
                                                })}
                                            <button
                                                class="btn-danger"
                                                on:click=move |_| {
                                                    delete_target.set(Some((full_path.clone(), is_dir)));
                                                    show_delete_confirm.set(true);
                                                }
                                            >
                                                "Delete"
                                            </button>
                                        </td>
                                    </tr>
                                }
                            }
                        />
                    </tbody>
                </table>
            </div>

            <div class="form-row" style="margin-top: 1rem;">
                <label class="field" style="flex: 1;">
                    "ZIP extract directory on device"
                    <input
                        type="text"
                        prop:value=move || zip_target_dir.get()
                        on:change=move |ev: Event| zip_target_dir.set(event_target_value(&ev))
                    />
                </label>
                <label class="button-label">
                    "Upload ZIP Archive"
                    <input
                        type="file"
                        accept=".zip,application/zip"
                        style="display:none"
                        on:change=upload_zip
                    />
                </label>
            </div>

            <div class="form-row" style="margin-top: 1rem;">
                <label class="field" style="flex: 1;">
                    "Remote path"
                    <input
                        type="text"
                        prop:value=move || remote_path.get()
                        on:change=move |ev: Event| remote_path.set(event_target_value(&ev))
                    />
                </label>
                <button
                    disabled=busy
                    on:click=move |_| read_into_staging(remote_path.get_untracked())
                >
                    "Read from Device"
                </button>
                <button disabled=busy on:click=write_staged>
                    "Write to Device"
                </button>
            </div>

            <div class="editor-container">
                <div class="editor-meta">
                    "Staged: " <strong>{move || {
                        let name = staged_name.get();
                        if name.is_empty() { "<Empty>".to_string() } else { name }
                    }}</strong>
                    " — " {move || format::bytes(staged_data.get().len() as u64)}
                    " — " {move || if is_valid_utf8() { "Text (UTF-8)" } else { "Binary" }}
                </div>
                <div class="form-row">
                    <label class="button-label">
                        "Load from Disk"
                        <input type="file" style="display:none" on:change=load_from_disk/>
                    </label>
                    <button disabled=move || staged_data.get().is_empty() on:click=save_to_disk>
                        "Save to Disk"
                    </button>
                    <button on:click=clear_staging>"Clear Buffer"</button>
                    <button
                        disabled=move || !is_valid_utf8()
                        on:click=move |_| is_hex_view.update(|v| *v = !*v)
                    >
                        {move || if show_hex() { "View Text" } else { "View Hex" }}
                    </button>
                </div>
                <Show
                    when=move || !show_hex()
                    fallback=move || {
                        view! {
                            <pre class="code-editor hex-view">
                                {move || format::hex_dump(&staged_data.get(), 8192)}
                            </pre>
                        }
                    }
                >
                    <textarea
                        class="code-editor"
                        prop:value=move || String::from_utf8_lossy(&staged_data.get()).into_owned()
                        on:input=move |ev: Event| staged_data.set(event_target_value(&ev).into_bytes())
                    ></textarea>
                </Show>
            </div>
        </section>

        <ConfirmModal
            show=show_delete_confirm
            title="Delete?"
            message=delete_message
            on_confirm=confirm_delete
        />
    }
}
