//! Root application component.

use leptos::prelude::*;

/// Root component, mounted directly to `<body>`.
#[component]
pub fn App() -> impl IntoView {
    view! {
        <header class="app-header">
            <h1>"BLED"</h1>
            <p>"Configuration and control of BLED LED controllers."</p>
        </header>
        <main class="app-main">
            <p>"The Leptos rewrite of this UI is under construction."</p>
        </main>
    }
}
