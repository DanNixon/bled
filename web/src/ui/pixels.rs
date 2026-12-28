//! LED pixel colour controls for a selected fixture or span.

use crate::{
    device::{config::DeviceConfig, handle::Device, registry::Selection},
    ui::colour,
};
use bled_core::{
    RGB8,
    config::{BrightnessLimit, Fixture, PixelSpan},
};
use leptos::{ev::Event, prelude::*};
use std::{cell::RefCell, rc::Rc};

type DeviceSignal = crate::device::registry::LocalSignal<Rc<RefCell<Device>>>;

/// What the pixel controls are currently addressing.
#[derive(Clone)]
pub enum PixelTarget {
    Fixture {
        fixture_index: usize,
        fixture: Box<Fixture>,
    },
    Span {
        fixture_index: usize,
        span_index: usize,
        fixture_name: String,
        span: PixelSpan,
    },
}

impl PixelTarget {
    /// Resolves the current selection against a device's loaded configuration.
    pub fn from_selection(selection: &Selection, config: &DeviceConfig) -> Option<Self> {
        match selection {
            Selection::Fixture { fixture, .. } => {
                let fixture_data = config.fixtures().as_slice().get(*fixture)?.clone();
                Some(Self::Fixture {
                    fixture_index: *fixture,
                    fixture: Box::new(fixture_data),
                })
            }
            Selection::Span { fixture, span, .. } => {
                let fixture_data = config.fixtures().as_slice().get(*fixture)?;
                let span_data = fixture_data.spans().get(*span)?.clone();
                Some(Self::Span {
                    fixture_index: *fixture,
                    span_index: *span,
                    fixture_name: fixture_data.name().to_string(),
                    span: span_data,
                })
            }
            _ => None,
        }
    }

    fn description(&self) -> String {
        match self {
            Self::Fixture { fixture, .. } => {
                let total: u32 = fixture.spans().iter().map(|span| *span.length()).sum();
                format!("{}: entire fixture ({total} px)", fixture.name())
            }
            Self::Span {
                fixture_name, span, ..
            } => {
                format!(
                    "{} / {} — Ch {}: {}..{} ({} px)",
                    fixture_name,
                    span.name(),
                    span.channel().as_ref(),
                    span.start(),
                    span.end(),
                    span.length()
                )
            }
        }
    }

    fn default_count(&self) -> u32 {
        match self {
            Self::Fixture { fixture, .. } => {
                fixture.spans().iter().map(|span| *span.length()).sum()
            }
            Self::Span { span, .. } => *span.length(),
        }
    }

    fn brightness_limit(&self) -> Option<&BrightnessLimit> {
        match self {
            Self::Fixture { .. } => None,
            Self::Span { span, .. } => Some(span.brightness_limit()),
        }
    }
}

const SWATCHES: &[(&str, u8, u8, u8)] = &[
    ("Red", 255, 0, 0),
    ("Green", 0, 255, 0),
    ("Blue", 0, 0, 255),
    ("Cyan", 0, 255, 255),
    ("Magenta", 255, 0, 255),
    ("Yellow", 255, 255, 0),
    ("White", 255, 255, 255),
    ("Warm White", 255, 167, 87),
    ("Off", 0, 0, 0),
];

#[component]
pub fn PixelsPanel(device: DeviceSignal, target: PixelTarget) -> impl IntoView {
    let start = RwSignal::new(0u32);
    let count = RwSignal::new(target.default_count());
    let (default_r, default_g, default_b) = (255u8, 100u8, 0u8);
    let red = RwSignal::new(default_r);
    let green = RwSignal::new(default_g);
    let blue = RwSignal::new(default_b);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    let hex = Signal::derive(move || colour::to_hex(red.get(), green.get(), blue.get()));

    let on_hex_input = move |ev: Event| {
        let value = event_target_value(&ev);
        if let Some((r, g, b)) = colour::parse_hex(&value) {
            red.set(r);
            green.set(g);
            blue.set(b);
        }
    };

    let apply = {
        let target = target.clone();
        move || {
            if busy.get_untracked() {
                return;
            }
            busy.set(true);
            error.set(None);
            let target = target.clone();
            let colour = RGB8::new(
                red.get_untracked(),
                green.get_untracked(),
                blue.get_untracked(),
            );
            let start_value = start.get_untracked();
            let count_value = count.get_untracked();
            leptos::task::spawn_local(async move {
                let device_rc = device.get_untracked();
                let Ok(mut device) = device_rc.try_borrow_mut() else {
                    error.set(Some("Device is busy; try again.".to_string()));
                    busy.set(false);
                    return;
                };
                let result = {
                    match &target {
                        PixelTarget::Fixture { fixture_index, .. } => {
                            device
                                .set_fixture_pixels(
                                    *fixture_index,
                                    start_value,
                                    count_value,
                                    colour,
                                )
                                .await
                        }
                        PixelTarget::Span {
                            fixture_index,
                            span_index,
                            ..
                        } => {
                            device
                                .set_span_pixels(
                                    *fixture_index,
                                    *span_index,
                                    start_value,
                                    count_value,
                                    colour,
                                )
                                .await
                        }
                    }
                };
                if let Err(message) = result {
                    error.set(Some(message));
                }
                busy.set(false);
            });
        }
    };

    let description = target.description();
    let brightness_limit = target.brightness_limit().map(|limit| {
        format!(
            "{:?} (R: {}, G: {}, B: {})",
            limit.mode(),
            limit.limit().r,
            limit.limit().g,
            limit.limit().b
        )
    });

    view! {
        <section class="card">
            <div class="card-header">
                <h2>"LED Pixels"</h2>
            </div>
            <p class="card-subtitle">{description}</p>

            <Show when=move || error.get().is_some()>
                <p class="alert">{move || error.get()}</p>
            </Show>

            {brightness_limit
                .map(|text| view! { <p class="card-subtitle">"Brightness limit: " {text}</p> })}

            <div class="form-row">
                <label class="field">
                    "Start pixel"
                    <input
                        type="number"
                        min="0"
                        prop:value=move || start.get()
                        on:input=move |ev| {
                            if let Ok(value) = event_target_value(&ev).parse() {
                                start.set(value);
                            }
                        }
                    />
                </label>
                <label class="field">
                    "Count"
                    <input
                        type="number"
                        min="1"
                        prop:value=move || count.get()
                        on:input=move |ev| {
                            if let Ok(value) = event_target_value(&ev).parse() {
                                count.set(value);
                            }
                        }
                    />
                </label>
            </div>

            <div class="colour-picker">
                <input type="color" prop:value=move || hex.get() on:input=on_hex_input/>
                <input
                    type="text"
                    class="hex-input"
                    maxlength="7"
                    prop:value=move || hex.get()
                    on:change=on_hex_input
                />
                <label class="channel">
                    "R"
                    <input
                        type="number"
                        min="0"
                        max="255"
                        prop:value=move || red.get()
                        on:input=move |ev| {
                            if let Ok(value) = event_target_value(&ev).parse() {
                                red.set(value);
                            }
                        }
                    />
                </label>
                <label class="channel">
                    "G"
                    <input
                        type="number"
                        min="0"
                        max="255"
                        prop:value=move || green.get()
                        on:input=move |ev| {
                            if let Ok(value) = event_target_value(&ev).parse() {
                                green.set(value);
                            }
                        }
                    />
                </label>
                <label class="channel">
                    "B"
                    <input
                        type="number"
                        min="0"
                        max="255"
                        prop:value=move || blue.get()
                        on:input=move |ev| {
                            if let Ok(value) = event_target_value(&ev).parse() {
                                blue.set(value);
                            }
                        }
                    />
                </label>
            </div>

            <div class="swatches">
                {SWATCHES
                    .iter()
                    .map(|&(name, r, g, b)| {
                        let hex = colour::to_hex(r, g, b);
                        view! {
                            <button
                                class="swatch"
                                title=name
                                style=format!("background: {hex}")
                                on:click=move |_| {
                                    red.set(r);
                                    green.set(g);
                                    blue.set(b);
                                }
                            ></button>
                        }
                    })
                    .collect::<Vec<_>>()}
            </div>

            <div class="commit-row">
                <button disabled=busy on:click=move |_| apply()>
                    "Set Colours"
                </button>
            </div>
        </section>
    }
}
