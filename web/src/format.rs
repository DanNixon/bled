//! Byte count, uptime, battery charge and voltage, and hex dump formatting for display in the UI.

use std::fmt::Write as _;

/// Formats a byte count as a human-readable size, e.g. `1.5 KB`.
pub fn bytes(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.2} MB", n as f64 / (1024.0 * 1024.0))
    }
}

/// Formats a millisecond uptime as `1d 2h 3m 4s (93784000 ms)`, omitting leading zero units.
pub fn uptime(ms: u64) -> String {
    let total_seconds = ms / 1000;
    let days = total_seconds / 86400;
    let hours = (total_seconds % 86400) / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;

    let mut out = String::new();
    if days > 0 {
        let _ = write!(out, "{days}d ");
    }
    if days > 0 || hours > 0 {
        let _ = write!(out, "{hours}h ");
    }
    if days > 0 || hours > 0 || minutes > 0 {
        let _ = write!(out, "{minutes}m ");
    }
    let _ = write!(out, "{seconds}s ({ms} ms)");
    out
}

/// Formats a fraction as a whole percentage, e.g. `0.75` as `75%`.
pub fn percent(fraction: f32) -> String {
    format!("{:.0}%", fraction * 100.0)
}

/// Formats a voltage in volts to two decimal places, e.g. `3.87 V`.
pub fn volts(voltage: f32) -> String {
    format!("{voltage:.2} V")
}

/// Renders a `hexdump`-style view of `data`, at most `max_bytes` of it,
/// with a truncation notice appended if it was cut short.
pub fn hex_dump(data: &[u8], max_bytes: usize) -> String {
    let len = data.len().min(max_bytes);
    let mut out = String::new();

    for (row_index, row) in data[..len].chunks(16).enumerate() {
        let offset = row_index * 16;
        let hex: String = row
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(" ");
        let ascii: String = row
            .iter()
            .map(|&b| {
                if (32..=126).contains(&b) {
                    b as char
                } else {
                    '.'
                }
            })
            .collect();
        let _ = writeln!(out, "{offset:06x}:  {hex:<48}  |{ascii}|");
    }

    if data.len() > max_bytes {
        let _ = write!(
            out,
            "... ({} more bytes truncated in preview)",
            data.len() - max_bytes
        );
    }

    out
}

/// Encodes bytes as lowercase, space-separated hex, e.g. `01 02 ff`.
pub fn bytes_to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parses hex bytes separated by optional whitespace/commas/colons/dashes/underscores,
/// e.g. `01 02 ff`, `01:02:ff`, or `0102ff`.
pub fn hex_to_bytes(input: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = input
        .chars()
        .filter(|c| !matches!(c, ' ' | '\t' | '\n' | '\r' | ',' | ':' | '_' | '-'))
        .collect();
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    if !cleaned.len().is_multiple_of(2) || !cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("enter hexadecimal bytes, for example: 01 02 ff".to_string());
    }
    (0..cleaned.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&cleaned[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_formats_by_magnitude() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(1024), "1.0 KB");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(1024 * 1024), "1.00 MB");
        assert_eq!(bytes(3 * 1024 * 1024 + 512 * 1024), "3.50 MB");
    }

    #[test]
    fn uptime_omits_leading_zero_units() {
        assert_eq!(uptime(500), "0s (500 ms)");
        assert_eq!(uptime(65_000), "1m 5s (65000 ms)");
        assert_eq!(uptime(3_665_000), "1h 1m 5s (3665000 ms)");
        assert_eq!(uptime(93_784_000), "1d 2h 3m 4s (93784000 ms)");
    }

    #[test]
    fn percent_formats_whole_percentages() {
        assert_eq!(percent(0.0), "0%");
        assert_eq!(percent(0.75), "75%");
        assert_eq!(percent(1.0), "100%");
        assert_eq!(percent(0.126), "13%");
    }

    #[test]
    fn volts_formats_two_decimal_places() {
        assert_eq!(volts(3.87), "3.87 V");
        assert_eq!(volts(4.2), "4.20 V");
        assert_eq!(volts(0.0), "0.00 V");
    }

    #[test]
    fn hex_dump_renders_offset_hex_and_ascii_columns() {
        let data = b"Hello, BLED!";
        let dump = hex_dump(data, 2048);
        let hex_field = format!("{:<48}", "48 65 6c 6c 6f 2c 20 42 4c 45 44 21");
        assert_eq!(dump, format!("000000:  {hex_field}  |Hello, BLED!|\n"));
    }

    #[test]
    fn hex_dump_truncates_and_notes_remaining_bytes() {
        let data = [0u8; 20];
        let dump = hex_dump(&data, 16);
        assert!(dump.contains("... (4 more bytes truncated in preview)"));
    }

    #[test]
    fn bytes_to_hex_formats_lowercase_space_separated() {
        assert_eq!(bytes_to_hex(&[1, 2, 255]), "01 02 ff");
        assert_eq!(bytes_to_hex(&[]), "");
    }

    #[test]
    fn hex_to_bytes_accepts_various_separators() {
        assert_eq!(hex_to_bytes("01 02 ff"), Ok(vec![1, 2, 255]));
        assert_eq!(hex_to_bytes("01:02:ff"), Ok(vec![1, 2, 255]));
        assert_eq!(hex_to_bytes("0102ff"), Ok(vec![1, 2, 255]));
        assert_eq!(hex_to_bytes(""), Ok(vec![]));
    }

    #[test]
    fn hex_to_bytes_rejects_invalid_input() {
        assert!(hex_to_bytes("abc").is_err());
        assert!(hex_to_bytes("zz").is_err());
    }

    #[test]
    fn hex_round_trips() {
        let data = [0u8, 1, 254, 255, 128];
        assert_eq!(hex_to_bytes(&bytes_to_hex(&data)), Ok(data.to_vec()));
    }
}
