//! API used by effects running inside the WASM guest.

mod context;
mod entrypoint;
mod frame;
mod matrix_canvas;
mod runtime;

pub use context::{Context, read_file, read_file_chunk};
pub use frame::Frame;
pub use matrix_canvas::MatrixCanvas;
pub use runtime::Runtime;

use bled_core::effect::abi::export::RenderResult;
use core::cell::UnsafeCell;

/// The interface an effect implements to run inside the WASM guest.
pub trait Effect: Sized {
    /// Create the effect from the device's fixture configuration.
    ///
    /// The runtime reports initialization failures as a generic ABI error, so
    /// effects return an opaque unit error here.
    #[allow(clippy::result_unit_err)]
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()>;

    /// Return the desired time for the frame resulting from the next render to be drawn, in milliseconds.
    fn next_frame_time(&self, ctx: &Context<'_>) -> u32;

    /// Render a frame of the effect.
    fn render(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> RenderResult;
}

/// Single-threaded static state for a WASM guest.
pub struct GuestState<T>(UnsafeCell<T>);

impl<T> GuestState<T> {
    /// Create new guest state.
    pub const fn new(value: T) -> Self {
        Self(UnsafeCell::new(value))
    }

    /// Access the state for the duration of a closure.
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        // The WASM guest is single-threaded and cannot re-enter its own exports.
        f(unsafe { &mut *self.0.get() })
    }
}

// SAFETY: access is restricted to `with`, and the WASM guest is single-threaded.
unsafe impl<T> Sync for GuestState<T> {}

/// Common imports for effect implementations.
pub mod prelude {
    pub use super::{Context, Effect, Frame, MatrixCanvas, read_file, read_file_chunk};
    pub use crate::wasm_effect;
    pub use bled_core::{
        RGB8, buffer_enum,
        config::{Fixtures, MAX_FIXTURE_COUNT, Matrix2d, PixelLayout, Point, Size},
        effect::{
            BufferEnum, BufferError, BufferValue, Bytes, Enum, EnumVariantDef, Field, ManifestDef,
            TypedBuffer, TypedBufferMut, Utf8,
            abi::{FILE_CHUNK_SIZE, export::RenderResult, import::FileError},
        },
    };
    pub use embedded_graphics::{draw_target::DrawTarget, pixelcolor::Rgb888};
}
