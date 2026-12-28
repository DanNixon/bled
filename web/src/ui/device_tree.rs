//! Sidebar tree: device > SD card / effects / playlist / fixtures > fixture > span.

use crate::{
    device::{
        config::DeviceConfig,
        registry::{DeviceEntry, DeviceRegistry, LocalSignal, Selection},
    },
    ui::icons::{PlugIcon, UnplugIcon},
};
use bled_core::config::{Fixture, PixelSpan};
use leptos::{ev::MouseEvent, prelude::*};
use std::rc::Rc;

#[component]
pub fn DeviceTree() -> impl IntoView {
    let registry = expect_context::<DeviceRegistry>();

    view! {
        <nav class="tree" aria-label="Devices">
            <div class="tree-header">
                <h2 class="tree-heading">"Devices"</h2>
                <ConnectMenu/>
            </div>
            <Show
                when=move || !registry.devices.get().is_empty()
                fallback=|| view! { <p class="tree-empty">"No devices connected."</p> }
            >
                <ul class="tree-root">
                    <For
                        each=move || registry.devices.get()
                        key=|entry| entry.id.clone()
                        children=move |entry| view! { <DeviceNode entry=entry/> }
                    />
                </ul>
            </Show>
        </nav>
    }
}

/// A plug-icon trigger, next to the "Devices" heading, that reveals a dropdown with the three ways to connect a device
/// (hovering shows it, as does clicking it, which keeps it open after the pointer leaves - useful on touch screens).
#[component]
fn ConnectMenu() -> impl IntoView {
    let registry = expect_context::<DeviceRegistry>();
    let open = RwSignal::new(false);

    let connect_ble = move |_| {
        open.set(false);
        leptos::task::spawn_local(async move {
            let _ = registry.connect_ble().await;
        });
    };
    let connect_serial = move |_| {
        open.set(false);
        leptos::task::spawn_local(async move {
            let _ = registry.connect_serial().await;
        });
    };
    let connect_simulator = move |_| {
        open.set(false);
        leptos::task::spawn_local(async move {
            let _ = registry.connect_simulator().await;
        });
    };

    view! {
        <div class="connect-menu" class:open=open>
            <button
                class="connect-menu-trigger"
                title="Connect a device"
                on:click=move |_| open.update(|value| *value = !*value)
            >
                <PlugIcon/>
            </button>
            <ul class="connect-menu-list">
                <li>
                    <button on:click=connect_ble disabled=!DeviceRegistry::is_ble_supported()>
                        "Connect BLE"
                    </button>
                </li>
                <li>
                    <button on:click=connect_serial disabled=!DeviceRegistry::is_serial_supported()>
                        "Connect USB Serial"
                    </button>
                </li>
                <li>
                    <button on:click=connect_simulator>"Start Simulator"</button>
                </li>
            </ul>
        </div>
    }
}

/// A tree row: a selectable label, with an optional expand/collapse toggle and trailing `actions`.
/// Indentation and the connecting guide line come from the nested `.tree-children` list this row's children (if any) are rendered in.
#[component]
fn TreeRow(
    label: Signal<String>,
    selected: Signal<bool>,
    on_select: impl Fn() + 'static,
    #[prop(optional)] actions: Option<AnyView>,
    #[prop(optional)] expanded: Option<RwSignal<bool>>,
) -> impl IntoView {
    let toggle = expanded.map(|expanded| {
        view! {
            <button
                class="tree-toggle"
                title="Expand/collapse"
                on:click=move |ev: MouseEvent| {
                    ev.stop_propagation();
                    expanded.update(|value| *value = !*value);
                }
            >
                {move || if expanded.get() { "▾" } else { "▸" }}
            </button>
        }
        .into_any()
    });

    view! {
        <div class="tree-row" class:selected=selected>
            <span class="tree-toggle-slot">{toggle}</span>
            <button class="tree-label" on:click=move |_| on_select()>
                {move || label.get()}
            </button>
            {actions}
        </div>
    }
}

#[component]
fn DeviceNode(entry: DeviceEntry) -> impl IntoView {
    let registry = expect_context::<DeviceRegistry>();
    let id = entry.id.clone();
    let expanded = RwSignal::new(true);

    let label = {
        let name = entry.name;
        Signal::derive(move || name.get())
    };
    let selected = {
        let id = id.clone();
        Signal::derive(move || {
            registry.selection.get().is_some_and(
                |selection| matches!(selection, Selection::Device { device_id } if device_id == id),
            )
        })
    };
    let on_select = {
        let id = id.clone();
        move || {
            registry.select(Selection::Device {
                device_id: id.clone(),
            })
        }
    };
    let disconnect_id = id.clone();
    let simulator_id = id.clone();
    let is_simulated = entry.is_simulated;
    let actions = view! {
        <button
            class="tree-action"
            title="Disconnect"
            on:click=move |_| registry.disconnect(&disconnect_id)
        >
            <UnplugIcon/>
        </button>
    }
    .into_any();

    view! {
        <li>
            <TreeRow label=label selected=selected on_select=on_select actions=actions expanded=expanded/>
            <ul class="tree-children" class:tree-collapsed=move || !expanded.get()>
                <Show when=move || is_simulated>
                    <StaticNode
                        label="Simulator".to_string()
                        selection=Selection::Simulator { device_id: simulator_id.clone() }
                    />
                </Show>
                <StaticNode
                    label="SD card".to_string()
                    selection=Selection::SdCard { device_id: id.clone() }
                />
                <StaticNode
                    label="Effects".to_string()
                    selection=Selection::Effect { device_id: id.clone() }
                />
                <StaticNode
                    label="Playlist".to_string()
                    selection=Selection::Playlist { device_id: id.clone() }
                />
                <FixturesNode device_id=id config=entry.config/>
            </ul>
        </li>
    }
}

/// A fixed, always-present child node (SD card / Effects / Playlist).
#[component]
fn StaticNode(label: String, selection: Selection) -> impl IntoView {
    let registry = expect_context::<DeviceRegistry>();
    let label_signal = Signal::derive(move || label.clone());
    let selected = {
        let selection = selection.clone();
        Signal::derive(move || registry.selection.get().as_ref() == Some(&selection))
    };
    let on_select = move || registry.select(selection.clone());

    view! {
        <li>
            <TreeRow label=label_signal selected=selected on_select=on_select/>
        </li>
    }
}

type IndexedFixture = (usize, Fixture);
type IndexedSpan = (usize, PixelSpan);

/// `<For>` only adds/removes rows when a key disappears or appears;
/// it never re-invokes `children` for a key that persists across a list update,
/// so a fixture at the same index would otherwise keep showing stale data forever after a fixture reload
/// (e.g. "Reload Fixtures", uploading a new `/fixtures.json`, or the simulator applying a fixture preset).
/// Every reload replaces `config` with a freshly-allocated `Rc`,
/// so folding its pointer into the key forces a full, fresh re-render whenever that happens,
/// while staying stable across unrelated re-renders in between.
fn config_generation(config: &Rc<DeviceConfig>) -> usize {
    Rc::as_ptr(config) as usize
}

fn indexed_fixtures(
    config: &LocalSignal<Option<Rc<DeviceConfig>>>,
) -> Vec<(usize, IndexedFixture)> {
    config.get().map_or_else(Vec::new, |config| {
        let generation = config_generation(&config);
        let fixtures: Vec<Fixture> = config.fixtures().as_slice().to_vec();
        fixtures
            .into_iter()
            .enumerate()
            .map(|indexed| (generation, indexed))
            .collect()
    })
}

fn indexed_spans(fixture: &Fixture) -> Vec<IndexedSpan> {
    let spans: Vec<PixelSpan> = fixture.spans().clone().into_iter().collect();
    spans.into_iter().enumerate().collect()
}

/// A collapsible group node holding every configured fixture.
#[component]
fn FixturesNode(device_id: String, config: LocalSignal<Option<Rc<DeviceConfig>>>) -> impl IntoView {
    let expanded = RwSignal::new(true);
    let label = Signal::derive(|| "Fixtures".to_string());
    let selected = Signal::derive(|| false);
    let fixtures = move || indexed_fixtures(&config);

    view! {
        <li>
            <TreeRow label=label selected=selected on_select=move || expanded.update(|value| *value = !*value) expanded=expanded/>
            <ul class="tree-children" class:tree-collapsed=move || !expanded.get()>
                <For
                    each=fixtures
                    key=|(generation, (index, _))| (*generation, *index)
                    children=move |(_, (index, fixture))| {
                        view! { <FixtureNode device_id=device_id.clone() index=index fixture=fixture/> }
                    }
                />
            </ul>
        </li>
    }
}

#[component]
fn FixtureNode(device_id: String, index: usize, fixture: Fixture) -> impl IntoView {
    let registry = expect_context::<DeviceRegistry>();
    let expanded = RwSignal::new(true);
    let label = Signal::derive({
        let name = fixture.name().to_string();
        move || name.clone()
    });
    let selection = Selection::Fixture {
        device_id: device_id.clone(),
        fixture: index,
    };
    let selected = {
        let selection = selection.clone();
        Signal::derive(move || registry.selection.get().as_ref() == Some(&selection))
    };
    let on_select = {
        let selection = selection.clone();
        move || registry.select(selection.clone())
    };

    let spans = move || indexed_spans(&fixture);

    view! {
        <li>
            <TreeRow label=label selected=selected on_select=on_select expanded=expanded/>
            <ul class="tree-children" class:tree-collapsed=move || !expanded.get()>
                <For
                    each=spans
                    key=|(span_index, _)| *span_index
                    children={
                        let device_id = device_id.clone();
                        move |(span_index, span)| {
                            view! {
                                <SpanNode
                                    device_id=device_id.clone()
                                    fixture=index
                                    span_index=span_index
                                    span=span
                                />
                            }
                        }
                    }
                />
            </ul>
        </li>
    }
}

#[component]
fn SpanNode(
    device_id: String,
    fixture: usize,
    span_index: usize,
    span: PixelSpan,
) -> impl IntoView {
    let registry = expect_context::<DeviceRegistry>();
    let label = Signal::derive({
        let name = span.name().to_string();
        move || name.clone()
    });
    let selection = Selection::Span {
        device_id,
        fixture,
        span: span_index,
    };
    let selected = {
        let selection = selection.clone();
        Signal::derive(move || registry.selection.get().as_ref() == Some(&selection))
    };
    let on_select = move || registry.select(selection.clone());

    view! { <li><TreeRow label=label selected=selected on_select=on_select/></li> }
}
