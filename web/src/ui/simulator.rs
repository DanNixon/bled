//! LED simulator panel: a live canvas visualization of every fixture on a simulated device,
//! playback controls, and quick-selects for fixture templates, effects, and playlists.

use crate::{
    device::{
        config::{DeviceConfig, PixelLookupEntry},
        handle::Device,
        registry::DeviceEntry,
    },
    simulator::{
        geometry::{self, FixtureGeometry, GeometryKind},
        render::{lift_for_display, read_point_colour},
    },
};
use bled_core::config::{Fixture, PixelLayout};
use leptos::{ev::MouseEvent, prelude::*};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use wasm_bindgen::{JsCast, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

const DEFAULT_HOVER_TEXT: &str =
    "Hover over any LED to inspect its fixture, span, channel, and RGB value.";

/// A fixture plus its precomputed drawing geometry and pixel lookup,
/// rebuilt whenever the device's fixture configuration changes.
#[derive(Clone)]
struct FixtureEntry {
    index: usize,
    fixture: Fixture,
    geometry: Rc<FixtureGeometry>,
    lookup: Rc<Vec<PixelLookupEntry>>,
}

fn build_fixture_entries(config: &DeviceConfig) -> Vec<FixtureEntry> {
    config
        .fixtures()
        .as_slice()
        .iter()
        .enumerate()
        .map(|(index, fixture)| {
            let total_pixels: u32 = fixture.spans().iter().map(|span| *span.length()).sum();
            let geometry = geometry::compute_geometry(fixture.layout(), total_pixels as usize);
            FixtureEntry {
                index,
                fixture: fixture.clone(),
                geometry: Rc::new(geometry),
                lookup: Rc::new(config.pixel_lookup(index)),
            }
        })
        .collect()
}

fn describe_layout(layout: &PixelLayout) -> String {
    match layout {
        PixelLayout::Matrix2d(matrix) => format!(
            "Matrix {}×{} ({:?}, {:?}, {:?})",
            matrix.width(),
            matrix.height(),
            matrix.origin(),
            matrix.layout(),
            matrix.wiring_order()
        ),
        PixelLayout::CircularArray(circular) => format!("Circular ({}°)", circular.degrees()),
        PixelLayout::LinearArray(_) => "Linear Array".to_string(),
    }
}

fn describe_spans(fixture: &Fixture) -> String {
    if fixture.spans().is_empty() {
        return "No spans".to_string();
    }
    fixture
        .spans()
        .iter()
        .map(|span| {
            format!(
                "{} (Ch {}: {}..{})",
                span.name(),
                span.channel().as_ref(),
                span.start(),
                span.end()
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Resolves on the timestamp (in milliseconds, as provided by the browser) of the next `requestAnimationFrame` callback.
async fn next_animation_frame() -> f64 {
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let Some(window) = web_sys::window() else {
            let _ = resolve.call1(
                &wasm_bindgen::JsValue::NULL,
                &wasm_bindgen::JsValue::from_f64(0.0),
            );
            return;
        };
        let closure = Closure::once_into_js(move |time: f64| {
            let _ = resolve.call1(
                &wasm_bindgen::JsValue::NULL,
                &wasm_bindgen::JsValue::from_f64(time),
            );
        });
        let _ = window.request_animation_frame(closure.unchecked_ref());
    });
    JsFuture::from(promise)
        .await
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or(0.0)
}

fn draw_fixture(
    canvas: &HtmlCanvasElement,
    geometry: &FixtureGeometry,
    lookup: &[PixelLookupEntry],
    led_buffer: &[u8],
    apply_limits: bool,
) {
    let Ok(Some(context)) = canvas.get_context("2d") else {
        return;
    };
    let Ok(ctx) = context.dyn_into::<CanvasRenderingContext2d>() else {
        return;
    };

    ctx.clear_rect(0.0, 0.0, geometry.canvas_width, geometry.canvas_height);

    match geometry.kind {
        GeometryKind::CircularArray {
            center_x,
            center_y,
            radius,
            start_angle,
            end_angle,
        } => {
            ctx.begin_path();
            let _ = ctx.arc(center_x, center_y, radius, start_angle, end_angle);
            ctx.set_stroke_style_str("rgba(148, 163, 184, 0.16)");
            ctx.set_line_width(2.0);
            ctx.stroke();
        }
        GeometryKind::LinearArray if geometry.points.len() > 1 => {
            ctx.begin_path();
            let mut prev_row_y: Option<f64> = None;
            for point in &geometry.points {
                if prev_row_y != Some(point.y) {
                    ctx.move_to(point.x, point.y);
                    prev_row_y = Some(point.y);
                } else {
                    ctx.line_to(point.x, point.y);
                }
            }
            ctx.set_stroke_style_str("rgba(148, 163, 184, 0.14)");
            ctx.set_line_width(3.0);
            ctx.stroke();
        }
        _ => {}
    }

    for point in &geometry.points {
        let colour = read_point_colour(point, lookup, led_buffer, apply_limits);
        let max_channel = colour.r.max(colour.g).max(colour.b);
        let intensity = f64::from(max_channel) / 255.0;

        if intensity > 0.04 {
            let glow_radius = point.radius * (1.6 + intensity * 1.1);
            if let Ok(gradient) = ctx.create_radial_gradient(
                point.x,
                point.y,
                point.radius * 0.2,
                point.x,
                point.y,
                glow_radius,
            ) {
                let _ = gradient.add_color_stop(
                    0.0,
                    &format!(
                        "rgba({}, {}, {}, {:.3})",
                        colour.r,
                        colour.g,
                        colour.b,
                        0.45 * intensity
                    ),
                );
                let _ = gradient.add_color_stop(
                    1.0,
                    &format!("rgba({}, {}, {}, 0)", colour.r, colour.g, colour.b),
                );
                ctx.set_fill_style_canvas_gradient(&gradient);
                ctx.begin_path();
                let _ = ctx.arc(point.x, point.y, glow_radius, 0.0, std::f64::consts::TAU);
                ctx.fill();
            }
        }

        ctx.begin_path();
        let _ = ctx.arc(point.x, point.y, point.radius, 0.0, std::f64::consts::TAU);
        if max_channel == 0 {
            ctx.set_fill_style_str("#1e293b");
        } else {
            ctx.set_fill_style_str(&format!(
                "rgb({}, {}, {})",
                lift_for_display(colour.r),
                lift_for_display(colour.g),
                lift_for_display(colour.b)
            ));
        }
        ctx.fill();

        ctx.set_line_width(1.0);
        if max_channel > 0 {
            ctx.set_stroke_style_str(&format!(
                "rgba(255, 255, 255, {:.2})",
                0.18 + intensity * 0.35
            ));
        } else {
            ctx.set_stroke_style_str("rgba(148, 163, 184, 0.22)");
        }
        ctx.stroke();
    }
}

/// Finds the point closest to canvas-space coordinates `(mx, my)`, within a generous hit radius, for hover inspection.
fn closest_point(geometry: &FixtureGeometry, mx: f64, my: f64) -> Option<&geometry::FixturePoint> {
    geometry
        .points
        .iter()
        .filter_map(|point| {
            let dx = mx - point.x;
            let dy = my - point.y;
            let dist_sq = dx * dx + dy * dy;
            let hit_radius = (point.radius * 1.8).max(10.0);
            (dist_sq <= hit_radius * hit_radius).then_some((dist_sq, point))
        })
        .min_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, point)| point)
}

fn hover_text(
    fixture_name: &str,
    point: &geometry::FixturePoint,
    lookup: &[PixelLookupEntry],
    led_buffer: &[u8],
    apply_limits: bool,
) -> String {
    let coord = point
        .grid
        .map(|(x, y)| format!(" ({x}, {y})"))
        .unwrap_or_default();
    let Some(entry) = lookup.get(point.local_index) else {
        return format!("{fixture_name}{coord} • Unmapped pixel");
    };
    let limited = read_point_colour(point, lookup, led_buffer, apply_limits);
    let raw = read_point_colour(point, lookup, led_buffer, false);
    let hex = format!("#{:02X}{:02X}{:02X}", limited.r, limited.g, limited.b);
    let limit_note = if limited != raw {
        format!(" [raw #{:02X}{:02X}{:02X}]", raw.r, raw.g, raw.b)
    } else {
        String::new()
    };
    format!(
        "{fixture_name}{coord} • Pixel #{} • Span \"{}\" (Ch {}, idx {}) • {hex} (R:{} G:{} B:{}){limit_note}",
        point.local_index,
        entry.span_name,
        entry.channel,
        entry.channel_pixel,
        limited.r,
        limited.g,
        limited.b
    )
}

#[component]
fn FixtureCanvas(
    entry: FixtureEntry,
    device: crate::device::registry::LocalSignal<Rc<RefCell<Device>>>,
    apply_limits: RwSignal<bool>,
    redraw_tick: RwSignal<u64>,
    hover_info: RwSignal<String>,
) -> impl IntoView {
    let canvas_ref = NodeRef::<leptos::html::Canvas>::new();
    let geometry = entry.geometry.clone();
    let lookup = entry.lookup.clone();
    let fixture_name = entry.fixture.name().to_string();

    Effect::new({
        let geometry = geometry.clone();
        let lookup = lookup.clone();
        move |_| {
            redraw_tick.track();
            let Some(canvas) = canvas_ref.get_untracked() else {
                return;
            };
            let device_rc = device.get_untracked();
            // The device may be mutably borrowed elsewhere mid-operation (e.g. applying a fixture preset);
            // skip this redraw rather than panic, the next animation frame will pick up the change.
            let Ok(device_ref) = device_rc.try_borrow() else {
                return;
            };
            let Some(sim) = device_ref.as_simulated() else {
                return;
            };
            draw_fixture(
                &canvas,
                &geometry,
                &lookup,
                sim.led_buffer(),
                apply_limits.get_untracked(),
            );
        }
    });

    let on_mouse_move = {
        let geometry = geometry.clone();
        let lookup = lookup.clone();
        let fixture_name = fixture_name.clone();
        move |ev: MouseEvent| {
            let Some(canvas) = canvas_ref.get_untracked() else {
                return;
            };
            let rect = canvas.get_bounding_client_rect();
            if rect.width() <= 0.0 || rect.height() <= 0.0 {
                return;
            }
            let scale_x = geometry.canvas_width / rect.width();
            let scale_y = geometry.canvas_height / rect.height();
            let mx = (ev.client_x() - rect.left()) * scale_x;
            let my = (ev.client_y() - rect.top()) * scale_y;

            let Some(point) = closest_point(&geometry, mx, my) else {
                hover_info.set(DEFAULT_HOVER_TEXT.to_string());
                return;
            };

            let device_rc = device.get_untracked();
            let Ok(device_ref) = device_rc.try_borrow() else {
                return;
            };
            let Some(sim) = device_ref.as_simulated() else {
                return;
            };
            hover_info.set(hover_text(
                &fixture_name,
                point,
                &lookup,
                sim.led_buffer(),
                apply_limits.get_untracked(),
            ));
        }
    };

    let spans_summary = describe_spans(&entry.fixture);
    let layout_label = describe_layout(entry.fixture.layout());
    let total_pixels = entry.geometry.points.len();
    let canvas_width = entry.geometry.canvas_width.round() as u32;
    let canvas_height = entry.geometry.canvas_height.round() as u32;
    let canvas_style = format!("width: {canvas_width}px; height: {canvas_height}px;");

    view! {
        <div class="sim-fixture-card" data-fixture-index=entry.index>
            <div class="sim-fixture-header">
                <div>
                    <span class="sim-fixture-name">{fixture_name}</span>
                    <span class="sim-fixture-badge">{layout_label}</span>
                </div>
                <span class="sim-fixture-meta">{format!("{total_pixels} px")}</span>
            </div>
            <div class="sim-canvas-wrap">
                <canvas
                    node_ref=canvas_ref
                    width=canvas_width
                    height=canvas_height
                    style=canvas_style
                    on:mousemove=on_mouse_move
                    on:mouseleave=move |_| hover_info.set(DEFAULT_HOVER_TEXT.to_string())
                ></canvas>
            </div>
            <div class="sim-fixture-spans" title=spans_summary.clone()>
                {spans_summary.clone()}
            </div>
        </div>
    }
}

/// Paths in the simulated SD card that look like effect/preset or playlist files,
/// loosely following the same heuristics as the fixture-template/effect/playlist quick-selects in the old JS simulator.
fn quick_select_paths(all_paths: &[String]) -> (Vec<String>, Vec<String>) {
    let mut effects = Vec::new();
    let mut playlists = Vec::new();
    for path in all_paths {
        let lower = path.to_lowercase();
        if lower == "/fixtures.json" {
            continue;
        }
        if lower.ends_with(".wasm") {
            effects.push(path.clone());
        } else if lower.ends_with(".json") {
            let is_playlist = lower == "/playlist.json" || lower.starts_with("/playlists/");
            let is_preset = lower.contains("/presets/");
            if is_playlist && !is_preset {
                playlists.push(path.clone());
            } else if is_preset {
                effects.push(path.clone());
            } else {
                effects.push(path.clone());
                playlists.push(path.clone());
            }
        }
    }
    effects.sort();
    playlists.sort();
    (effects, playlists)
}

#[component]
pub fn SimulatorPanel(entry: DeviceEntry) -> impl IntoView {
    let device = entry.device;
    let config_error = entry.config_error;
    let error = RwSignal::new(None::<String>);
    let alert = move || error.get().or_else(|| config_error.get());
    let running = RwSignal::new(true);
    let speed = RwSignal::new(1.0_f64);
    let apply_limits = RwSignal::new(true);
    let virtual_time_ms = RwSignal::new(0u64);
    let frame_count = RwSignal::new(0u64);
    let active_effect = RwSignal::new_local(None::<String>);
    let active_playlist = RwSignal::new_local(None::<(String, Option<u8>)>);
    let hover_info = RwSignal::new(DEFAULT_HOVER_TEXT.to_string());
    let redraw_tick = RwSignal::new(0u64);
    let file_options = RwSignal::new_local(Vec::<String>::new());
    let fixture_preset_select = RwSignal::new(String::new());

    let refresh_file_options = move || {
        let device_rc = device.get_untracked();
        let Ok(device) = device_rc.try_borrow() else {
            return;
        };
        let paths = device
            .as_simulated()
            .map(|sim| sim.file_paths())
            .unwrap_or_default();
        file_options.set(paths);
    };
    Effect::new(move |_| refresh_file_options());

    // Reflects the simulator's own state into the toolbar's reactive signals once per animation frame,
    // after `tick` has run.
    Effect::new(move |_| {
        redraw_tick.track();
        let device_rc = device.get_untracked();
        let Ok(device_ref) = device_rc.try_borrow() else {
            return;
        };
        let Some(sim) = device_ref.as_simulated() else {
            return;
        };
        running.set(sim.is_running());
        speed.set(sim.speed());
        apply_limits.set(sim.apply_brightness_limits());
        virtual_time_ms.set(sim.virtual_time_ms());
        frame_count.set(sim.frame_count());
        active_effect.set(
            (!sim.active_effect_path().is_empty()).then(|| sim.active_effect_path().to_string()),
        );
    });

    Effect::new(move |_| {
        redraw_tick.track();
        leptos::task::spawn_local({
            let device = device;
            async move {
                let device_rc = device.get_untracked();
                // Another operation may already be using the device (including this same check on a previous, still-in-flight animation frame);
                // skip this refresh rather than panic.
                let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
                    return;
                };
                let Some(sim) = device_ref.as_simulated_mut() else {
                    return;
                };
                let info = sim.get_active_playlist().await.ok().flatten();
                drop(device_ref);
                active_playlist.set(info.map(|info| (info.path().to_string(), *info.position())));
            }
        });
    });

    // Drives the simulator's virtual clock from real wall-clock time via `requestAnimationFrame`,
    // stopping once this panel is unmounted.
    let keep_running = Arc::new(AtomicBool::new(true));
    on_cleanup({
        let keep_running = keep_running.clone();
        move || keep_running.store(false, Ordering::Relaxed)
    });
    Effect::new(move |_| {
        let keep_running = keep_running.clone();
        leptos::task::spawn_local(async move {
            while keep_running.load(Ordering::Relaxed) {
                let now = next_animation_frame().await;
                if !keep_running.load(Ordering::Relaxed) {
                    break;
                }
                let device_rc = device.get_untracked();
                // A user-initiated operation (e.g. applying a fixture preset) may already be using the device;
                // skip this animation frame rather than panic on a double mutable borrow.
                // The next frame will catch up.
                let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
                    continue;
                };
                let Some(sim) = device_ref.as_simulated_mut() else {
                    break;
                };
                sim.tick(now).await;
                drop(device_ref);
                redraw_tick.update(|tick| *tick = tick.wrapping_add(1));
            }
        });
    });

    // The simulator's animation loop continuously holds a mutable borrow of `device` for the duration of each frame's `tick`,
    // so every other access from this panel must use `try_borrow_mut`/`try_borrow` and tolerate a momentary conflict instead of panicking
    // (see the animation loop above for the other half of this).
    let toggle_running = move |_| {
        let device_rc = device.get_untracked();
        let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
            return;
        };
        if let Some(sim) = device_ref.as_simulated_mut() {
            sim.toggle_running();
        }
    };

    let step = move |_| {
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
                return;
            };
            if let Some(sim) = device_ref.as_simulated_mut() {
                sim.step_frame().await;
            }
        });
    };

    let reset = move |_| {
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
                return;
            };
            if let Some(sim) = device_ref.as_simulated_mut() {
                sim.reset_simulation().await;
            }
        });
    };

    let next_playlist_entry = move |_| {
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
                return;
            };
            if let Some(sim) = device_ref.as_simulated_mut() {
                sim.skip_playlist_entry(1).await;
            }
        });
    };

    let on_speed_change = move |ev: leptos::ev::Event| {
        let Ok(value) = event_target_value(&ev).parse::<f64>() else {
            return;
        };
        let device_rc = device.get_untracked();
        let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
            return;
        };
        if let Some(sim) = device_ref.as_simulated_mut() {
            sim.set_speed(value);
        }
    };

    let on_apply_limits_change = move |ev: leptos::ev::Event| {
        let checked = event_target_checked(&ev);
        let device_rc = device.get_untracked();
        let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
            return;
        };
        if let Some(sim) = device_ref.as_simulated_mut() {
            sim.set_apply_brightness_limits(checked);
        }
    };

    let entry_for_preset_change = entry.clone();
    let on_fixture_preset_change = move |ev: leptos::ev::Event| {
        let key = event_target_value(&ev);
        fixture_preset_select.set(key.clone());
        if key.is_empty() {
            return;
        }
        let entry = entry_for_preset_change.clone();
        leptos::task::spawn_local(async move {
            let device_rc = device.get_untracked();
            let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                return;
            };
            let Some(sim) = device_ref.as_simulated_mut() else {
                return;
            };
            let result = sim.apply_fixture_preset(&key).await;
            entry.sync_config(&device_ref);
            drop(device_ref);
            match result {
                Ok(()) => error.set(None),
                Err(message) => error.set(Some(message)),
            }
        });
    };

    let on_effect_change = move |ev: leptos::ev::Event| {
        let path = event_target_value(&ev);
        leptos::task::spawn_local(async move {
            let target = (!path.is_empty()).then_some(path.as_str());
            let device_rc = device.get_untracked();
            let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                return;
            };
            if let Err(message) = device_ref.set_active_effect(target).await {
                error.set(Some(message));
            }
        });
    };

    let on_playlist_change = move |ev: leptos::ev::Event| {
        let path = event_target_value(&ev);
        leptos::task::spawn_local(async move {
            let target = (!path.is_empty()).then_some(path.as_str());
            let device_rc = device.get_untracked();
            let Ok(mut device_ref) = device_rc.try_borrow_mut() else {
                error.set(Some("Device is busy; try again.".to_string()));
                return;
            };
            if let Err(message) = device_ref.set_active_playlist(target).await {
                error.set(Some(message));
            }
        });
    };

    let entry_for_upload_fixtures = entry.clone();
    let upload_fixtures = move |ev: leptos::ev::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let Some(file) = input.files().and_then(|files| files.get(0)) else {
            return;
        };
        let entry = entry_for_upload_fixtures.clone();
        leptos::task::spawn_local(async move {
            let result: Result<(), String> = async {
                let bytes = crate::ui::disk_io::read_file(&file).await?;
                let device_rc = device.get_untracked();
                let mut device_ref = device_rc
                    .try_borrow_mut()
                    .map_err(|_| "Device is busy; try again.".to_string())?;
                device_ref.write_file("/fixtures.json", &bytes).await?;
                device_ref.load_config(true).await;
                entry.sync_config(&device_ref);
                if let Some(config_error) = device_ref.config_error() {
                    return Err(config_error.to_string());
                }
                Ok(())
            }
            .await;
            match result {
                Ok(()) => {
                    fixture_preset_select.set(String::new());
                    error.set(None);
                }
                Err(message) => error.set(Some(message)),
            }
        });
        input.set_value("");
    };

    let upload_effect = move |ev: leptos::ev::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let Some(file) = input.files().and_then(|files| files.get(0)) else {
            return;
        };
        let name = file.name();
        leptos::task::spawn_local(async move {
            let target_path = format!("/effects/uploaded/{name}");
            let result: Result<(), String> = async {
                let bytes = crate::ui::disk_io::read_file(&file).await?;
                let device_rc = device.get_untracked();
                let mut device_ref = device_rc
                    .try_borrow_mut()
                    .map_err(|_| "Device is busy; try again.".to_string())?;
                device_ref.write_file(&target_path, &bytes).await?;
                device_ref.set_active_effect(Some(&target_path)).await
            }
            .await;
            if let Err(message) = result {
                error.set(Some(message));
            }
            refresh_file_options();
        });
        input.set_value("");
    };

    let upload_playlist = move |ev: leptos::ev::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let Some(file) = input.files().and_then(|files| files.get(0)) else {
            return;
        };
        let name = file.name();
        leptos::task::spawn_local(async move {
            let target_path = format!("/playlists/{name}");
            let result: Result<(), String> = async {
                let bytes = crate::ui::disk_io::read_file(&file).await?;
                let device_rc = device.get_untracked();
                let mut device_ref = device_rc
                    .try_borrow_mut()
                    .map_err(|_| "Device is busy; try again.".to_string())?;
                device_ref.write_file(&target_path, &bytes).await?;
                device_ref.set_active_playlist(Some(&target_path)).await
            }
            .await;
            if let Err(message) = result {
                error.set(Some(message));
            }
            refresh_file_options();
        });
        input.set_value("");
    };

    let fixture_entries = move || {
        entry
            .config
            .get()
            .map(|config| build_fixture_entries(&config))
            .unwrap_or_default()
    };
    let effect_options = move || quick_select_paths(&file_options.get()).0;
    let playlist_options = move || quick_select_paths(&file_options.get()).1;

    let status_text = move || match active_playlist.get() {
        Some((path, position)) => {
            let position = position
                .map(|p| format!("#{p}"))
                .unwrap_or_else(|| "empty".to_string());
            format!(
                "Playlist: {path} ({position}) → {}",
                active_effect.get().unwrap_or_else(|| "Idle".to_string())
            )
        }
        None => match active_effect.get() {
            Some(path) => format!("Effect: {path}"),
            None => "Idle (no active effect or playlist)".to_string(),
        },
    };

    view! {
        <section class="card full-width sim-card">
            <div class="card-header">
                <div>
                    <span class="card-title">"LED Simulator"</span>
                    <span class="card-subtitle">{status_text}</span>
                </div>
                <div class="form-row sim-playback-controls">
                    <button on:click=toggle_running>
                        {move || if running.get() { "⏸ Pause" } else { "▶ Play" }}
                    </button>
                    <button on:click=step title="Advance one frame">"⏭ Step"</button>
                    <button on:click=reset title="Reset simulation time and effect">"↺ Reset"</button>
                    <select on:change=on_speed_change prop:value=move || speed.get().to_string()>
                        <option value="0.25">"0.25×"</option>
                        <option value="0.5">"0.5×"</option>
                        <option value="1">"1×"</option>
                        <option value="2">"2×"</option>
                        <option value="4">"4×"</option>
                    </select>
                    <label class="sim-limit-toggle" title="Apply per-span brightness limits (clamp/rescale) vs raw effect buffer colours">
                        <input type="checkbox" prop:checked=move || apply_limits.get() on:change=on_apply_limits_change/>
                        <span>"Apply Limits"</span>
                    </label>
                </div>
            </div>

            <Show when=move || alert().is_some()>
                <p class="alert">{alert}</p>
            </Show>

            <div class="sim-quickbar">
                <div class="form-group sim-quick-group">
                    <label>"Fixture Template"</label>
                    <div class="form-row">
                        <select on:change=on_fixture_preset_change prop:value=move || fixture_preset_select.get()>
                            <option value="">"Select template…"</option>
                            {crate::simulator::presets::FIXTURE_PRESETS
                                .iter()
                                .map(|preset| view! { <option value=preset.key>{preset.label}</option> })
                                .collect::<Vec<_>>()}
                        </select>
                        <label class="button-label">
                            "Upload JSON"
                            <input type="file" accept=".json" style="display:none" on:change=upload_fixtures/>
                        </label>
                    </div>
                </div>

                <div class="form-group sim-quick-group">
                    <label>"Effect / Preset"</label>
                    <div class="form-row">
                        <select on:change=on_effect_change prop:value=move || active_effect.get().unwrap_or_default()>
                            <option value="">"— None —"</option>
                            {move || {
                                effect_options()
                                    .into_iter()
                                    .map(|path| view! { <option value=path.clone()>{path.clone()}</option> })
                                    .collect::<Vec<_>>()
                            }}
                        </select>
                        <label class="button-label">
                            "Upload"
                            <input type="file" accept=".wasm,.json" style="display:none" on:change=upload_effect/>
                        </label>
                    </div>
                </div>

                <div class="form-group sim-quick-group">
                    <label>"Playlist"</label>
                    <div class="form-row">
                        <select
                            on:change=on_playlist_change
                            prop:value=move || active_playlist.get().map(|(path, _)| path).unwrap_or_default()
                        >
                            <option value="">"— None —"</option>
                            {move || {
                                playlist_options()
                                    .into_iter()
                                    .map(|path| view! { <option value=path.clone()>{path.clone()}</option> })
                                    .collect::<Vec<_>>()
                            }}
                        </select>
                        <button disabled=move || active_playlist.get().is_none() on:click=next_playlist_entry>
                            "Next ▶"
                        </button>
                        <label class="button-label">
                            "Upload"
                            <input type="file" accept=".json" style="display:none" on:change=upload_playlist/>
                        </label>
                    </div>
                </div>

                <button on:click=move |_| refresh_file_options()>"Refresh File List"</button>
            </div>

            <div class="sim-stage">
                <Show
                    when=move || !fixture_entries().is_empty()
                    fallback=|| {
                        view! {
                            <p class="panel-placeholder">
                                "No fixtures configured. Select a fixture template above or edit "
                                <code>"/fixtures.json"</code> " in the SD card view."
                            </p>
                        }
                    }
                >
                    {move || {
                        fixture_entries()
                            .into_iter()
                            .map(|entry| {
                                view! {
                                    <FixtureCanvas
                                        entry=entry
                                        device=device
                                        apply_limits=apply_limits
                                        redraw_tick=redraw_tick
                                        hover_info=hover_info
                                    />
                                }
                            })
                            .collect::<Vec<_>>()
                    }}
                </Show>
            </div>

            <div class="sim-footer">
                <span>{move || hover_info.get()}</span>
                <span class="sim-metrics">
                    {move || format!("t = {} ms | Frame {}", virtual_time_ms.get(), frame_count.get())}
                </span>
            </div>
        </section>
    }
}
