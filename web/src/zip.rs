//! Minimal ZIP archive reader (Store/Deflate only), used for bulk uploads to the SD card.

const EOCD_SIGNATURE: u32 = 0x0605_4b50;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;

const METHOD_STORED: u16 = 0;
const METHOD_DEFLATE: u16 = 8;

/// Cap on the combined decompressed size of every entry in one archive,
/// so a small, highly compressible "zip bomb" can't exhaust the tab's memory.
const MAX_TOTAL_UNCOMPRESSED_SIZE: usize = 64 * 1024 * 1024;

/// One extracted file from a ZIP archive, with its path already resolved against the upload's target directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntry {
    pub path: String,
    pub data: Vec<u8>,
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    bytes
        .get(offset..offset + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    bytes
        .get(offset..offset + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// CRC-32 (IEEE 802.3, the variant ZIP stores),
/// computed with a compile-time-built table so the reader stays dependency-free.
const fn crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0usize;
    while index < 256 {
        let mut crc = index as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

static CRC32_TABLE: [u32; 256] = crc32_table();

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc = CRC32_TABLE[((crc ^ u32::from(byte)) & 0xff) as usize] ^ (crc >> 8);
    }
    !crc
}

/// Normalizes a directory path to a leading-slash path (e.g. `"/"` or `"/effects"`), rejecting `".."` segments.
pub fn normalize_target_dir(path: &str) -> Result<String, String> {
    let raw = path.trim().replace('\\', "/");
    if raw.is_empty() || raw == "/" {
        return Ok("/".to_string());
    }

    let mut parts = Vec::new();
    for segment in raw.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(format!(
                "invalid target directory \"{path}\": \"..\" is not allowed"
            ));
        }
        parts.push(segment);
    }
    Ok(if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    })
}

/// Resolves a ZIP entry name against a normalized target directory.
///
/// Returns `Ok(None)` if the entry should be skipped (a directory entry or macOS metadata),
/// or an error if the entry path attempts to escape the target directory.
fn resolve_entry_path(entry_name: &str, target_dir: &str) -> Result<Option<String>, String> {
    let raw = entry_name.replace('\\', "/");
    if raw.is_empty() || raw.ends_with('/') {
        return Ok(None);
    }

    let mut segments = Vec::new();
    for part in raw.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(format!("unsafe ZIP entry path \"{entry_name}\""));
        }
        segments.push(part);
    }
    if segments.is_empty() {
        return Ok(None);
    }
    if segments[0] == "__MACOSX" || segments.last().is_some_and(|name| name.starts_with("._")) {
        return Ok(None);
    }

    let base = normalize_target_dir(target_dir)?;
    let relative = segments.join("/");
    Ok(Some(if base == "/" {
        format!("/{relative}")
    } else {
        format!("{base}/{relative}")
    }))
}

fn find_end_of_central_directory(bytes: &[u8]) -> Result<usize, String> {
    const MIN_EOCD_SIZE: usize = 22;
    const MAX_COMMENT_LEN: usize = 0xffff;

    if bytes.len() < MIN_EOCD_SIZE {
        return Err("file is too small to be a valid ZIP archive".to_string());
    }

    let search_start = bytes.len().saturating_sub(MIN_EOCD_SIZE + MAX_COMMENT_LEN);
    let mut offset = bytes.len() - MIN_EOCD_SIZE;
    loop {
        if read_u32(bytes, offset) == Some(EOCD_SIGNATURE) {
            let comment_len = read_u16(bytes, offset + 20).unwrap_or(0) as usize;
            if offset + MIN_EOCD_SIZE + comment_len == bytes.len() {
                return Ok(offset);
            }
        }
        if offset == search_start {
            break;
        }
        offset -= 1;
    }
    Err("invalid ZIP archive: End of Central Directory record not found".to_string())
}

/// Extracts every file entry from a ZIP archive, resolving each entry's path relative to `target_dir`.
/// Only the Store and Deflate compression methods are supported.
pub fn extract(bytes: &[u8], target_dir: &str) -> Result<Vec<ZipEntry>, String> {
    let eocd = find_end_of_central_directory(bytes)?;
    let truncated = || "invalid ZIP archive: truncated End of Central Directory record".to_string();

    let disk_number = read_u16(bytes, eocd + 4).ok_or_else(truncated)?;
    let cd_disk_number = read_u16(bytes, eocd + 6).ok_or_else(truncated)?;
    if disk_number != 0 || cd_disk_number != 0 {
        return Err("multi-disk ZIP archives are not supported".to_string());
    }

    let total_entries = read_u16(bytes, eocd + 10).ok_or_else(truncated)? as usize;
    let cd_size = read_u32(bytes, eocd + 12).ok_or_else(truncated)? as usize;
    let cd_offset = read_u32(bytes, eocd + 16).ok_or_else(truncated)? as usize;

    if total_entries == 0xffff || cd_size == 0xffff_ffff || cd_offset == 0xffff_ffff {
        return Err("ZIP64 archives are not supported".to_string());
    }
    if cd_offset
        .checked_add(cd_size)
        .is_none_or(|end| end > bytes.len())
    {
        return Err("invalid ZIP archive: Central Directory exceeds archive bounds".to_string());
    }

    let normalized_dir = normalize_target_dir(target_dir)?;
    let mut files = Vec::new();
    let mut total_uncompressed = 0usize;
    let mut cursor = cd_offset;

    for _ in 0..total_entries {
        if cursor + 46 > bytes.len() {
            return Err("invalid ZIP archive: truncated Central Directory header".to_string());
        }
        if read_u32(bytes, cursor) != Some(CENTRAL_SIGNATURE) {
            return Err(
                "invalid ZIP archive: bad Central Directory file header signature".to_string(),
            );
        }

        let flags = read_u16(bytes, cursor + 8).unwrap_or(0);
        if flags & 0x01 != 0 {
            return Err("encrypted ZIP archives are not supported".to_string());
        }

        let compression_method = read_u16(bytes, cursor + 10).unwrap_or(0);
        let expected_crc32 = read_u32(bytes, cursor + 16).unwrap_or(0);
        let compressed_size = read_u32(bytes, cursor + 20).unwrap_or(0);
        let uncompressed_size = read_u32(bytes, cursor + 24).unwrap_or(0) as usize;
        let file_name_len = read_u16(bytes, cursor + 28).unwrap_or(0) as usize;
        let extra_len = read_u16(bytes, cursor + 30).unwrap_or(0) as usize;
        let comment_len = read_u16(bytes, cursor + 32).unwrap_or(0) as usize;
        let external_attrs = read_u32(bytes, cursor + 38).unwrap_or(0);
        let local_header_offset = read_u32(bytes, cursor + 42).unwrap_or(0);

        let name_start = cursor + 46;
        let name_end = name_start + file_name_len;
        if name_end + extra_len + comment_len > bytes.len() {
            return Err(
                "invalid ZIP archive: Central Directory entry exceeds archive bounds".to_string(),
            );
        }
        let entry_name = core::str::from_utf8(&bytes[name_start..name_end])
            .map_err(|_| "invalid ZIP archive: entry name is not valid UTF-8".to_string())?
            .to_string();
        cursor = name_end + extra_len + comment_len;

        let is_directory = (external_attrs & 0x10) != 0 || entry_name.ends_with('/');
        if is_directory {
            continue;
        }

        let Some(target_path) = resolve_entry_path(&entry_name, &normalized_dir)? else {
            continue;
        };

        // Checked before anything is decompressed,
        // so an over-limit entry can't make the reader allocate more than the budget allows.
        if uncompressed_size > MAX_TOTAL_UNCOMPRESSED_SIZE.saturating_sub(total_uncompressed) {
            return Err(format!(
                "invalid ZIP archive: \"{entry_name}\" pushes the decompressed total over the {MAX_TOTAL_UNCOMPRESSED_SIZE} B limit"
            ));
        }

        // All header arithmetic stays in u32 (the width the ZIP format uses) with checked operations throughout.
        // On the 32-bit wasm target a plain `+` would wrap a crafted near-`u32::MAX` offset around,
        // slipping past the bounds checks below and panicking the extraction slice.
        let Some(local_header_end) = local_header_offset.checked_add(30) else {
            return Err(format!(
                "invalid ZIP archive: local header for \"{entry_name}\" is out of bounds"
            ));
        };
        if local_header_end as usize > bytes.len() {
            return Err(format!(
                "invalid ZIP archive: local header for \"{entry_name}\" is out of bounds"
            ));
        }
        if read_u32(bytes, local_header_offset as usize) != Some(LOCAL_SIGNATURE) {
            return Err(format!(
                "invalid ZIP archive: bad local file header signature for \"{entry_name}\""
            ));
        }
        let local_name_len = read_u16(bytes, local_header_offset as usize + 26).unwrap_or(0) as u32;
        let local_extra_len =
            read_u16(bytes, local_header_offset as usize + 28).unwrap_or(0) as u32;
        let Some(data_start) = local_header_end
            .checked_add(local_name_len)
            .and_then(|end| end.checked_add(local_extra_len))
        else {
            return Err(format!(
                "invalid ZIP archive: local header for \"{entry_name}\" is out of bounds"
            ));
        };
        let Some(data_end) = data_start.checked_add(compressed_size) else {
            return Err(format!(
                "invalid ZIP archive: data for \"{entry_name}\" exceeds archive bounds"
            ));
        };
        if data_end as usize > bytes.len() {
            return Err(format!(
                "invalid ZIP archive: data for \"{entry_name}\" exceeds archive bounds"
            ));
        }

        let raw = &bytes[data_start as usize..data_end as usize];
        let data = match compression_method {
            METHOD_STORED => raw.to_vec(),
            METHOD_DEFLATE => {
                miniz_oxide::inflate::decompress_to_vec_with_limit(raw, uncompressed_size)
                    .map_err(|_| format!("failed to decompress \"{entry_name}\""))?
            }
            other => {
                return Err(format!(
                    "unsupported compression method ({other}) for \"{entry_name}\"; only Store (0) and Deflate (8) are supported"
                ));
            }
        };

        if data.len() != uncompressed_size {
            return Err(format!(
                "decompressed size mismatch for \"{entry_name}\" (expected {uncompressed_size} B, got {} B)",
                data.len()
            ));
        }
        if crc32(&data) != expected_crc32 {
            return Err(format!(
                "CRC-32 mismatch for \"{entry_name}\" (the archive is corrupt)"
            ));
        }

        total_uncompressed += data.len();
        files.push(ZipEntry {
            path: target_path,
            data,
        });
    }

    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ZIP file entry to bake into a test archive.
    struct Entry<'a> {
        name: &'a str,
        data: &'a [u8],
        deflate: bool,
        is_directory: bool,
    }

    /// Hand-builds a minimal ZIP archive (local headers + data + central directory + EOCD),
    /// with a real CRC-32 for every entry, as real archives do.
    fn build_zip(entries: &[Entry]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();

        for entry in entries {
            let local_offset = out.len() as u32;
            let crc = crc32(entry.data);
            let (method, stored_data) = if entry.deflate {
                (
                    METHOD_DEFLATE,
                    miniz_oxide::deflate::compress_to_vec(entry.data, 6),
                )
            } else {
                (METHOD_STORED, entry.data.to_vec())
            };

            // Local file header.
            out.extend_from_slice(&LOCAL_SIGNATURE.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(stored_data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(entry.name.as_bytes());
            out.extend_from_slice(&stored_data);

            // Central directory header.
            central.extend_from_slice(&CENTRAL_SIGNATURE.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes()); // version made by
            central.extend_from_slice(&20u16.to_le_bytes()); // version needed
            central.extend_from_slice(&0u16.to_le_bytes()); // flags
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // mod time
            central.extend_from_slice(&0u16.to_le_bytes()); // mod date
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(stored_data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra len
            central.extend_from_slice(&0u16.to_le_bytes()); // comment len
            central.extend_from_slice(&0u16.to_le_bytes()); // disk number start
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            let external_attrs: u32 = if entry.is_directory { 0x10 } else { 0 };
            central.extend_from_slice(&external_attrs.to_le_bytes());
            central.extend_from_slice(&local_offset.to_le_bytes());
            central.extend_from_slice(entry.name.as_bytes());
        }

        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);

        // End of Central Directory record.
        out.extend_from_slice(&EOCD_SIGNATURE.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // disk number
        out.extend_from_slice(&0u16.to_le_bytes()); // cd disk number
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len

        out
    }

    #[test]
    fn normalize_target_dir_handles_common_forms() {
        assert_eq!(normalize_target_dir(""), Ok("/".to_string()));
        assert_eq!(normalize_target_dir("/"), Ok("/".to_string()));
        assert_eq!(normalize_target_dir("effects"), Ok("/effects".to_string()));
        assert_eq!(
            normalize_target_dir("/effects/"),
            Ok("/effects".to_string())
        );
        assert_eq!(
            normalize_target_dir("//effects//demo//"),
            Ok("/effects/demo".to_string())
        );
    }

    #[test]
    fn normalize_target_dir_rejects_traversal() {
        assert!(normalize_target_dir("/effects/../../etc").is_err());
    }

    #[test]
    fn resolve_entry_path_joins_against_target_dir() {
        assert_eq!(
            resolve_entry_path("demo/effect.wasm", "/effects"),
            Ok(Some("/effects/demo/effect.wasm".to_string()))
        );
        assert_eq!(
            resolve_entry_path("demo/effect.wasm", "/"),
            Ok(Some("/demo/effect.wasm".to_string()))
        );
    }

    #[test]
    fn resolve_entry_path_skips_directories_and_macos_metadata() {
        assert_eq!(resolve_entry_path("demo/", "/"), Ok(None));
        assert_eq!(resolve_entry_path("__MACOSX/demo.wasm", "/"), Ok(None));
        assert_eq!(resolve_entry_path("demo/._effect.wasm", "/"), Ok(None));
    }

    #[test]
    fn resolve_entry_path_rejects_traversal() {
        assert!(resolve_entry_path("../etc/passwd", "/").is_err());
    }

    #[test]
    fn extracts_a_single_stored_file() {
        let zip = build_zip(&[Entry {
            name: "fixtures.json",
            data: b"[]",
            deflate: false,
            is_directory: false,
        }]);

        let entries = extract(&zip, "/").unwrap();
        assert_eq!(
            entries,
            vec![ZipEntry {
                path: "/fixtures.json".to_string(),
                data: b"[]".to_vec()
            }]
        );
    }

    #[test]
    fn extracts_a_deflated_file_and_resolves_it_under_the_target_dir() {
        let payload = b"a repeated repeated repeated payload to make deflate worthwhile".repeat(4);
        let zip = build_zip(&[Entry {
            name: "demo/effect.wasm",
            data: &payload,
            deflate: true,
            is_directory: false,
        }]);

        let entries = extract(&zip, "/effects").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "/effects/demo/effect.wasm");
        assert_eq!(entries[0].data, payload);
    }

    #[test]
    fn extracts_multiple_entries_and_skips_directories() {
        let zip = build_zip(&[
            Entry {
                name: "effects/",
                data: b"",
                deflate: false,
                is_directory: true,
            },
            Entry {
                name: "effects/a.wasm",
                data: b"aaa",
                deflate: false,
                is_directory: false,
            },
            Entry {
                name: "effects/b.wasm",
                data: b"bbb",
                deflate: true,
                is_directory: false,
            },
        ]);

        let mut entries = extract(&zip, "/").unwrap();
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        assert_eq!(
            entries,
            vec![
                ZipEntry {
                    path: "/effects/a.wasm".to_string(),
                    data: b"aaa".to_vec()
                },
                ZipEntry {
                    path: "/effects/b.wasm".to_string(),
                    data: b"bbb".to_vec()
                },
            ]
        );
    }

    #[test]
    fn rejects_garbage_input() {
        assert!(extract(b"not a zip file", "/").is_err());
        assert!(extract(&[], "/").is_err());
    }

    #[test]
    fn rejects_unsupported_compression_methods() {
        let mut zip = build_zip(&[Entry {
            name: "a.bin",
            data: b"abc",
            deflate: false,
            is_directory: false,
        }]);
        // Corrupt the compression method field of the local AND central headers
        // (both encode method at a fixed offset) to an unsupported value (e.g. 99).
        for offset in [8usize, {
            let cd_offset =
                u32::from_le_bytes(zip[zip.len() - 6..zip.len() - 2].try_into().unwrap()) as usize;
            cd_offset + 10
        }] {
            zip[offset..offset + 2].copy_from_slice(&99u16.to_le_bytes());
        }
        assert!(extract(&zip, "/").is_err());
    }

    #[test]
    fn crc32_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn rejects_an_entry_whose_crc_does_not_match() {
        let mut zip = build_zip(&[Entry {
            name: "a.bin",
            data: b"abc",
            deflate: false,
            is_directory: false,
        }]);
        // Flip a bit in the entry's stored data (right after its 30-byte local header and 5-byte name):
        // the extracted bytes no longer match the header's CRC-32.
        zip[35] ^= 0xff;
        assert!(extract(&zip, "/").is_err());
    }

    #[test]
    fn rejects_an_archive_exceeding_the_total_decompression_limit() {
        let mut zip = build_zip(&[Entry {
            name: "a.bin",
            data: b"abc",
            deflate: false,
            is_directory: false,
        }]);
        // Claim a decompressed size far above the archive-wide limit;
        // the check must fire before anything is allocated or decompressed.
        let cd_offset =
            u32::from_le_bytes(zip[zip.len() - 6..zip.len() - 2].try_into().unwrap()) as usize;
        zip[cd_offset + 24..cd_offset + 28].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        let error = extract(&zip, "/").unwrap_err();
        assert!(error.contains("decompressed total"), "{error}");
    }

    #[test]
    fn rejects_an_archive_whose_compressed_size_would_wrap_offsets() {
        let mut zip = build_zip(&[Entry {
            name: "a.bin",
            data: b"abc",
            deflate: false,
            is_directory: false,
        }]);
        // Point the central directory's compressed size at (near) `u32::MAX`:
        // adding it to the data offset overflows 32 bits,
        // which on the wasm target used to wrap past the bounds checks and panic the extraction slice.
        let cd_offset =
            u32::from_le_bytes(zip[zip.len() - 6..zip.len() - 2].try_into().unwrap()) as usize;
        zip[cd_offset + 20..cd_offset + 24].copy_from_slice(&0xffff_fff0u32.to_le_bytes());
        assert!(extract(&zip, "/").is_err());
    }
}
