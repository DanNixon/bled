//! Pure colour maths for drawing the simulator's LED canvas:
//! reading a point's raw or brightness-limited colour out of the LED buffer,
//! and lifting dim colours so they remain visible when rendered on screen.

use super::geometry::FixturePoint;
use crate::device::config::PixelLookupEntry;
use bled_core::RGB8;

/// Reads the colour a canvas point should be drawn with:
/// the raw LED buffer bytes its pixel lookup entry points at, optionally run through the span's brightness limit.
pub fn read_point_colour(
    point: &FixturePoint,
    lookup: &[PixelLookupEntry],
    led_buffer: &[u8],
    apply_limits: bool,
) -> RGB8 {
    let Some(entry) = lookup.get(point.local_index) else {
        return RGB8::new(0, 0, 0);
    };
    let Some(raw_bytes) = led_buffer.get(entry.byte_offset..entry.byte_offset + 3) else {
        return RGB8::new(0, 0, 0);
    };
    let raw = RGB8::new(raw_bytes[0], raw_bytes[1], raw_bytes[2]);
    if apply_limits {
        entry.brightness_limit.apply(raw)
    } else {
        raw
    }
}

/// Lifts a dim, non-zero colour channel so it's clearly visible on screen
/// (a raw value like `0x0F` would otherwise render as an almost-black dot).
pub fn lift_for_display(value: u8) -> u8 {
    if value == 0 {
        18
    } else {
        (32 + (u16::from(value) * 223) / 255).min(255) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bled_core::config::{BrightnessLimit, BrightnessLimitMode};

    fn entry(byte_offset: usize, limit: BrightnessLimit) -> PixelLookupEntry {
        PixelLookupEntry {
            span_name: "span".to_string(),
            span_index: 0,
            channel: 0,
            channel_pixel: 0,
            byte_offset,
            brightness_limit: limit,
        }
    }

    fn point(local_index: usize) -> FixturePoint {
        FixturePoint {
            x: 0.0,
            y: 0.0,
            radius: 1.0,
            grid: None,
            local_index,
        }
    }

    #[test]
    fn reads_raw_bytes_when_limits_are_disabled() {
        let lookup = vec![entry(0, BrightnessLimit::default())];
        let buffer = [10, 20, 30];
        assert_eq!(
            read_point_colour(&point(0), &lookup, &buffer, false),
            RGB8::new(10, 20, 30)
        );
    }

    #[test]
    fn applies_the_span_brightness_limit_when_enabled() {
        let limit = BrightnessLimit::new(BrightnessLimitMode::Clamp, RGB8::new(5, 255, 255));
        let lookup = vec![entry(0, limit)];
        let buffer = [10, 20, 30];
        assert_eq!(
            read_point_colour(&point(0), &lookup, &buffer, true),
            RGB8::new(5, 20, 30)
        );
    }

    #[test]
    fn out_of_bounds_or_unmapped_points_read_as_black() {
        let lookup = vec![entry(0, BrightnessLimit::default())];
        assert_eq!(
            read_point_colour(&point(5), &lookup, &[1, 2, 3], false),
            RGB8::new(0, 0, 0)
        );
        assert_eq!(
            read_point_colour(&point(0), &lookup, &[1, 2], false),
            RGB8::new(0, 0, 0)
        );
    }

    #[test]
    fn lift_for_display_keeps_zero_dark_but_lifts_dim_values() {
        assert_eq!(lift_for_display(0), 18);
        assert_eq!(lift_for_display(15), (32 + (15u16 * 223) / 255) as u8);
        assert_eq!(lift_for_display(255), 255);
    }
}
