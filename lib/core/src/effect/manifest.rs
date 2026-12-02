use crate::{NameString, config::MAX_NAME_LEN};
use getset::Getters;
use serde::{Deserialize, Serialize};

#[cfg(feature = "alloc")]
mod storage {
    /// Growable list used for decoded manifest descriptors; the capacity is ignored.
    pub type List<T, const N: usize> = alloc::vec::Vec<T>;

    /// Owned text used for decoded manifest names; the capacity is ignored.
    pub type Text<const N: usize> = alloc::string::String;
}

#[cfg(not(feature = "alloc"))]
mod storage {
    /// Fixed-capacity list used for decoded manifest descriptors.
    pub type List<T, const N: usize> = heapless::Vec<T, N>;

    /// Fixed-capacity text used for decoded manifest names.
    pub type Text<const N: usize> = heapless::String<N>;
}

use storage::{List, Text};

/// Maximum number of command descriptors in an effect manifest.
pub const MAX_COMMAND_DESCRIPTORS: usize = 16;

/// Maximum number of parameter descriptors in an effect manifest.
pub const MAX_PARAMETER_DESCRIPTORS: usize = 32;

/// Maximum number of enum variants in a single field descriptor.
pub const MAX_ENUM_VARIANTS: usize = 16;

/// Maximum byte length of a field or enum variant name in an effect manifest.
pub const MAX_FIELD_NAME_LEN: usize = 32;

/// Maximum byte length of a field or enum variant description in an effect manifest.
pub const MAX_FIELD_DESCRIPTION_LEN: usize = 64;

/// Description of an effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Getters)]
#[cfg_attr(all(feature = "defmt", not(feature = "alloc")), derive(defmt::Format))]
#[getset(get = "pub")]
pub struct EffectManifest {
    /// Human-readable effect name.
    name: NameString,

    /// Descriptors for the commands supported by this effect.
    command_descriptors: List<FieldDescriptor, MAX_COMMAND_DESCRIPTORS>,

    /// Descriptors for the parameters supported by this effect.
    parameter_descriptors: List<FieldDescriptor, MAX_PARAMETER_DESCRIPTORS>,
}

impl EffectManifest {
    /// Create a new effect manifest.
    #[must_use]
    pub const fn new(
        name: NameString,
        command_descriptors: List<FieldDescriptor, MAX_COMMAND_DESCRIPTORS>,
        parameter_descriptors: List<FieldDescriptor, MAX_PARAMETER_DESCRIPTORS>,
    ) -> Self {
        Self {
            name,
            command_descriptors,
            parameter_descriptors,
        }
    }
}

/// Describes a typed command or parameter field in an effect's buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Getters)]
#[cfg_attr(all(feature = "defmt", not(feature = "alloc")), derive(defmt::Format))]
#[getset(get = "pub")]
pub struct FieldDescriptor {
    /// Optional human-readable field name.
    name: Option<Text<MAX_FIELD_NAME_LEN>>,

    /// Optional user-friendly description of the field.
    description: Option<Text<MAX_FIELD_DESCRIPTION_LEN>>,

    /// Zero-based bit offset of the field within its buffer.
    bit_offset: u16,

    /// Value type of the field.
    ty: FieldType,
}

impl FieldDescriptor {
    /// Create a new field descriptor.
    #[must_use]
    pub const fn new(
        name: Option<Text<MAX_FIELD_NAME_LEN>>,
        description: Option<Text<MAX_FIELD_DESCRIPTION_LEN>>,
        bit_offset: u16,
        ty: FieldType,
    ) -> Self {
        Self {
            name,
            description,
            bit_offset,
            ty,
        }
    }
}

/// Supported value types for effect command and parameter fields.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(all(feature = "defmt", not(feature = "alloc")), derive(defmt::Format))]
pub enum FieldType {
    /// Single-bit boolean flag.
    Bool,
    /// Unsigned 8-bit integer.
    U8,
    /// Signed 8-bit integer.
    I8,
    /// Unsigned 16-bit little-endian integer.
    U16,
    /// Signed 16-bit little-endian integer.
    I16,
    /// Unsigned 32-bit little-endian integer.
    U32,
    /// Signed 32-bit little-endian integer.
    I32,
    /// 32-bit little-endian IEEE 754 floating-point number.
    F32,
    /// 24-bit RGB colour (`[r, g, b]`).
    Rgb8,
    /// NUL-terminated/padded UTF-8 string up to `max_bytes` bytes.
    Utf8 { max_bytes: u16 },
    /// Fixed-length raw byte array.
    Bytes { len: u16 },
    /// Unsigned 8-bit enumeration with named variants.
    Enum {
        variants: List<EnumVariantDescriptor, MAX_ENUM_VARIANTS>,
    },
}

/// Describes a single variant of an [`FieldType::Enum`] field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Getters)]
#[cfg_attr(all(feature = "defmt", not(feature = "alloc")), derive(defmt::Format))]
#[getset(get = "pub")]
pub struct EnumVariantDescriptor {
    /// Raw byte value stored in the buffer for this variant.
    value: u8,

    /// Human-readable variant name.
    name: Text<MAX_FIELD_NAME_LEN>,

    /// Optional user-friendly description of this variant.
    description: Option<Text<MAX_FIELD_DESCRIPTION_LEN>>,
}

impl EnumVariantDescriptor {
    /// Create a new enum variant descriptor.
    #[must_use]
    pub const fn new(
        value: u8,
        name: Text<MAX_FIELD_NAME_LEN>,
        description: Option<Text<MAX_FIELD_DESCRIPTION_LEN>>,
    ) -> Self {
        Self {
            value,
            name,
            description,
        }
    }
}

/// Compile-time enum variant definition used to build a [`ManifestDef`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnumVariantDef<'a> {
    pub value: u8,
    pub name: &'a str,
    pub description: Option<&'a str>,
}

impl<'a> EnumVariantDef<'a> {
    /// Create a new enum variant definition.
    #[must_use]
    pub const fn new(value: u8, name: &'a str) -> Self {
        Self {
            value,
            name,
            description: None,
        }
    }

    /// Attach a user-friendly description to this enum variant.
    #[must_use]
    pub const fn with_description(mut self, description: &'a str) -> Self {
        self.description = Some(description);
        self
    }

    const fn validate(&self) {
        assert!(
            self.name.len() <= MAX_FIELD_NAME_LEN,
            "enum variant name exceeds MAX_FIELD_NAME_LEN"
        );
        if let Some(desc) = self.description {
            assert!(
                desc.len() <= MAX_FIELD_DESCRIPTION_LEN,
                "enum variant description exceeds MAX_FIELD_DESCRIPTION_LEN"
            );
        }
    }
}

/// Compile-time field type definition matching [`FieldType`] in Postcard encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldTypeDef<'a> {
    Bool,
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    F32,
    Rgb8,
    Utf8 { max_bytes: u16 },
    Bytes { len: u16 },
    Enum { variants: &'a [EnumVariantDef<'a>] },
}

impl FieldTypeDef<'_> {
    const fn variant_index(&self) -> u32 {
        match self {
            Self::Bool => 0,
            Self::U8 => 1,
            Self::I8 => 2,
            Self::U16 => 3,
            Self::I16 => 4,
            Self::U32 => 5,
            Self::I32 => 6,
            Self::F32 => 7,
            Self::Rgb8 => 8,
            Self::Utf8 { .. } => 9,
            Self::Bytes { .. } => 10,
            Self::Enum { .. } => 11,
        }
    }

    /// Number of bits occupied by a field of this type.
    #[must_use]
    pub const fn bit_len(&self) -> usize {
        match self {
            Self::Bool => 1,
            Self::U8 | Self::I8 | Self::Enum { .. } => 8,
            Self::U16 | Self::I16 => 16,
            Self::U32 | Self::I32 | Self::F32 => 32,
            Self::Rgb8 => 24,
            Self::Utf8 { max_bytes } => *max_bytes as usize * 8,
            Self::Bytes { len } => *len as usize * 8,
        }
    }

    const fn validate(&self) {
        if let Self::Enum { variants } = self {
            assert!(
                variants.len() <= MAX_ENUM_VARIANTS,
                "enum variant count exceeds MAX_ENUM_VARIANTS"
            );
            let mut i = 0;
            while i < variants.len() {
                variants[i].validate();
                i += 1;
            }
        }
    }
}

/// Compile-time field descriptor used to build a [`ManifestDef`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldDef<'a> {
    pub name: Option<&'a str>,
    pub description: Option<&'a str>,
    pub bit_offset: u16,
    pub ty: FieldTypeDef<'a>,
}

impl FieldDef<'_> {
    /// Zero-based bit index one past the last bit occupied by this field.
    #[must_use]
    pub const fn bit_end(&self) -> usize {
        self.bit_offset as usize + self.ty.bit_len()
    }

    const fn validate(&self) {
        if let Some(name) = self.name {
            assert!(
                name.len() <= MAX_FIELD_NAME_LEN,
                "field name exceeds MAX_FIELD_NAME_LEN"
            );
        }
        if let Some(desc) = self.description {
            assert!(
                desc.len() <= MAX_FIELD_DESCRIPTION_LEN,
                "field description exceeds MAX_FIELD_DESCRIPTION_LEN"
            );
        }
        self.ty.validate();
    }
}

/// Compile-time effect manifest definition that can be Postcard-encoded in `const` contexts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManifestDef<'a> {
    pub name: &'a str,
    pub commands: &'a [FieldDef<'a>],
    pub parameters: &'a [FieldDef<'a>],
}

impl<'a> ManifestDef<'a> {
    /// Create a new compile-time manifest definition with no commands or parameters.
    #[must_use]
    pub const fn new(name: &'a str) -> Self {
        Self {
            name,
            commands: &[],
            parameters: &[],
        }
    }

    /// Set the command field descriptors for this manifest.
    #[must_use]
    pub const fn commands(mut self, commands: &'a [FieldDef<'a>]) -> Self {
        self.commands = commands;
        self
    }

    /// Set the parameter field descriptors for this manifest.
    #[must_use]
    pub const fn parameters(mut self, parameters: &'a [FieldDef<'a>]) -> Self {
        self.parameters = parameters;
        self
    }

    /// Minimum command buffer size in bytes required to hold every command field.
    #[must_use]
    pub const fn command_bytes(&self) -> usize {
        buffer_bytes(self.commands)
    }

    /// Minimum parameter buffer size in bytes required to hold every parameter field.
    #[must_use]
    pub const fn parameter_bytes(&self) -> usize {
        buffer_bytes(self.parameters)
    }

    const fn validate(&self) {
        assert!(
            self.name.len() <= MAX_NAME_LEN,
            "effect manifest name exceeds MAX_NAME_LEN"
        );
        assert!(
            self.commands.len() <= MAX_COMMAND_DESCRIPTORS,
            "command descriptor count exceeds MAX_COMMAND_DESCRIPTORS"
        );
        assert!(
            self.parameters.len() <= MAX_PARAMETER_DESCRIPTORS,
            "parameter descriptor count exceeds MAX_PARAMETER_DESCRIPTORS"
        );

        let mut i = 0;
        while i < self.commands.len() {
            self.commands[i].validate();
            i += 1;
        }
        let mut j = 0;
        while j < self.parameters.len() {
            self.parameters[j].validate();
            j += 1;
        }
    }

    /// Compute the exact Postcard-encoded byte length of this manifest.
    #[must_use]
    pub const fn encoded_len(&self) -> usize {
        self.validate();
        let mut encoder = ConstEncoder::counting();
        encoder.encode_manifest(self);
        encoder.pos
    }

    /// Encode this manifest into a fixed-size Postcard byte array at compile time.
    ///
    /// `N` must equal [`Self::encoded_len`].
    #[must_use]
    pub const fn encode_postcard<const N: usize>(&self) -> [u8; N] {
        self.validate();
        let mut buf = [0u8; N];
        let mut encoder = ConstEncoder::writing(&mut buf);
        encoder.encode_manifest(self);
        assert!(
            encoder.pos == N,
            "encoded length mismatch with ConstEncoder buffer size"
        );
        buf
    }
}

const fn buffer_bytes(fields: &[FieldDef<'_>]) -> usize {
    let mut bits = 0;
    let mut i = 0;
    while i < fields.len() {
        let end = fields[i].bit_end();
        if end > bits {
            bits = end;
        }
        i += 1;
    }
    bits.div_ceil(8)
}

struct ConstEncoder<'a> {
    buf: Option<&'a mut [u8]>,
    pos: usize,
}

impl<'a> ConstEncoder<'a> {
    const fn counting() -> Self {
        Self { buf: None, pos: 0 }
    }

    const fn writing(buf: &'a mut [u8]) -> Self {
        Self {
            buf: Some(buf),
            pos: 0,
        }
    }

    const fn push_byte(&mut self, byte: u8) {
        if let Some(ref mut buf) = self.buf {
            buf[self.pos] = byte;
        }
        self.pos += 1;
    }

    const fn push_bytes(&mut self, bytes: &[u8]) {
        let mut i = 0;
        while i < bytes.len() {
            self.push_byte(bytes[i]);
            i += 1;
        }
    }

    const fn push_varint_u32(&mut self, mut value: u32) {
        loop {
            let low = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                self.push_byte(low);
                break;
            }
            self.push_byte(low | 0x80);
        }
    }

    const fn push_varint_usize(&mut self, value: usize) {
        assert!(value <= u32::MAX as usize, "varint value exceeds u32 range");
        self.push_varint_u32(value as u32);
    }

    const fn push_str(&mut self, s: &str) {
        self.push_varint_usize(s.len());
        self.push_bytes(s.as_bytes());
    }

    const fn push_opt_str(&mut self, opt: Option<&str>) {
        match opt {
            None => self.push_byte(0),
            Some(s) => {
                self.push_byte(1);
                self.push_str(s);
            }
        }
    }

    const fn encode_enum_variant(&mut self, variant: &EnumVariantDef<'_>) {
        self.push_byte(variant.value);
        self.push_str(variant.name);
        self.push_opt_str(variant.description);
    }

    const fn encode_field_type(&mut self, ty: &FieldTypeDef<'_>) {
        self.push_varint_u32(ty.variant_index());
        match ty {
            FieldTypeDef::Bool
            | FieldTypeDef::U8
            | FieldTypeDef::I8
            | FieldTypeDef::U16
            | FieldTypeDef::I16
            | FieldTypeDef::U32
            | FieldTypeDef::I32
            | FieldTypeDef::F32
            | FieldTypeDef::Rgb8 => {}
            FieldTypeDef::Utf8 { max_bytes } => self.push_varint_u32(*max_bytes as u32),
            FieldTypeDef::Bytes { len } => self.push_varint_u32(*len as u32),
            FieldTypeDef::Enum { variants } => {
                self.push_varint_usize(variants.len());
                let mut i = 0;
                while i < variants.len() {
                    self.encode_enum_variant(&variants[i]);
                    i += 1;
                }
            }
        }
    }

    const fn encode_field(&mut self, field: &FieldDef<'_>) {
        self.push_opt_str(field.name);
        self.push_opt_str(field.description);
        self.push_varint_u32(field.bit_offset as u32);
        self.encode_field_type(&field.ty);
    }

    const fn encode_manifest(&mut self, manifest: &ManifestDef<'_>) {
        self.push_str(manifest.name);

        self.push_varint_usize(manifest.commands.len());
        let mut i = 0;
        while i < manifest.commands.len() {
            self.encode_field(&manifest.commands[i]);
            i += 1;
        }

        self.push_varint_usize(manifest.parameters.len());
        let mut j = 0;
        while j < manifest.parameters.len() {
            self.encode_field(&manifest.parameters[j]);
            j += 1;
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn def_to_manifest(def: &ManifestDef<'_>) -> EffectManifest {
        fn convert_field(def: &FieldDef<'_>) -> FieldDescriptor {
            let ty = match def.ty {
                FieldTypeDef::Bool => FieldType::Bool,
                FieldTypeDef::U8 => FieldType::U8,
                FieldTypeDef::I8 => FieldType::I8,
                FieldTypeDef::U16 => FieldType::U16,
                FieldTypeDef::I16 => FieldType::I16,
                FieldTypeDef::U32 => FieldType::U32,
                FieldTypeDef::I32 => FieldType::I32,
                FieldTypeDef::F32 => FieldType::F32,
                FieldTypeDef::Rgb8 => FieldType::Rgb8,
                FieldTypeDef::Utf8 { max_bytes } => FieldType::Utf8 { max_bytes },
                FieldTypeDef::Bytes { len } => FieldType::Bytes { len },
                FieldTypeDef::Enum { variants } => FieldType::Enum {
                    variants: variants
                        .iter()
                        .map(|v| {
                            EnumVariantDescriptor::new(
                                v.value,
                                v.name.try_into().unwrap(),
                                v.description.map(|d| d.try_into().unwrap()),
                            )
                        })
                        .collect(),
                },
            };
            FieldDescriptor::new(
                def.name.map(|n| n.try_into().unwrap()),
                def.description.map(|d| d.try_into().unwrap()),
                def.bit_offset,
                ty,
            )
        }

        EffectManifest::new(
            def.name.try_into().unwrap(),
            def.commands.iter().map(convert_field).collect(),
            def.parameters.iter().map(convert_field).collect(),
        )
    }

    const fn field(bit_offset: u16, ty: FieldTypeDef<'static>) -> FieldDef<'static> {
        FieldDef {
            name: None,
            description: None,
            bit_offset,
            ty,
        }
    }

    #[test]
    fn field_type_bit_lengths() {
        const VARIANTS: &[EnumVariantDef<'static>] = &[EnumVariantDef::new(0, "A")];
        assert_eq!(FieldTypeDef::Bool.bit_len(), 1);
        assert_eq!(FieldTypeDef::U8.bit_len(), 8);
        assert_eq!(FieldTypeDef::I8.bit_len(), 8);
        assert_eq!(FieldTypeDef::U16.bit_len(), 16);
        assert_eq!(FieldTypeDef::I16.bit_len(), 16);
        assert_eq!(FieldTypeDef::U32.bit_len(), 32);
        assert_eq!(FieldTypeDef::I32.bit_len(), 32);
        assert_eq!(FieldTypeDef::F32.bit_len(), 32);
        assert_eq!(FieldTypeDef::Rgb8.bit_len(), 24);
        assert_eq!(FieldTypeDef::Utf8 { max_bytes: 64 }.bit_len(), 512);
        assert_eq!(FieldTypeDef::Bytes { len: 3 }.bit_len(), 24);
        assert_eq!(FieldTypeDef::Enum { variants: VARIANTS }.bit_len(), 8);
    }

    #[test]
    fn empty_manifest_needs_no_buffers() {
        const DEF: ManifestDef<'static> = ManifestDef::new("Empty");
        assert_eq!(DEF.command_bytes(), 0);
        assert_eq!(DEF.parameter_bytes(), 0);
    }

    #[test]
    fn buffer_sizes_cover_the_furthest_field_end() {
        const COMMANDS: &[FieldDef<'static>] =
            &[field(2, FieldTypeDef::Bool), field(15, FieldTypeDef::Bool)];
        const PARAMETERS: &[FieldDef<'static>] = &[
            field(0, FieldTypeDef::U16),
            field(64, FieldTypeDef::Utf8 { max_bytes: 64 }),
            field(16, FieldTypeDef::Rgb8),
        ];
        const DEF: ManifestDef<'static> = ManifestDef::new("Sizes")
            .commands(COMMANDS)
            .parameters(PARAMETERS);

        assert_eq!(DEF.command_bytes(), 2);
        assert_eq!(DEF.parameter_bytes(), 8 + 64);
    }

    #[test]
    fn single_bit_field_rounds_up_to_one_byte() {
        const COMMANDS: &[FieldDef<'static>] = &[field(0, FieldTypeDef::Bool)];
        const DEF: ManifestDef<'static> = ManifestDef::new("Bit").commands(COMMANDS);
        assert_eq!(DEF.command_bytes(), 1);
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn types_stay_small_with_alloc_storage() {
        assert!(core::mem::size_of::<FieldDescriptor>() <= 128);
        assert!(core::mem::size_of::<EffectManifest>() <= 256);
    }

    #[cfg(not(feature = "alloc"))]
    #[test]
    fn types_have_known_size() {
        assert_eq!(core::mem::size_of::<EnumVariantDescriptor>(), 128);
        assert_eq!(core::mem::size_of::<FieldType>(), 2064);
        assert_eq!(core::mem::size_of::<FieldDescriptor>(), 2200);
        assert_eq!(core::mem::size_of::<EffectManifest>(), 105640);
    }

    #[test]
    fn const_postcard_matches_serde_postcard_across_all_types() {
        const VARIANTS: &[EnumVariantDef<'static>] = &[
            EnumVariantDef::new(0, "Fast"),
            EnumVariantDef::new(5, "Smooth").with_description("Interpolated transitions"),
        ];

        const COMMANDS: &[FieldDef<'static>] = &[
            FieldDef {
                name: Some("Draw"),
                description: Some("Trigger draw"),
                bit_offset: 0,
                ty: FieldTypeDef::Bool,
            },
            FieldDef {
                name: None,
                description: None,
                bit_offset: 128, // triggers 2-byte varint (>= 128)
                ty: FieldTypeDef::Bytes { len: 200 },
            },
        ];

        const PARAMETERS: &[FieldDef<'static>] = &[
            FieldDef {
                name: Some("U8"),
                description: None,
                bit_offset: 0,
                ty: FieldTypeDef::U8,
            },
            FieldDef {
                name: Some("I8"),
                description: Some("Signed byte"),
                bit_offset: 8,
                ty: FieldTypeDef::I8,
            },
            FieldDef {
                name: Some("U16"),
                description: None,
                bit_offset: 16,
                ty: FieldTypeDef::U16,
            },
            FieldDef {
                name: Some("I16"),
                description: None,
                bit_offset: 32,
                ty: FieldTypeDef::I16,
            },
            FieldDef {
                name: Some("U32"),
                description: None,
                bit_offset: 48,
                ty: FieldTypeDef::U32,
            },
            FieldDef {
                name: Some("I32"),
                description: None,
                bit_offset: 80,
                ty: FieldTypeDef::I32,
            },
            FieldDef {
                name: Some("F32"),
                description: None,
                bit_offset: 112,
                ty: FieldTypeDef::F32,
            },
            FieldDef {
                name: Some("Colour"),
                description: Some("Primary RGB colour"),
                bit_offset: 144,
                ty: FieldTypeDef::Rgb8,
            },
            FieldDef {
                name: Some("Mode"),
                description: Some("Animation mode"),
                bit_offset: 168,
                ty: FieldTypeDef::Enum { variants: VARIANTS },
            },
            FieldDef {
                name: Some("Label"),
                description: None,
                bit_offset: 176,
                ty: FieldTypeDef::Utf8 { max_bytes: 256 },
            },
        ];

        const DEF: ManifestDef<'static> = ManifestDef::new("All Types")
            .commands(COMMANDS)
            .parameters(PARAMETERS);

        const LEN: usize = DEF.encoded_len();
        const CONST_BYTES: [u8; LEN] = DEF.encode_postcard();

        let runtime_manifest = def_to_manifest(&DEF);
        let mut serde_buf = [0u8; 2048];
        let serde_len = crate::io::encode_postcard(&runtime_manifest, &mut serde_buf).unwrap();

        assert_eq!(CONST_BYTES.as_slice(), &serde_buf[..serde_len]);

        let decoded: EffectManifest = crate::io::decode_postcard(&CONST_BYTES).unwrap();
        assert_eq!(decoded, runtime_manifest);
    }
}
