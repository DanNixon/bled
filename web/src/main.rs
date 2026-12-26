//! BLED web UI: configuration and control of BLED LED controllers.
//!
//! Built with Leptos (client-side rendering) and Trunk.

mod app;

fn main() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Debug);
    leptos::mount::mount_to_body(app::App);
}
