//! Playlist panel: view the active in-memory playlist, load or unload a playlist file.

use crate::device::registry::DeviceEntry;
use bled_core::{
    api::ActivePlaylistInfo,
    effect::{EffectPlaylistEntry, NextPlaylistEntryAction},
};
use core::time::Duration;
use leptos::{ev::Event, prelude::*};

fn format_duration(duration: Option<Duration>) -> String {
    match duration {
        None => "Indefinite".to_string(),
        Some(duration) => {
            let ms = duration.as_millis();
            if ms >= 1000 && ms % 1000 == 0 {
                format!("{}s ({ms} ms)", ms / 1000)
            } else {
                format!("{ms} ms")
            }
        }
    }
}

fn format_after(after: NextPlaylistEntryAction) -> String {
    match after {
        NextPlaylistEntryAction::Shift(offset) if offset >= 0 => format!("Shift (+{offset})"),
        NextPlaylistEntryAction::Shift(offset) => format!("Shift ({offset})"),
        NextPlaylistEntryAction::Random => "Random".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_duration_shows_indefinite_for_none() {
        assert_eq!(format_duration(None), "Indefinite");
    }

    #[test]
    fn format_duration_shows_seconds_for_whole_second_values() {
        assert_eq!(
            format_duration(Some(Duration::from_millis(15000))),
            "15s (15000 ms)"
        );
    }

    #[test]
    fn format_duration_shows_milliseconds_otherwise() {
        assert_eq!(
            format_duration(Some(Duration::from_millis(1500))),
            "1500 ms"
        );
        assert_eq!(format_duration(Some(Duration::from_millis(500))), "500 ms");
    }

    #[test]
    fn format_after_describes_shift_and_random() {
        assert_eq!(
            format_after(NextPlaylistEntryAction::Shift(1)),
            "Shift (+1)"
        );
        assert_eq!(
            format_after(NextPlaylistEntryAction::Shift(-1)),
            "Shift (-1)"
        );
        assert_eq!(
            format_after(NextPlaylistEntryAction::Shift(0)),
            "Shift (+0)"
        );
        assert_eq!(format_after(NextPlaylistEntryAction::Random), "Random");
    }
}

/// Pairs every entry with the generation of the list it came from, so the table's `<For>` can key on both.
/// `<For>` never re-invokes `children` for a key that persists across a list update,
/// and each row captures its entry's contents at creation,
/// so an index-only key would keep showing the previous playlist's rows when a new playlist of the same length is loaded.
/// Bumping the generation on every replacement forces a full, fresh re-render (the same trick as the device tree's fixture rows).
fn indexed_entries(
    entries: &RwSignal<Vec<EffectPlaylistEntry>, LocalStorage>,
    generation: u64,
) -> Vec<(u64, (usize, EffectPlaylistEntry))> {
    entries
        .get()
        .into_iter()
        .enumerate()
        .map(|indexed| (generation, indexed))
        .collect()
}

#[component]
pub fn PlaylistPanel(entry: DeviceEntry) -> impl IntoView {
    let device = entry.device;
    let path_input = RwSignal::new("/playlist.json".to_string());
    let active_info = RwSignal::new_local(None::<ActivePlaylistInfo>);
    let entries = RwSignal::new_local(Vec::<EffectPlaylistEntry>::new());
    let entries_generation = RwSignal::new_local(0u64);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    // Replacing `entries` must always bump its generation in lockstep,
    // so the table's `<For>` treats every new list as fresh rows.
    let set_entries = move |playlist: Vec<EffectPlaylistEntry>| {
        entries.set(playlist);
        entries_generation.update(|generation| *generation += 1);
    };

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
            let info_result = device.get_active_playlist().await;
            match info_result {
                Ok(Some(info)) => {
                    path_input.set(info.path().as_str().to_string());
                    active_info.set(Some(info));
                    let playlist_result = device.read_playlist().await;
                    match playlist_result {
                        Ok(playlist) => {
                            set_entries(playlist);
                            error.set(None);
                        }
                        Err(message) => error.set(Some(message)),
                    }
                }
                Ok(None) => {
                    active_info.set(None);
                    set_entries(Vec::new());
                    error.set(None);
                }
                Err(message) => error.set(Some(message)),
            }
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
            let result = device.set_active_playlist(Some(&path)).await;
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
            let result = device.set_active_playlist(None).await;
            if let Err(message) = result {
                error.set(Some(message));
            }
            busy.set(false);
            refresh();
        });
    };

    view! {
        <section class="card full-width">
            <div class="card-header">
                <h2>"Playlist"</h2>
            </div>

            <Show when=move || error.get().is_some()>
                <p class="alert">{move || error.get()}</p>
            </Show>

            <div class="form-row">
                <label class="field" style="flex: 1;">
                    "Playlist file path"
                    <input
                        type="text"
                        prop:value=move || path_input.get()
                        on:change=move |ev: Event| path_input.set(event_target_value(&ev))
                    />
                </label>
                <button disabled=busy on:click=load>
                    "Load playlist"
                </button>
                <button disabled=busy on:click=unload>
                    "Unload"
                </button>
            </div>

            <p class="card-subtitle">
                {move || match active_info.get() {
                    Some(info) => {
                        let position = info
                            .position()
                            .map(|p| format!("entry #{p}"))
                            .unwrap_or_else(|| "empty".to_string());
                        format!("Active: {} ({position})", info.path())
                    }
                    None => "No active playlist loaded.".to_string(),
                }}
            </p>

            <table class="dir-table">
                <thead>
                    <tr>
                        <th>"#"</th>
                        <th>"Path"</th>
                        <th>"Duration"</th>
                        <th>"After"</th>
                    </tr>
                </thead>
                <tbody>
                    <For
                        each=move || indexed_entries(&entries, entries_generation.get())
                        key=|(generation, (index, _))| (*generation, *index)
                        children=move |(_, (index, playlist_entry))| {
                            let active = move || {
                                active_info.get().and_then(|i| *i.position()) == Some(index as u8)
                            };
                            view! {
                                <tr>
                                    <td>
                                        {index}
                                        {move || if active() { " \u{25b6}" } else { "" }}
                                    </td>
                                    <td>{playlist_entry.path().to_string()}</td>
                                    <td>{format_duration(*playlist_entry.duration())}</td>
                                    <td>{format_after(*playlist_entry.after())}</td>
                                </tr>
                            }
                        }
                    />
                </tbody>
            </table>
        </section>
    }
}
