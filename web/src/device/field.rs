//! Reads and writes typed effect command/parameter fields within a raw byte buffer, per an effect's [`FieldDescriptor`].

use bled_core::{
    RGB8,
    effect::{FieldDescriptor, FieldType},
};

/// A field's value, decoded from or ready to encode into a buffer.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Bool(bool),
    /// Every integer type (`U8`..`I32`) is represented as `i64`, wide enough for all of them;
    /// range is validated against the specific type on write.
    Int(i64),
    Float(f32),
    Rgb(RGB8),
    /// UTF-8 text, NUL-padded/truncated to the field's `max_bytes` on write.
    Text(String),
    /// Raw bytes, exactly the field's declared length.
    Bytes(Vec<u8>),
    /// The raw stored byte of an enum field (not necessarily a known variant).
    Enum(u8),
}

fn field_label(field: &FieldDescriptor, index: usize) -> String {
    field
        .name()
        .clone()
        .unwrap_or_else(|| format!("Field {}", index + 1))
}

/// Byte range `[start, end)` within the buffer `ty` at `bit_offset` must occupy for every type except [`FieldType::Bool`],
/// which addresses a single bit.
fn byte_range(
    buffer_len: usize,
    bit_offset: u16,
    len: usize,
    label: &str,
) -> Result<(usize, usize), String> {
    if !bit_offset.is_multiple_of(8) {
        return Err(format!(
            "{label}: bit offset {bit_offset} is not byte-aligned"
        ));
    }
    let start = bit_offset as usize / 8;
    let end = start
        .checked_add(len)
        .ok_or_else(|| format!("{label}: field length overflows"))?;
    if end > buffer_len {
        return Err(format!(
            "{label}: field at byte {start} ({len} B) exceeds buffer length ({buffer_len} B)"
        ));
    }
    Ok((start, end))
}

macro_rules! int_spec {
    ($ty:ty) => {
        (
            i64::from(<$ty>::MIN),
            i64::from(<$ty>::MAX),
            size_of::<$ty>(),
        )
    };
}

/// `(min, max, byte length)` for each supported integer [`FieldType`].
fn int_spec(ty: &FieldType) -> Option<(i64, i64, usize)> {
    match ty {
        FieldType::U8 => Some(int_spec!(u8)),
        FieldType::I8 => Some(int_spec!(i8)),
        FieldType::U16 => Some(int_spec!(u16)),
        FieldType::I16 => Some(int_spec!(i16)),
        FieldType::U32 => Some((0, i64::from(u32::MAX), 4)),
        FieldType::I32 => Some(int_spec!(i32)),
        _ => None,
    }
}

/// Reads `field`'s current value out of `buffer`.
pub fn read_field(
    buffer: &[u8],
    field: &FieldDescriptor,
    index: usize,
) -> Result<FieldValue, String> {
    let label = field_label(field, index);
    let bit_offset = *field.bit_offset();

    match field.ty() {
        FieldType::Bool => {
            let byte_index = bit_offset as usize / 8;
            let bit_index = bit_offset % 8;
            let byte = *buffer
                .get(byte_index)
                .ok_or_else(|| format!("{label}: bit {bit_offset} exceeds buffer length"))?;
            Ok(FieldValue::Bool(byte & (1 << bit_index) != 0))
        }
        ty @ (FieldType::U8
        | FieldType::I8
        | FieldType::U16
        | FieldType::I16
        | FieldType::U32
        | FieldType::I32) => {
            let (_, _, len) = int_spec(ty).expect("int_spec covers every integer FieldType");
            let (start, end) = byte_range(buffer.len(), bit_offset, len, &label)?;
            let bytes = &buffer[start..end];
            let value = match ty {
                FieldType::U8 => i64::from(bytes[0]),
                FieldType::I8 => i64::from(bytes[0] as i8),
                FieldType::U16 => i64::from(u16::from_le_bytes([bytes[0], bytes[1]])),
                FieldType::I16 => i64::from(i16::from_le_bytes([bytes[0], bytes[1]])),
                FieldType::U32 => {
                    i64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                }
                FieldType::I32 => {
                    i64::from(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                }
                _ => unreachable!(),
            };
            Ok(FieldValue::Int(value))
        }
        FieldType::F32 => {
            let (start, end) = byte_range(buffer.len(), bit_offset, 4, &label)?;
            let bytes = &buffer[start..end];
            Ok(FieldValue::Float(f32::from_le_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3],
            ])))
        }
        FieldType::Rgb8 => {
            let (start, _) = byte_range(buffer.len(), bit_offset, 3, &label)?;
            Ok(FieldValue::Rgb(RGB8::new(
                buffer[start],
                buffer[start + 1],
                buffer[start + 2],
            )))
        }
        FieldType::Utf8 { max_bytes } => {
            let (start, end) = byte_range(buffer.len(), bit_offset, *max_bytes as usize, &label)?;
            let slice = &buffer[start..end];
            let nul = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
            let text = core::str::from_utf8(&slice[..nul])
                .map_err(|_| format!("{label}: stored text is not valid UTF-8"))?;
            Ok(FieldValue::Text(text.to_string()))
        }
        FieldType::Bytes { len } => {
            let (start, end) = byte_range(buffer.len(), bit_offset, *len as usize, &label)?;
            Ok(FieldValue::Bytes(buffer[start..end].to_vec()))
        }
        FieldType::Enum { .. } => {
            let (start, _) = byte_range(buffer.len(), bit_offset, 1, &label)?;
            Ok(FieldValue::Enum(buffer[start]))
        }
    }
}

/// Writes `value` into `field`'s location in `buffer`.
pub fn write_field(
    buffer: &mut [u8],
    field: &FieldDescriptor,
    index: usize,
    value: &FieldValue,
) -> Result<(), String> {
    let label = field_label(field, index);
    let bit_offset = *field.bit_offset();

    match (field.ty(), value) {
        (FieldType::Bool, FieldValue::Bool(set)) => {
            let byte_index = bit_offset as usize / 8;
            let bit_index = bit_offset % 8;
            let byte = buffer
                .get_mut(byte_index)
                .ok_or_else(|| format!("{label}: bit {bit_offset} exceeds buffer length"))?;
            if *set {
                *byte |= 1 << bit_index;
            } else {
                *byte &= !(1 << bit_index);
            }
            Ok(())
        }
        (
            ty @ (FieldType::U8
            | FieldType::I8
            | FieldType::U16
            | FieldType::I16
            | FieldType::U32
            | FieldType::I32),
            FieldValue::Int(raw),
        ) => {
            let (min, max, len) = int_spec(ty).expect("int_spec covers every integer FieldType");
            if *raw < min || *raw > max {
                return Err(format!("{label}: value must be between {min} and {max}"));
            }
            let (start, _) = byte_range(buffer.len(), bit_offset, len, &label)?;
            match ty {
                FieldType::U8 => buffer[start] = *raw as u8,
                FieldType::I8 => buffer[start] = (*raw as i8) as u8,
                FieldType::U16 => {
                    buffer[start..start + 2].copy_from_slice(&(*raw as u16).to_le_bytes())
                }
                FieldType::I16 => {
                    buffer[start..start + 2].copy_from_slice(&(*raw as i16).to_le_bytes())
                }
                FieldType::U32 => {
                    buffer[start..start + 4].copy_from_slice(&(*raw as u32).to_le_bytes())
                }
                FieldType::I32 => {
                    buffer[start..start + 4].copy_from_slice(&(*raw as i32).to_le_bytes())
                }
                _ => unreachable!(),
            }
            Ok(())
        }
        (FieldType::F32, FieldValue::Float(raw)) => {
            let (start, _) = byte_range(buffer.len(), bit_offset, 4, &label)?;
            buffer[start..start + 4].copy_from_slice(&raw.to_le_bytes());
            Ok(())
        }
        (FieldType::Rgb8, FieldValue::Rgb(rgb)) => {
            let (start, _) = byte_range(buffer.len(), bit_offset, 3, &label)?;
            buffer[start] = rgb.r;
            buffer[start + 1] = rgb.g;
            buffer[start + 2] = rgb.b;
            Ok(())
        }
        (FieldType::Utf8 { max_bytes }, FieldValue::Text(text)) => {
            let (start, end) = byte_range(buffer.len(), bit_offset, *max_bytes as usize, &label)?;
            let encoded = text.as_bytes();
            if encoded.len() > *max_bytes as usize {
                return Err(format!(
                    "{label}: text is {} UTF-8 bytes, maximum is {max_bytes} bytes",
                    encoded.len()
                ));
            }
            let slot = &mut buffer[start..end];
            slot.fill(0);
            slot[..encoded.len()].copy_from_slice(encoded);
            Ok(())
        }
        (FieldType::Bytes { len }, FieldValue::Bytes(bytes)) => {
            if bytes.len() != *len as usize {
                return Err(format!(
                    "{label}: expected exactly {len} byte(s), got {}",
                    bytes.len()
                ));
            }
            let (start, end) = byte_range(buffer.len(), bit_offset, *len as usize, &label)?;
            buffer[start..end].copy_from_slice(bytes);
            Ok(())
        }
        (FieldType::Enum { .. }, FieldValue::Enum(raw)) => {
            let (start, _) = byte_range(buffer.len(), bit_offset, 1, &label)?;
            buffer[start] = *raw;
            Ok(())
        }
        _ => Err(format!("{label}: value does not match the field's type")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bled_core::effect::EnumVariantDescriptor;

    fn field(bit_offset: u16, ty: FieldType) -> FieldDescriptor {
        FieldDescriptor::new(None, None, bit_offset, ty)
    }

    #[test]
    fn bool_reads_and_writes_a_single_bit_without_disturbing_siblings() {
        let f = field(11, FieldType::Bool);
        let mut buffer = [0u8, 0u8];
        write_field(&mut buffer, &f, 0, &FieldValue::Bool(true)).unwrap();
        assert_eq!(buffer, [0b0000_0000, 0b0000_1000]);
        assert_eq!(read_field(&buffer, &f, 0).unwrap(), FieldValue::Bool(true));

        write_field(&mut buffer, &f, 0, &FieldValue::Bool(false)).unwrap();
        assert_eq!(buffer, [0, 0]);
    }

    #[test]
    fn u8_round_trips() {
        let f = field(0, FieldType::U8);
        let mut buffer = [0u8];
        write_field(&mut buffer, &f, 0, &FieldValue::Int(200)).unwrap();
        assert_eq!(buffer, [200]);
        assert_eq!(read_field(&buffer, &f, 0).unwrap(), FieldValue::Int(200));
        assert!(write_field(&mut buffer, &f, 0, &FieldValue::Int(256)).is_err());
        assert!(write_field(&mut buffer, &f, 0, &FieldValue::Int(-1)).is_err());
    }

    #[test]
    fn i8_round_trips_negative_values() {
        let f = field(0, FieldType::I8);
        let mut buffer = [0u8];
        write_field(&mut buffer, &f, 0, &FieldValue::Int(-100)).unwrap();
        assert_eq!(read_field(&buffer, &f, 0).unwrap(), FieldValue::Int(-100));
        assert!(write_field(&mut buffer, &f, 0, &FieldValue::Int(200)).is_err());
    }

    #[test]
    fn u16_is_little_endian() {
        let f = field(0, FieldType::U16);
        let mut buffer = [0u8; 2];
        write_field(&mut buffer, &f, 0, &FieldValue::Int(0x1234)).unwrap();
        assert_eq!(buffer, [0x34, 0x12]);
        assert_eq!(read_field(&buffer, &f, 0).unwrap(), FieldValue::Int(0x1234));
    }

    #[test]
    fn i16_round_trips_negative_values() {
        let f = field(0, FieldType::I16);
        let mut buffer = [0u8; 2];
        write_field(&mut buffer, &f, 0, &FieldValue::Int(-30000)).unwrap();
        assert_eq!(read_field(&buffer, &f, 0).unwrap(), FieldValue::Int(-30000));
    }

    #[test]
    fn u32_and_i32_round_trip() {
        let f = field(0, FieldType::U32);
        let mut buffer = [0u8; 4];
        write_field(&mut buffer, &f, 0, &FieldValue::Int(4_000_000_000)).unwrap();
        assert_eq!(
            read_field(&buffer, &f, 0).unwrap(),
            FieldValue::Int(4_000_000_000)
        );

        let f = field(0, FieldType::I32);
        let mut buffer = [0u8; 4];
        write_field(&mut buffer, &f, 0, &FieldValue::Int(-2_000_000_000)).unwrap();
        assert_eq!(
            read_field(&buffer, &f, 0).unwrap(),
            FieldValue::Int(-2_000_000_000)
        );
    }

    #[test]
    fn f32_round_trips() {
        let f = field(0, FieldType::F32);
        let mut buffer = [0u8; 4];
        write_field(&mut buffer, &f, 0, &FieldValue::Float(3.5)).unwrap();
        assert_eq!(read_field(&buffer, &f, 0).unwrap(), FieldValue::Float(3.5));
    }

    #[test]
    fn rgb8_round_trips() {
        let f = field(0, FieldType::Rgb8);
        let mut buffer = [0u8; 3];
        write_field(&mut buffer, &f, 0, &FieldValue::Rgb(RGB8::new(1, 2, 3))).unwrap();
        assert_eq!(buffer, [1, 2, 3]);
        assert_eq!(
            read_field(&buffer, &f, 0).unwrap(),
            FieldValue::Rgb(RGB8::new(1, 2, 3))
        );
    }

    #[test]
    fn utf8_pads_with_nul_and_truncates_on_read_at_first_nul() {
        let f = field(0, FieldType::Utf8 { max_bytes: 8 });
        let mut buffer = [0xffu8; 8];
        write_field(&mut buffer, &f, 0, &FieldValue::Text("hi".to_string())).unwrap();
        assert_eq!(&buffer, b"hi\0\0\0\0\0\0");
        assert_eq!(
            read_field(&buffer, &f, 0).unwrap(),
            FieldValue::Text("hi".to_string())
        );
    }

    #[test]
    fn utf8_rejects_text_over_the_limit() {
        let f = field(0, FieldType::Utf8 { max_bytes: 2 });
        let mut buffer = [0u8; 2];
        assert!(write_field(&mut buffer, &f, 0, &FieldValue::Text("abc".to_string())).is_err());
    }

    #[test]
    fn bytes_requires_exact_length() {
        let f = field(0, FieldType::Bytes { len: 3 });
        let mut buffer = [0u8; 3];
        write_field(&mut buffer, &f, 0, &FieldValue::Bytes(vec![1, 2, 3])).unwrap();
        assert_eq!(buffer, [1, 2, 3]);
        assert_eq!(
            read_field(&buffer, &f, 0).unwrap(),
            FieldValue::Bytes(vec![1, 2, 3])
        );
        assert!(write_field(&mut buffer, &f, 0, &FieldValue::Bytes(vec![1, 2])).is_err());
    }

    #[test]
    fn enum_reads_and_writes_the_raw_byte() {
        let variants = vec![EnumVariantDescriptor::new(0, "Static".to_string(), None)];
        let f = field(0, FieldType::Enum { variants });
        let mut buffer = [0u8; 1];
        write_field(&mut buffer, &f, 0, &FieldValue::Enum(1)).unwrap();
        assert_eq!(read_field(&buffer, &f, 0).unwrap(), FieldValue::Enum(1));
    }

    #[test]
    fn non_byte_aligned_offset_is_rejected_for_non_bool_fields() {
        let f = field(3, FieldType::U8);
        let buffer = [0u8; 2];
        assert!(read_field(&buffer, &f, 0).is_err());
    }

    #[test]
    fn field_exceeding_buffer_length_is_rejected() {
        let f = field(0, FieldType::U32);
        let buffer = [0u8; 2];
        assert!(read_field(&buffer, &f, 0).is_err());
    }
}
