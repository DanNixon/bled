//! Main content panel: shows a view appropriate to the current tree selection.

use crate::{
    device::registry::{DeviceRegistry, Selection},
    ui::{
        device_info::DeviceInfoPanel,
        effects::EffectsPanel,
        files::FilesPanel,
        pixels::{PixelTarget, PixelsPanel},
        playlist::PlaylistPanel,
        simulator::SimulatorPanel,
    },
};
use leptos::prelude::*;

#[component]
pub fn MainPanel() -> impl IntoView {
    let registry = expect_context::<DeviceRegistry>();

    let selected_device = move || {
        // Resolve the entry without tracking the device list:
        // connecting or disconnecting an unrelated device would otherwise remount the panel below and wipe its local state (e.g. staged file edits).
        // Removing the selected device clears the selection, which re-runs this closure on its own.
        let device_id = registry.selection.get()?.device_id().to_string();
        registry
            .devices
            .with_untracked(|devices| devices.iter().find(|entry| entry.id == device_id).cloned())
    };

    view! {
        <section class="app-main-panel">
            {move || match (registry.selection.get(), selected_device()) {
                (Some(Selection::Device { .. }), Some(entry)) => {
                    view! { <DeviceInfoPanel entry=entry/> }.into_any()
                }
                (Some(Selection::Simulator { .. }), Some(entry)) => {
                    view! { <SimulatorPanel entry=entry/> }.into_any()
                }
                (Some(Selection::SdCard { .. }), Some(entry)) => {
                    view! { <FilesPanel entry=entry/> }.into_any()
                }
                (Some(Selection::Effect { .. }), Some(entry)) => {
                    view! { <EffectsPanel entry=entry/> }.into_any()
                }
                (Some(Selection::Playlist { .. }), Some(entry)) => {
                    view! { <PlaylistPanel entry=entry/> }.into_any()
                }
                (
                    Some(selection @ (Selection::Fixture { .. } | Selection::Span { .. })),
                    Some(entry),
                ) => {
                    match entry.config.get().and_then(|config| PixelTarget::from_selection(&selection, &config)) {
                        Some(target) => view! { <PixelsPanel device=entry.device target=target/> }.into_any(),
                        None => match entry.config_error.get() {
                            Some(error) => view! { <p class="alert">{error}</p> }.into_any(),
                            None => {
                                view! { <p class="panel-placeholder">"Loading fixture configuration…"</p> }
                                    .into_any()
                            }
                        },
                    }
                }
                _ => {
                    view! {
                        <p class="panel-placeholder">
                            "Connect a device or select one in the tree to get started."
                        </p>
                    }
                        .into_any()
                }
            }}
        </section>
    }
}
