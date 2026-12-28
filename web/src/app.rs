//! Root application component.

use crate::{
    activity_log::ActivityLog,
    device::registry::DeviceRegistry,
    ui::{device_tree::DeviceTree, main_panel::MainPanel},
};
use leptos::prelude::*;

/// Root component, mounted directly to `<body>`.
#[component]
pub fn App() -> impl IntoView {
    let log = ActivityLog::new();
    provide_context(log);
    provide_context(DeviceRegistry::new(log));

    view! {
        <Header/>
        <main class="app-layout">
            <DeviceTree/>
            <MainPanel/>
        </main>
        <ActivityLogPanel/>
    }
}

#[component]
fn Header() -> impl IntoView {
    let revision = git_version::git_version!(fallback = "unknown");
    // `-modified` is git-version's suffix for a dirty working tree;
    // the rest is a valid git ref, so link to that but keep the full string (including the suffix) visible.
    let clean_revision = revision.strip_suffix("-modified").unwrap_or(revision);
    let revision_url = format!("https://github.com/DanNixon/bled/tree/{clean_revision}");

    view! {
        <header class="app-header">
            <h1>"BLED"</h1>
            <p>
                "Configuration and control of BLED LED controllers ["
                <a href="https://github.com/DanNixon/bled" target="_blank" rel="noopener">"GitHub"</a>
                "] [" <a href=revision_url target="_blank" rel="noopener">{revision}</a> "]"
            </p>
        </header>
    }
}

#[component]
fn ActivityLogPanel() -> impl IntoView {
    let log = expect_context::<ActivityLog>();

    view! {
        <section class="log-panel">
            <div class="log-panel-header">
                <span>"Activity Log"</span>
                <button on:click=move |_| log.clear()>"Clear Log"</button>
            </div>
            <pre class="log-output">
                {move || {
                    log.entries
                        .get()
                        .iter()
                        .map(|entry| entry.formatted())
                        .collect::<Vec<_>>()
                        .join("\n")
                }}
            </pre>
        </section>
    }
}
