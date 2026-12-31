//! Device info panel: firmware/API versions, boot reason, uptime, battery status, and device actions (refresh, reload fixtures, reboot).

use crate::{device::registry::DeviceEntry, format, ui::modal::ConfirmModal};
use bled_core::{
    api::DeviceInfo,
    power_management::{BatteryState, BatteryStatusResponse},
};
use leptos::prelude::*;

#[component]
pub fn DeviceInfoPanel(entry: DeviceEntry) -> impl IntoView {
    let info = RwSignal::new_local(None::<DeviceInfo>);
    let battery = RwSignal::new_local(None::<BatteryStatusResponse>);
    let error = RwSignal::new_local(None::<String>);
    let busy = RwSignal::new(false);
    let show_reboot_confirm = RwSignal::new(false);
    let device = entry.device;
    let config = entry.config;
    let config_error = entry.config_error;
    let alert = move || error.get().or_else(|| config_error.get());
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
            let result = device.read_device_info().await;
            match result {
                Ok(value) => {
                    info.set(Some(value));
                    error.set(None);
                }
                Err(message) => error.set(Some(message)),
            }
            // Battery status is optional: devices without a battery monitor,
            // or with no reading yet, report why rather than failing the panel.
            if let Ok(response) = device.read_battery_status().await {
                battery.set(Some(response));
            }
            busy.set(false);
        });
    };

    Effect::new(move |_| refresh());

    let reload_fixtures = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let entry = entry.clone();
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            // If this is a simulated device, its animation loop may briefly hold its own borrow;
            // skip rather than panic (the user can just try again).
            let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                busy.set(false);
                return;
            };
            device_ref.load_config(true).await;
            entry.sync_config(&device_ref);
            error.set(device_ref.config_error().map(str::to_string));
            busy.set(false);
        });
    };

    let reboot = UnsyncCallback::new(move |()| {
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
            if let Err(message) = device.reboot().await {
                error.set(Some(message));
            }
            busy.set(false);
        });
    });

    view! {
        <section class="card">
            <div class="card-header">
                <h2>"Device"</h2>
                <div class="form-row">
                    <button disabled=busy on:click=reload_fixtures>
                        "Reload Fixtures"
                    </button>
                    <button class="btn-danger" disabled=busy on:click=move |_| show_reboot_confirm.set(true)>
                        "Reboot Device"
                    </button>
                </div>
            </div>

            <Show when=move || alert().is_some()>
                <p class="alert">{alert}</p>
            </Show>

            <div class="info-list">
                <InfoBox label="Git Revision" value=Signal::derive(move || {
                    info.get().map(|i| i.git_revision().to_string()).unwrap_or_else(|| "—".to_string())
                })/>
                <InfoBox label="API Version" value=Signal::derive(move || {
                    info.get().map(|i| i.api_version().to_string()).unwrap_or_else(|| "—".to_string())
                })/>
                <InfoBox label="Effect ABI Version" value=Signal::derive(move || {
                    info.get().map(|i| i.effect_abi_version().to_string()).unwrap_or_else(|| "—".to_string())
                })/>
                <InfoBox label="Boot Reason" value=Signal::derive(move || {
                    info.get().map(|i| format!("{:?}", i.boot_reason())).unwrap_or_else(|| "—".to_string())
                })/>
                <InfoBox label="Uptime" value=Signal::derive(move || {
                    info.get().map(|i| format::uptime(*i.uptime_ms())).unwrap_or_else(|| "—".to_string())
                })/>
                <InfoBox label="Battery State" value=Signal::derive(move || {
                    battery.get().map(|b| match b {
                        BatteryStatusResponse::Ok(status) => match status.state() {
                            BatteryState::NotPresent => "Not present",
                            BatteryState::Charging => "Charging",
                            BatteryState::Full => "Full",
                            BatteryState::Discharging => "Discharging",
                        }.to_string(),
                        BatteryStatusResponse::Unknown => "Unknown".to_string(),
                        BatteryStatusResponse::NotSupported => "Not supported".to_string(),
                    }).unwrap_or_else(|| "—".to_string())
                })/>
                <InfoBox label="Battery Charge" value=Signal::derive(move || {
                    battery.get().map(|b| match b {
                        BatteryStatusResponse::Ok(status) => format::percent(*status.state_of_charge().as_ref()),
                        _ => "—".to_string(),
                    }).unwrap_or_else(|| "—".to_string())
                })/>
                <InfoBox label="Battery Voltage" value=Signal::derive(move || {
                    battery.get().map(|b| match b {
                        BatteryStatusResponse::Ok(status) => format::volts(*status.voltage().as_ref()),
                        _ => "—".to_string(),
                    }).unwrap_or_else(|| "—".to_string())
                })/>
                <InfoBox label="Output Channels" value=Signal::derive(move || {
                    info.get().map(|i| i.channel_count().to_string()).unwrap_or_else(|| "—".to_string())
                })/>
                <InfoBox label="Buffer Capacity" value=Signal::derive(move || {
                    info.get().map(|i| format::bytes(*i.led_buffer_capacity())).unwrap_or_else(|| "—".to_string())
                })/>
                <InfoBox label="Buffer Used" value=Signal::derive(move || {
                    let used = config.get().map(|config| config.total_buffer_len() as u64);
                    let capacity = info.get().map(|i| *i.led_buffer_capacity());
                    match (used, capacity) {
                        (Some(used), Some(capacity)) if capacity > 0 => {
                            let percent = used as f64 / capacity as f64 * 100.0;
                            format!("{} / {} ({percent:.1}%)", format::bytes(used), format::bytes(capacity))
                        }
                        (Some(used), _) => format::bytes(used),
                        _ => "—".to_string(),
                    }
                })/>
            </div>
        </section>

        <ConfirmModal
            show=show_reboot_confirm
            title="Reboot device?"
            message="Are you sure you want to reboot this device?"
            on_confirm=reboot
        />
    }
}

#[component]
fn InfoBox(#[prop(into)] label: String, value: Signal<String>) -> impl IntoView {
    view! {
        <div class="info-box">
            <div class="info-box-label">{label}</div>
            <div class="info-box-value">{move || value.get()}</div>
        </div>
    }
}
