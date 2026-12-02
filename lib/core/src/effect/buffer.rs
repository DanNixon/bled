use super::{EnumVariantDef, FieldDef, FieldTypeDef};
use crate::RGB8;
use core::marker::PhantomData;
use heapless::String;
use thiserror::Error;

/// Errors returned when reading or writing a typed field in an effect buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BufferError {
    /// The field extends past the end of the buffer.
    #[error("field exceeds buffer bounds")]
    OutOfBounds,

    /// A byte-aligned field was given a non-byte-aligned bit offset.
    #[error("field bit offset is not byte-aligned")]
    Misaligned,

    /// The provided string or slice exceeds the field's capacity.
    #[error("value exceeds field capacity")]
    ValueTooLong,

    /// The buffer did not contain valid UTF-8 data.
    #[error("buffer contains invalid UTF-8")]
    InvalidUtf8,

    /// The buffer contained a byte that does not match any enum variant.
    #[error("invalid enum discriminant: {0}")]
    InvalidEnumValue(u8),
}

/// Marker type for a NUL-terminated/padded UTF-8 string field of up to `MAX_BYTES` bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf8<const MAX_BYTES: usize>;

/// Marker type for a fixed-length raw byte array field of `LEN` bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bytes<const LEN: usize>;

/// Marker wrapper allowing any [`BufferEnum`] to be used with [`Field<Enum<E>>`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Enum<E>(PhantomData<E>);

/// Trait implemented by `u8`-backed enums that can be stored in an effect buffer and described in its manifest.
pub trait BufferEnum: Sized + Copy {
    /// Manifest metadata for all supported variants of this enum.
    const VARIANTS: &'static [EnumVariantDef<'static>];

    /// Encode this variant as its raw `u8` discriminant.
    fn to_u8(self) -> u8;

    /// Decode a raw `u8` discriminant into this enum, if valid.
    fn from_u8(value: u8) -> Option<Self>;
}

/// Trait implemented by types that can be read from and written to an effect buffer via a [`Field`].
pub trait BufferValue {
    /// Manifest type descriptor corresponding to this value type.
    const FIELD_TYPE: FieldTypeDef<'static>;

    /// Value type returned when reading from a buffer.
    type Output;

    /// Value type accepted when writing to a buffer.
    type Input<'a>;

    /// Read a value from `buf` starting at `bit_offset`.
    fn read(buf: &[u8], bit_offset: u16) -> Result<Self::Output, BufferError>;

    /// Write `value` into `buf` starting at `bit_offset`.
    fn write(buf: &mut [u8], bit_offset: u16, value: Self::Input<'_>) -> Result<(), BufferError>;
}

fn byte_range(
    buf_len: usize,
    bit_offset: u16,
    byte_len: usize,
) -> Result<core::ops::Range<usize>, BufferError> {
    if !bit_offset.is_multiple_of(8) {
        return Err(BufferError::Misaligned);
    }
    let start = (bit_offset / 8) as usize;
    let end = start
        .checked_add(byte_len)
        .ok_or(BufferError::OutOfBounds)?;
    if end > buf_len {
        return Err(BufferError::OutOfBounds);
    }
    Ok(start..end)
}

impl BufferValue for bool {
    const FIELD_TYPE: FieldTypeDef<'static> = FieldTypeDef::Bool;
    type Output = bool;
    type Input<'a> = bool;

    fn read(buf: &[u8], bit_offset: u16) -> Result<Self::Output, BufferError> {
        let byte_idx = (bit_offset / 8) as usize;
        let bit_idx = (bit_offset % 8) as u8;
        let byte = buf.get(byte_idx).ok_or(BufferError::OutOfBounds)?;
        Ok((*byte & (1 << bit_idx)) != 0)
    }

    fn write(buf: &mut [u8], bit_offset: u16, value: Self::Input<'_>) -> Result<(), BufferError> {
        let byte_idx = (bit_offset / 8) as usize;
        let bit_idx = (bit_offset % 8) as u8;
        let byte = buf.get_mut(byte_idx).ok_or(BufferError::OutOfBounds)?;
        if value {
            *byte |= 1 << bit_idx;
        } else {
            *byte &= !(1 << bit_idx);
        }
        Ok(())
    }
}

macro_rules! impl_le_primitive {
    ($ty:ty, $variant:ident, $size:expr) => {
        impl BufferValue for $ty {
            const FIELD_TYPE: FieldTypeDef<'static> = FieldTypeDef::$variant;
            type Output = $ty;
            type Input<'a> = $ty;

            fn read(buf: &[u8], bit_offset: u16) -> Result<Self::Output, BufferError> {
                let range = byte_range(buf.len(), bit_offset, $size)?;
                let mut bytes = [0u8; $size];
                bytes.copy_from_slice(&buf[range]);
                Ok(<$ty>::from_le_bytes(bytes))
            }

            fn write(
                buf: &mut [u8],
                bit_offset: u16,
                value: Self::Input<'_>,
            ) -> Result<(), BufferError> {
                let range = byte_range(buf.len(), bit_offset, $size)?;
                buf[range].copy_from_slice(&value.to_le_bytes());
                Ok(())
            }
        }
    };
}

impl_le_primitive!(u8, U8, 1);
impl_le_primitive!(i8, I8, 1);
impl_le_primitive!(u16, U16, 2);
impl_le_primitive!(i16, I16, 2);
impl_le_primitive!(u32, U32, 4);
impl_le_primitive!(i32, I32, 4);
impl_le_primitive!(f32, F32, 4);

impl BufferValue for RGB8 {
    const FIELD_TYPE: FieldTypeDef<'static> = FieldTypeDef::Rgb8;
    type Output = RGB8;
    type Input<'a> = RGB8;

    fn read(buf: &[u8], bit_offset: u16) -> Result<Self::Output, BufferError> {
        let range = byte_range(buf.len(), bit_offset, 3)?;
        let slice = &buf[range];
        Ok(RGB8::new(slice[0], slice[1], slice[2]))
    }

    fn write(buf: &mut [u8], bit_offset: u16, value: Self::Input<'_>) -> Result<(), BufferError> {
        let range = byte_range(buf.len(), bit_offset, 3)?;
        buf[range].copy_from_slice(&[value.r, value.g, value.b]);
        Ok(())
    }
}

impl<const MAX_BYTES: usize> BufferValue for Utf8<MAX_BYTES> {
    const FIELD_TYPE: FieldTypeDef<'static> = {
        assert!(MAX_BYTES <= u16::MAX as usize, "Utf8 MAX_BYTES exceeds u16");
        FieldTypeDef::Utf8 {
            max_bytes: MAX_BYTES as u16,
        }
    };
    type Output = String<MAX_BYTES>;
    type Input<'a> = &'a str;

    fn read(buf: &[u8], bit_offset: u16) -> Result<Self::Output, BufferError> {
        let range = byte_range(buf.len(), bit_offset, MAX_BYTES)?;
        let raw = &buf[range];
        let end = raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len());
        let text = core::str::from_utf8(&raw[..end]).map_err(|_| BufferError::InvalidUtf8)?;
        let mut out = String::new();
        out.push_str(text).map_err(|_| BufferError::ValueTooLong)?;
        Ok(out)
    }

    fn write(buf: &mut [u8], bit_offset: u16, value: Self::Input<'_>) -> Result<(), BufferError> {
        let range = byte_range(buf.len(), bit_offset, MAX_BYTES)?;
        let bytes = value.as_bytes();
        if bytes.len() > MAX_BYTES {
            return Err(BufferError::ValueTooLong);
        }
        let slot = &mut buf[range];
        slot[..bytes.len()].copy_from_slice(bytes);
        slot[bytes.len()..].fill(0);
        Ok(())
    }
}

impl<const LEN: usize> BufferValue for Bytes<LEN> {
    const FIELD_TYPE: FieldTypeDef<'static> = {
        assert!(LEN <= u16::MAX as usize, "Bytes LEN exceeds u16");
        FieldTypeDef::Bytes { len: LEN as u16 }
    };
    type Output = [u8; LEN];
    type Input<'a> = [u8; LEN];

    fn read(buf: &[u8], bit_offset: u16) -> Result<Self::Output, BufferError> {
        let range = byte_range(buf.len(), bit_offset, LEN)?;
        let mut out = [0u8; LEN];
        out.copy_from_slice(&buf[range]);
        Ok(out)
    }

    fn write(buf: &mut [u8], bit_offset: u16, value: Self::Input<'_>) -> Result<(), BufferError> {
        let range = byte_range(buf.len(), bit_offset, LEN)?;
        buf[range].copy_from_slice(&value);
        Ok(())
    }
}

impl<E: BufferEnum> BufferValue for Enum<E> {
    const FIELD_TYPE: FieldTypeDef<'static> = FieldTypeDef::Enum {
        variants: E::VARIANTS,
    };
    type Output = E;
    type Input<'a> = E;

    fn read(buf: &[u8], bit_offset: u16) -> Result<Self::Output, BufferError> {
        let raw = u8::read(buf, bit_offset)?;
        E::from_u8(raw).ok_or(BufferError::InvalidEnumValue(raw))
    }

    fn write(buf: &mut [u8], bit_offset: u16, value: Self::Input<'_>) -> Result<(), BufferError> {
        u8::write(buf, bit_offset, value.to_u8())
    }
}

/// Declare a `#[repr(u8)]` enum that implements [`BufferEnum`] and [`BufferValue`].
#[macro_export]
macro_rules! buffer_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $(
                $disc:expr => $variant:ident ($label:expr $(, $desc:expr)? $(,)?)
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[repr(u8)]
        $vis enum $name {
            $(
                $variant = $disc,
            )*
        }

        impl $crate::effect::BufferEnum for $name {
            const VARIANTS: &'static [$crate::effect::EnumVariantDef<'static>] = &[
                $(
                    $crate::effect::EnumVariantDef::new($disc, $label)
                        $(.with_description($desc))*
                ),*
            ];

            fn to_u8(self) -> u8 {
                self as u8
            }

            fn from_u8(value: u8) -> Option<Self> {
                match value {
                    $(
                        $disc => Some(Self::$variant),
                    )*
                    _ => None,
                }
            }
        }

        impl $crate::effect::BufferValue for $name {
            const FIELD_TYPE: $crate::effect::FieldTypeDef<'static> =
                $crate::effect::FieldTypeDef::Enum {
                    variants: <Self as $crate::effect::BufferEnum>::VARIANTS,
                };
            type Output = Self;
            type Input<'a> = Self;

            fn read(
                buf: &[u8],
                bit_offset: u16,
            ) -> Result<Self::Output, $crate::effect::BufferError> {
                <$crate::effect::Enum<Self> as $crate::effect::BufferValue>::read(buf, bit_offset)
            }

            fn write(
                buf: &mut [u8],
                bit_offset: u16,
                value: Self::Input<'_>,
            ) -> Result<(), $crate::effect::BufferError> {
                <$crate::effect::Enum<Self> as $crate::effect::BufferValue>::write(
                    buf,
                    bit_offset,
                    value,
                )
            }
        }
    };
}

/// Typed compile-time descriptor for a command or parameter field in an effect buffer.
#[derive(Debug)]
pub struct Field<T> {
    bit_offset: u16,
    name: Option<&'static str>,
    description: Option<&'static str>,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Clone for Field<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Field<T> {}

impl<T: BufferValue> Field<T> {
    /// Create a descriptor located at the given zero-based byte offset.
    #[must_use]
    pub const fn at_byte(byte: u16) -> Self {
        let Some(bit_offset) = byte.checked_mul(8) else {
            panic!("byte offset overflows bit_offset");
        };
        Self {
            bit_offset,
            name: None,
            description: None,
            _marker: PhantomData,
        }
    }

    /// Attach an optional human-readable name for the effect manifest.
    #[must_use]
    pub const fn with_name(mut self, name: &'static str) -> Self {
        self.name = Some(name);
        self
    }

    /// Attach an optional user-friendly description for the effect manifest.
    #[must_use]
    pub const fn with_description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    /// Return the zero-based bit offset of this field.
    #[must_use]
    pub const fn bit_offset(&self) -> u16 {
        self.bit_offset
    }

    /// Convert this typed descriptor into a manifest [`FieldDef`].
    #[must_use]
    pub const fn manifest(&self) -> FieldDef<'static> {
        FieldDef {
            name: self.name,
            description: self.description,
            bit_offset: self.bit_offset,
            ty: T::FIELD_TYPE,
        }
    }
}

impl Field<bool> {
    /// Create a single-bit boolean descriptor at `byte` and bit index `bit` (`0..8`).
    #[must_use]
    pub const fn at_bit(byte: u16, bit: u8) -> Self {
        assert!(bit < 8, "bit index within byte must be < 8");
        let Some(base) = byte.checked_mul(8) else {
            panic!("byte offset overflows bit_offset");
        };
        let Some(bit_offset) = base.checked_add(bit as u16) else {
            panic!("bit offset overflows u16");
        };
        Self {
            bit_offset,
            name: None,
            description: None,
            _marker: PhantomData,
        }
    }
}

/// Read-only wrapper around an effect command or parameter byte slice.
#[derive(Debug, Clone, Copy)]
pub struct TypedBuffer<'a> {
    bytes: &'a [u8],
}

impl<'a> TypedBuffer<'a> {
    /// Wrap a raw byte slice.
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Access the underlying raw bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Return the buffer length in bytes.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Return `true` if the buffer has zero length.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Read a typed field from the buffer.
    pub fn get<T: BufferValue>(&self, field: &Field<T>) -> Result<T::Output, BufferError> {
        T::read(self.bytes, field.bit_offset)
    }

    /// Read a [`Utf8`] field, replacing any invalid UTF-8 sequences with `'?'`.
    pub fn get_utf8_lossy<const MAX_BYTES: usize>(
        &self,
        field: &Field<Utf8<MAX_BYTES>>,
    ) -> Result<String<MAX_BYTES>, BufferError> {
        let range = byte_range(self.bytes.len(), field.bit_offset, MAX_BYTES)?;
        let raw = &self.bytes[range];
        let end = raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len());
        let trimmed = &raw[..end];

        let mut out = String::new();
        for chunk in trimmed.utf8_chunks() {
            let _ = out.push_str(chunk.valid());
            if !chunk.invalid().is_empty() && out.len() < MAX_BYTES {
                let _ = out.push('?');
            }
        }
        Ok(out)
    }
}

/// Mutable wrapper around an effect command or parameter byte slice.
#[derive(Debug)]
pub struct TypedBufferMut<'a> {
    bytes: &'a mut [u8],
}

impl<'a> TypedBufferMut<'a> {
    /// Wrap a mutable raw byte slice.
    #[must_use]
    pub const fn new(bytes: &'a mut [u8]) -> Self {
        Self { bytes }
    }

    /// Borrow as an immutable [`TypedBuffer`].
    #[must_use]
    pub const fn as_typed(&self) -> TypedBuffer<'_> {
        TypedBuffer::new(self.bytes)
    }

    /// Access the underlying raw bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.bytes
    }

    /// Mutably access the underlying raw bytes.
    #[must_use]
    pub const fn as_bytes_mut(&mut self) -> &mut [u8] {
        self.bytes
    }

    /// Return the buffer length in bytes.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Return `true` if the buffer has zero length.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Fill the entire buffer with `value`.
    pub fn fill(&mut self, value: u8) {
        self.bytes.fill(value);
    }

    /// Read a typed field from the buffer.
    pub fn get<T: BufferValue>(&self, field: &Field<T>) -> Result<T::Output, BufferError> {
        T::read(self.bytes, field.bit_offset)
    }

    /// Read a [`Utf8`] field, replacing any invalid UTF-8 sequences with `'?'`.
    pub fn get_utf8_lossy<const MAX_BYTES: usize>(
        &self,
        field: &Field<Utf8<MAX_BYTES>>,
    ) -> Result<String<MAX_BYTES>, BufferError> {
        self.as_typed().get_utf8_lossy(field)
    }

    /// Write a typed field into the buffer.
    pub fn set<T: BufferValue>(
        &mut self,
        field: &Field<T>,
        value: T::Input<'_>,
    ) -> Result<(), BufferError> {
        T::write(self.bytes, field.bit_offset, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    buffer_enum! {
        enum TestMode {
            0 => Solid ("Solid", "Constant colour"),
            2 => Pulse ("Pulse"),
        }
    }

    #[test]
    fn reads_and_writes_bit_packed_bools_without_clobbering_neighbours() {
        const FLAG_A: Field<bool> = Field::at_bit(0, 0).with_name("A");
        const FLAG_B: Field<bool> = Field::at_bit(0, 2);
        const FLAG_C: Field<bool> = Field::at_bit(1, 7);

        let mut raw = [0u8; 2];
        let mut buf = TypedBufferMut::new(&mut raw);

        buf.set(&FLAG_A, true).unwrap();
        buf.set(&FLAG_B, true).unwrap();
        buf.set(&FLAG_C, true).unwrap();
        assert_eq!(buf.as_bytes(), &[0b0000_0101, 0b1000_0000]);
        assert_eq!(buf.get(&FLAG_A), Ok(true));
        assert_eq!(buf.get(&FLAG_B), Ok(true));
        assert_eq!(buf.get(&FLAG_C), Ok(true));

        buf.set(&FLAG_A, false).unwrap();
        assert_eq!(buf.as_bytes(), &[0b0000_0100, 0b1000_0000]);
        assert_eq!(buf.get(&FLAG_A), Ok(false));
        assert_eq!(buf.get(&FLAG_B), Ok(true));
    }

    #[test]
    fn reads_and_writes_primitives_rgb8_and_bytes() {
        const U16_F: Field<u16> = Field::at_byte(0);
        const I16_F: Field<i16> = Field::at_byte(2);
        const F32_F: Field<f32> = Field::at_byte(4);
        const RGB_F: Field<RGB8> = Field::at_byte(8);
        const RAW_F: Field<Bytes<3>> = Field::at_byte(11);

        let mut raw = [0u8; 14];
        let mut buf = TypedBufferMut::new(&mut raw);

        buf.set(&U16_F, 500).unwrap();
        buf.set(&I16_F, -1234).unwrap();
        buf.set(&F32_F, 1.5).unwrap();
        buf.set(&RGB_F, RGB8::new(10, 20, 30)).unwrap();
        buf.set(&RAW_F, [0xAA, 0xBB, 0xCC]).unwrap();

        let view = buf.as_typed();
        assert_eq!(view.get(&U16_F), Ok(500));
        assert_eq!(view.get(&I16_F), Ok(-1234));
        assert_eq!(view.get(&F32_F), Ok(1.5));
        assert_eq!(view.get(&RGB_F), Ok(RGB8::new(10, 20, 30)));
        assert_eq!(view.get(&RAW_F), Ok([0xAA, 0xBB, 0xCC]));
    }

    #[test]
    fn reads_and_writes_utf8_with_nul_padding_and_lossy_fallback() {
        const TEXT: Field<Utf8<8>> = Field::at_byte(0).with_name("Text");

        let mut raw = [b'x'; 8];
        let mut buf = TypedBufferMut::new(&mut raw);

        buf.set(&TEXT, "Hello").unwrap();
        assert_eq!(buf.as_bytes(), b"Hello\0\0\0");
        assert_eq!(buf.get(&TEXT).unwrap().as_str(), "Hello");
        assert_eq!(buf.get(&TEXT).unwrap().as_str(), "Hello");

        assert_eq!(buf.set(&TEXT, "123456789"), Err(BufferError::ValueTooLong));

        buf.as_bytes_mut()[..4].copy_from_slice(&[b'a', 0xff, b'b', 0]);
        assert_eq!(buf.get(&TEXT), Err(BufferError::InvalidUtf8));
        assert_eq!(buf.get_utf8_lossy(&TEXT).unwrap().as_str(), "a?b");
    }

    #[test]
    fn reads_and_writes_enums_and_rejects_unknown_values() {
        const MODE: Field<TestMode> = Field::at_byte(0)
            .with_name("Mode")
            .with_description("Lighting mode");

        let mut raw = [0u8; 1];
        let mut buf = TypedBufferMut::new(&mut raw);

        buf.set(&MODE, TestMode::Pulse).unwrap();
        assert_eq!(buf.as_bytes(), &[2]);
        assert_eq!(buf.get(&MODE), Ok(TestMode::Pulse));

        buf.as_bytes_mut()[0] = 99;
        assert_eq!(buf.get(&MODE), Err(BufferError::InvalidEnumValue(99)));

        let def = MODE.manifest();
        assert_eq!(def.name, Some("Mode"));
        assert_eq!(def.description, Some("Lighting mode"));
        assert!(matches!(def.ty, FieldTypeDef::Enum { variants } if variants.len() == 2));
    }

    #[test]
    fn rejects_out_of_bounds_access() {
        const TOO_BIG: Field<u16> = Field::at_byte(1);
        let mut raw = [0u8; 2];
        let mut buf = TypedBufferMut::new(&mut raw);
        assert_eq!(buf.get(&TOO_BIG), Err(BufferError::OutOfBounds));
        assert_eq!(buf.set(&TOO_BIG, 42), Err(BufferError::OutOfBounds));
    }
}
