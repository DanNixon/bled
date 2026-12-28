//! Colour hex string conversions for the pixel colour picker.

/// Formats `(r, g, b)` as an uppercase `#RRGGBB` hex string.
pub fn to_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Parses a `#RRGGBB` or `RRGGBB` hex string into `(r, g, b)`.
pub fn parse_hex(input: &str) -> Option<(u8, u8, u8)> {
    let cleaned = input.trim().trim_start_matches('#');
    if cleaned.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&cleaned[0..2], 16).ok()?;
    let g = u8::from_str_radix(&cleaned[2..4], 16).ok()?;
    let b = u8::from_str_radix(&cleaned[4..6], 16).ok()?;
    Some((r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_hex_formats_uppercase_with_leading_hash() {
        assert_eq!(to_hex(255, 100, 0), "#FF6400");
        assert_eq!(to_hex(0, 0, 0), "#000000");
        assert_eq!(to_hex(1, 2, 3), "#010203");
    }

    #[test]
    fn parse_hex_accepts_with_or_without_hash() {
        assert_eq!(parse_hex("#FF6400"), Some((255, 100, 0)));
        assert_eq!(parse_hex("ff6400"), Some((255, 100, 0)));
        assert_eq!(parse_hex("  #000000  "), Some((0, 0, 0)));
    }

    #[test]
    fn parse_hex_rejects_invalid_input() {
        assert_eq!(parse_hex(""), None);
        assert_eq!(parse_hex("#fff"), None);
        assert_eq!(parse_hex("#gggggg"), None);
        assert_eq!(parse_hex("#ff64000"), None);
    }

    #[test]
    fn round_trips() {
        for (r, g, b) in [(0, 0, 0), (255, 255, 255), (18, 52, 86), (200, 10, 5)] {
            assert_eq!(parse_hex(&to_hex(r, g, b)), Some((r, g, b)));
        }
    }
}
