mod active_playlist;
mod device_info;
mod file_io;
mod led_buffer;
mod rpc;

pub use active_playlist::*;
pub use device_info::*;
pub use file_io::*;
pub use led_buffer::*;
pub use rpc::*;

/// Version of the control API.
///
/// The version of the host and client must match for the client to be able to communicate with the host.
/// There are no backwards or future compatibility guarantees.
///
/// Things that should increment this version:
/// - Any change to the `api` module
/// - Changes to the `Fixtures` struct, or any struct it contains
pub const VERSION: i32 = 3;
