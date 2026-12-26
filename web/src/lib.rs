//! BLED web UI: configuration and control of BLED LED controllers.
//!
//! Built with Leptos (client-side rendering) and Trunk.

pub mod app;
pub mod device;
pub mod format;

/// Mounts the application to `<body>`. Called once from `main()`.
pub fn run() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Debug);
    leptos::mount::mount_to_body(app::App);
}
