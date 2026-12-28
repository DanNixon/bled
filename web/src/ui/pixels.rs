//! LED pixel colour controls for a selected fixture or span.

use crate::{
    device::{config::DeviceConfig, handle::Device, registry::Selection},
    ui::colour,
};
use bled_core::{
    RGB8,
    config::{Fixture, PixelSpan},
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

    fn default_count(&self) -> u32 {
        match self {
            Self::Fixture { fixture, .. } => {
                fixture.spans().iter().map(|span| *span.length()).sum()
            }
            Self::Span { span, .. } => *span.length(),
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

    let total = target.default_count();
    let last_index = total.saturating_sub(1);

    let info_items: Vec<(&str, String)> = match &target {
        PixelTarget::Fixture { fixture, .. } => vec![
            ("Fixture", fixture.name().to_string()),
            ("Spans", fixture.spans().len().to_string()),
            ("Pixels", format!("{total} px")),
        ],
        PixelTarget::Span {
            fixture_name, span, ..
        } => {
            let limit = span.brightness_limit();
            vec![
                ("Fixture", fixture_name.clone()),
                ("Span", span.name().to_string()),
                ("Channel", span.channel().as_ref().to_string()),
                (
                    "Pixels",
                    format!("{}..{} ({total} px)", span.start(), span.end()),
                ),
                (
                    "Brightness limit",
                    format!(
                        "{:?} (R: {}, G: {}, B: {})",
                        limit.mode(),
                        limit.limit().r,
                        limit.limit().g,
                        limit.limit().b
                    ),
                ),
            ]
        }
    };

    let range_hint = match &target {
        PixelTarget::Fixture { .. } => {
            format!("This fixture has {total} pixels, indexed 0..{last_index}.")
        }
        PixelTarget::Span { .. } => {
            format!("This span has {total} pixels, indexed 0..{last_index} from the span start.")
        }
    };

    let base_offset = match &target {
        PixelTarget::Span { span, .. } => *span.start(),
        PixelTarget::Fixture { .. } => 0,
    };

    let range_summary = Signal::derive(move || {
        let start_value = start.get();
        let count_value = count.get();
        let first = base_offset + start_value;
        let last = first + count_value.saturating_sub(1);
        format!("Pixels {first}..{last} ({count_value} px)")
    });

    view! {
        <section class="card">
            <div class="card-header">
                <h2>"LED Pixels"</h2>
            </div>

            <Show when=move || error.get().is_some()>
                <p class="alert">{move || error.get()}</p>
            </Show>

            <div class="info-list">
                {info_items
                    .into_iter()
                    .map(|(label, value)| view! {
                        <div class="info-box">
                            <div class="info-box-label">{label}</div>
                            <div class="info-box-value">{value}</div>
                        </div>
                    })
                    .collect::<Vec<_>>()}
            </div>

            <div class="pixels-columns">
                <div>
                    <h3 class="pixels-section-title">"Pixel range"</h3>
                    <div class="form-row">
                        <label class="field">
                            "Start"
                            <input
                                type="number"
                                min="0"
                                max=last_index.to_string()
                                prop:value=move || start.get()
                                on:input=move |ev| {
                                    if let Ok(value) = event_target_value(&ev).parse::<u32>() {
                                        start.set(value.min(last_index));
                                    }
                                }
                            />
                        </label>
                        <label class="field">
                            "Count"
                            <input
                                type="number"
                                min="1"
                                max=total.to_string()
                                prop:value=move || count.get()
                                on:input=move |ev| {
                                    if let Ok(value) = event_target_value(&ev).parse::<u32>() {
                                        count.set(value.max(1).min(total));
                                    }
                                }
                            />
                        </label>
                    </div>
                    <p class="pixels-range-hint">{range_hint}</p>
                    <p class="pixels-range-hint">{range_summary}</p>
                </div>

                <div>
                    <h3 class="pixels-section-title">"Colour"</h3>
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
                </div>
            </div>

            <div class="commit-row">
                <button disabled=busy on:click=move |_| apply()>
                    "Apply"
                </button>
            </div>
        </section>
    }
}
