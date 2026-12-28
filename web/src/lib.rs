//! BLED web UI: configuration and control of BLED LED controllers.
//!
//! Built with Leptos (client-side rendering) and Trunk.

// This is a single-threaded, cooperatively-scheduled WASM app,
// and the device RPC protocol can only have one request in flight at a time regardless.
// UI code deliberately borrows a Device's RefCell across the .await of its one in-flight operation;
// each panel tracks its own `busy` signal to disable its triggers meanwhile,
// so there's never real concurrent access to the same RefCell to race against.
#![allow(clippy::await_holding_refcell_ref)]

pub mod activity_log;
pub mod app;
pub mod device;
pub mod format;
pub mod simulator;
pub mod ui;
pub mod zip;

/// Mounts the application to `<body>`.
/// Called once from `main()`.
pub fn run() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Debug);
    leptos::mount::mount_to_body(app::App);
}
