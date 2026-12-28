//! Small inline SVG icons shared across the UI.

use leptos::prelude::*;

/// A plug icon, used for the "connect a device" menu trigger.
#[component]
pub fn PlugIcon() -> impl IntoView {
    view! {
        <svg
            class="icon"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
        >
            <path d="M9 2v4"></path>
            <path d="M15 2v4"></path>
            <path d="M7 6h10v4a5 5 0 0 1-10 0z"></path>
            <path d="M12 15v5"></path>
            <path d="M8 20h8"></path>
        </svg>
    }
}

/// A plug icon crossed out, used for "disconnect this device".
#[component]
pub fn UnplugIcon() -> impl IntoView {
    view! {
        <svg
            class="icon"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
        >
            <path d="M7 2v4"></path>
            <path d="M13 2v4"></path>
            <path d="M5 6h10v4a5 5 0 0 1-10 0z"></path>
            <path d="M10 15v5"></path>
            <path d="M6 20h8"></path>
            <path d="M17 3l5 5"></path>
            <path d="M22 3l-5 5"></path>
        </svg>
    }
}
