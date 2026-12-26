//! Root application component.

use crate::device::registry::DeviceRegistry;
use leptos::prelude::*;

/// Root component, mounted directly to `<body>`.
#[component]
pub fn App() -> impl IntoView {
    provide_context(DeviceRegistry::new());

    view! {
        <Header/>
        <main class="app-main">
            <DeviceList/>
        </main>
    }
}

#[component]
fn Header() -> impl IntoView {
    let registry = expect_context::<DeviceRegistry>();
    let error = RwSignal::new(None::<String>);

    let connect_ble = move |_| {
        leptos::task::spawn_local(async move {
            if let Err(message) = registry.connect_ble().await {
                error.set(Some(message));
            }
        });
    };
    let connect_serial = move |_| {
        leptos::task::spawn_local(async move {
            if let Err(message) = registry.connect_serial().await {
                error.set(Some(message));
            }
        });
    };

    view! {
        <header class="app-header">
            <h1>"BLED"</h1>
            <p>"Configuration and control of BLED LED controllers."</p>
            <div class="conn-group">
                <button on:click=connect_ble disabled=!DeviceRegistry::is_ble_supported()>
                    "Connect BLE"
                </button>
                <button on:click=connect_serial disabled=!DeviceRegistry::is_serial_supported()>
                    "Connect USB Serial"
                </button>
            </div>
            <Show when=move || error.get().is_some()>
                <p class="error">{move || error.get()}</p>
            </Show>
        </header>
    }
}

#[component]
fn DeviceList() -> impl IntoView {
    let registry = expect_context::<DeviceRegistry>();

    view! {
        <ul class="device-list">
            <For
                each=move || registry.devices.get()
                key=|entry| entry.id.clone()
                children=move |entry| {
                    let id = entry.id.clone();
                    let name = entry.name;
                    let config = entry.config;
                    let config_error = entry.config_error;
                    view! {
                        <li class="device-item">
                            <span class="device-name">{move || name.get()}</span>
                            <span class="device-status">
                                {move || match (config.get(), config_error.get()) {
                                    (Some(config), _) => {
                                        format!("{} fixture(s)", config.fixtures().as_slice().len())
                                    }
                                    (None, Some(error)) => format!("config error: {error}"),
                                    (None, None) => "loading…".to_string(),
                                }}
                            </span>
                            <button on:click=move |_| registry.disconnect(&id)>"Disconnect"</button>
                        </li>
                    }
                }
            />
        </ul>
    }
}
