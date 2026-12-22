//! WASM ABI for a BLED effect.

/// ABI version.
///
/// The ABI version of the host and effect must match for the effect to be loaded.
/// There are no backwards or future compatibility guarantees.
///
/// Things that should increment this version:
/// - Any change to this module
/// - Changes to the `Fixtures` struct, or any struct it contains
/// - Changes to the manifest format, including command/parameter buffer types
pub const VERSION: i32 = 7;

/// Maximum number of file bytes loaded in a single chunk via the host file ABI.
pub const FILE_CHUNK_SIZE: usize = 512;

/// Imports from the host to the guest.
pub mod import {
    use num_enum::{IntoPrimitive, TryFromPrimitive};
    use thiserror::Error;

    pub const MODULE: &str = "bled";

    /// Function returning the byte length of the Postcard encoded fixture config.
    /// `bled_fixture_config_size() -> i32`
    pub const FIXTURE_CONFIG_SIZE: &str = "bled_fixture_config_size";

    /// Function copying the Postcard encoded fixture config into guest memory.
    /// The guest should ensure that the destination buffer is large enough by calling `bled_fixture_config_size` first.
    /// Returns the number of bytes copied.
    /// `bled_fixture_config_read(dest_ptr: i32) -> i32`
    pub const FIXTURE_CONFIG_READ: &str = "bled_fixture_config_read";

    /// Function returning 64 bits of host entropy.
    /// `bled_entropy() -> i64`
    pub const ENTROPY: &str = "bled_entropy";

    /// Function loading up to [`super::FILE_CHUNK_SIZE`] bytes from a file on the SD card into a host buffer.
    /// `path_ptr` and `path_len` identify the UTF-8 file path in guest memory (resolved from the SD card root `/`).
    /// `offset` is the non-negative byte offset within the file to start reading from.
    /// Returns the number of bytes available in the host chunk buffer (`>= 0`, `0` at or past EOF)
    /// or a negative [`FileError`] discriminant (`< 0`).
    /// `bled_file_load_chunk(path_ptr: i32, path_len: i32, offset: i32) -> i32`
    pub const FILE_LOAD_CHUNK: &str = "bled_file_load_chunk";

    /// Function copying the currently loaded file chunk from the host buffer into guest memory.
    /// The guest should ensure the destination buffer has room for the byte count returned by `bled_file_load_chunk`.
    /// Returns the number of bytes copied (`>= 0`) or a negative [`FileError`] discriminant (`< 0`).
    /// `bled_file_read_chunk(dest_ptr: i32) -> i32`
    pub const FILE_READ_CHUNK: &str = "bled_file_read_chunk";

    /// Error returned by host file import functions.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, IntoPrimitive, TryFromPrimitive, Error)]
    #[cfg_attr(feature = "defmt", derive(defmt::Format))]
    #[repr(i32)]
    pub enum FileError {
        /// A storage or unspecified host error occurred.
        #[error("file I/O error")]
        OtherError = -1,

        /// A pointer, length, offset, or path argument was invalid.
        #[error("invalid file argument")]
        InvalidArgument = -2,

        /// The requested file or directory was not found.
        #[error("file not found")]
        NotFound = -3,
    }
}

/// Exports from the guest to the host.
pub mod export {
    use num_enum::{IntoPrimitive, TryFromPrimitive};

    /// Function returning the ABI version.
    /// `bled_abi_version() -> i32`
    pub const ABI_VERSION: &str = "bled_abi_version";

    /// Function initializing the effect.
    /// Returns `InitResult`.
    /// `bled_init() -> i32`
    pub const INIT: &str = "bled_init";

    /// The result of a call to `bled_init`.
    #[derive(Debug, Clone, PartialEq, IntoPrimitive, TryFromPrimitive)]
    #[cfg_attr(feature = "defmt", derive(defmt::Format))]
    #[repr(i32)]
    pub enum InitResult {
        Success = 0,
        OtherError = -1,
        ConfigParseError = -2,
        FrameBufferError = -3,
    }

    /// Function defining the desired time for the frame resulting from the next render to be drawn.
    /// This should be far enough in the future to allow one call to `bled_render` and for the host to copy the frame buffer.
    /// The time is in milliseconds, effects may apply an offset to `time_ms` in `render` to calculate the value returned by this function.
    /// `bled_next_frame_time() -> i32`
    pub const NEXT_FRAME_TIME: &str = "bled_next_frame_time";

    /// Function to render a frame of the effect.
    /// `time_ms` is the timestamp in milliseconds that the frame is intended to be drawn at.
    /// Returns `RenderResult`, indicating if the frame buffer has changed.
    /// `bled_render(time_ms: i32) -> i32`
    pub const RENDER: &str = "bled_render";

    /// The result of a call to `bled_render`.
    #[derive(Debug, Clone, PartialEq, IntoPrimitive, TryFromPrimitive)]
    #[cfg_attr(feature = "defmt", derive(defmt::Format))]
    #[repr(i32)]
    pub enum RenderResult {
        Error = -1,
        Unchanged = 0,
        Changed = 1,
    }

    /// Function returning the pointer to the guest framebuffer.
    /// `bled_frame_ptr() -> i32`
    pub const FRAME_PTR: &str = "bled_frame_ptr";

    /// Function returning the length of the guest framebuffer in bytes.
    /// Once the effect is initialized, this value must remain constant.
    /// `bled_frame_len() -> i32`
    pub const FRAME_LEN: &str = "bled_frame_len";

    /// Function returning the guest's command buffer pointer.
    /// `bled_command_ptr() -> i32`
    pub const COMMAND_PTR: &str = "bled_command_ptr";

    /// Function returning the guest's command buffer size.
    /// Once the effect is initialized, this value must remain constant.
    /// Must be less than 512 bytes.
    /// `bled_command_len() -> i32`
    pub const COMMAND_LEN: &str = "bled_command_len";

    /// Function returning the guest's parameter buffer pointer.
    /// `bled_parameter_ptr() -> i32`
    pub const PARAMETER_PTR: &str = "bled_parameter_ptr";

    /// Function returning the guest's parameter buffer size.
    /// Once the effect is initialized, this value must remain constant.
    /// Must be less than 512 bytes.
    /// `bled_parameter_len() -> i32`
    pub const PARAMETER_LEN: &str = "bled_parameter_len";
}

pub const EFFECT_MANIFEST_SECTION_NAME: &str = "bled.manifest";
