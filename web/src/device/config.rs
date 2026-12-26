//! Byte-offset maths over a device's fixture configuration.
//!
//! `bled_core::config::Fixtures` already computes pixel ranges; this module layers the
//! LED data buffer's byte addressing (3 bytes per RGB8 pixel) and the span-splitting
//! needed to address a fixture by its own local pixel numbering (its spans concatenated
//! in definition order).

use bled_core::config::Fixtures;
use std::ops::Range;

/// Decodes a `Fixtures` configuration from either Postcard (as returned by the device's
/// fixtures RPC) or JSON (as stored in `/fixtures.json` on the SD card).
pub fn decode_fixtures(data: &[u8]) -> Result<Fixtures, String> {
    bled_core::io::decode_postcard(data)
        .or_else(|_| bled_core::io::decode_json(data))
        .map_err(|error| format!("failed to decode fixtures: {error}"))
}

/// Number of physical LED output channels.
///
/// Fixed across all current BLED boards; must match `firmware::leds::CHANNEL_COUNT`.
pub const CHANNEL_COUNT: usize = 4;

/// Bytes per pixel in the LED data buffer (RGB8).
const BYTES_PER_PIXEL: usize = 3;

/// A fixture configuration plus the byte-offset maths needed to address the device's
/// LED data buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceConfig {
    fixtures: Fixtures,
}

impl DeviceConfig {
    pub fn new(fixtures: Fixtures) -> Self {
        Self { fixtures }
    }

    pub fn fixtures(&self) -> &Fixtures {
        &self.fixtures
    }

    /// Required length, in pixels, of each output channel.
    pub fn channel_lengths(&self) -> [usize; CHANNEL_COUNT] {
        self.fixtures
            .channel_lengths::<CHANNEL_COUNT>()
            .unwrap_or([0; CHANNEL_COUNT])
    }

    /// Total number of bytes required in the LED data buffer for this configuration.
    pub fn total_buffer_len(&self) -> usize {
        self.fixtures.total_length::<CHANNEL_COUNT>() * BYTES_PER_PIXEL
    }

    /// Byte range in the LED data buffer covered by `count` pixels starting at channel-local
    /// pixel index `start` on `channel`.
    fn channel_byte_range(&self, channel: u8, start: u32, count: u32) -> Range<usize> {
        let preceding: usize = self.channel_lengths().iter().take(channel as usize).sum();
        let start_pixel = preceding + start as usize;
        let end_pixel = start_pixel + count as usize;
        start_pixel * BYTES_PER_PIXEL..end_pixel * BYTES_PER_PIXEL
    }

    /// Byte range in the LED data buffer covered by `count` pixels starting at span-local
    /// pixel index `start` within one span.
    pub fn span_pixel_byte_range(
        &self,
        fixture_index: usize,
        span_index: usize,
        start: u32,
        count: u32,
    ) -> Option<Range<usize>> {
        let span = self.fixtures.span(fixture_index, span_index)?;
        let channel = *span.channel().as_ref();
        let absolute_start = span.start() + start;
        Some(self.channel_byte_range(channel, absolute_start, count))
    }

    /// Splits `count` pixels starting at local pixel index `start`, expressed in a fixture's
    /// own pixel numbering (its spans concatenated in definition order), into the one or more
    /// contiguous byte ranges in the LED data buffer they map to.
    ///
    /// A span boundary within the requested range yields more than one byte range, since
    /// a fixture's spans need not be contiguous in the buffer (they may even be on
    /// different output channels).
    pub fn fixture_pixel_byte_ranges(
        &self,
        fixture_index: usize,
        start: u32,
        count: u32,
    ) -> Vec<Range<usize>> {
        let Some(fixture) = self.fixtures.as_slice().get(fixture_index) else {
            return Vec::new();
        };

        let mut ranges = Vec::new();
        let mut remaining_start = start;
        let mut remaining_count = count;

        for (span_index, span) in fixture.spans().iter().enumerate() {
            if remaining_count == 0 {
                break;
            }

            let span_len = *span.length();
            if remaining_start >= span_len {
                remaining_start -= span_len;
                continue;
            }

            let span_start = remaining_start;
            let span_count = remaining_count.min(span_len - remaining_start);
            remaining_start = 0;
            remaining_count -= span_count;

            if let Some(range) =
                self.span_pixel_byte_range(fixture_index, span_index, span_start, span_count)
            {
                ranges.push(range);
            }
        }

        ranges
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(json: &str) -> DeviceConfig {
        let fixtures: Fixtures = bled_core::io::decode_json(json.as_bytes()).unwrap();
        fixtures.validate::<CHANNEL_COUNT>().unwrap();
        DeviceConfig::new(fixtures)
    }

    #[test]
    fn channel_lengths_and_total_buffer_len_cover_all_spans() {
        let config = config(
            r#"[
                {"name":"first","layout":{"linear_array":{}},"spans":[
                    {"name":"a","channel":0,"start":2,"length":3},
                    {"name":"b","channel":1,"start":4,"length":2}
                ]}
            ]"#,
        );

        assert_eq!(config.channel_lengths(), [5, 6, 0, 0]);
        assert_eq!(config.total_buffer_len(), 11 * 3);
    }

    #[test]
    fn span_pixel_byte_range_offsets_by_preceding_channels() {
        let config = config(
            r#"[
                {"name":"first","layout":{"linear_array":{}},"spans":[
                    {"name":"a","channel":0,"start":0,"length":4},
                    {"name":"b","channel":1,"start":2,"length":3}
                ]}
            ]"#,
        );

        // Channel 0 is 4 pixels long, so channel 1 starts at byte 12.
        assert_eq!(
            config.span_pixel_byte_range(0, 1, 0, 3),
            Some(12 + 2 * 3..12 + 5 * 3)
        );
        // A sub-range within the span.
        assert_eq!(
            config.span_pixel_byte_range(0, 1, 1, 1),
            Some(12 + 3 * 3..12 + 4 * 3)
        );
    }

    #[test]
    fn fixture_pixel_byte_ranges_splits_across_spans_on_different_channels() {
        let config = config(
            r#"[
                {"name":"fixture","layout":{"linear_array":{}},"spans":[
                    {"name":"a","channel":0,"start":0,"length":2},
                    {"name":"b","channel":1,"start":0,"length":3}
                ]}
            ]"#,
        );

        // Request spans the boundary between the two spans (local pixels 1..4).
        let ranges = config.fixture_pixel_byte_ranges(0, 1, 3);
        assert_eq!(
            ranges,
            vec![
                // Last pixel of span "a" (channel 0, pixel 1).
                1 * 3..2 * 3,
                // First two pixels of span "b" (channel 1, pixels 0..2), offset by
                // channel 0's 2-pixel length.
                2 * 3..4 * 3,
            ]
        );
    }

    #[test]
    fn fixture_pixel_byte_ranges_skips_spans_entirely_before_start() {
        let config = config(
            r#"[
                {"name":"fixture","layout":{"linear_array":{}},"spans":[
                    {"name":"a","channel":0,"start":0,"length":2},
                    {"name":"b","channel":0,"start":2,"length":2}
                ]}
            ]"#,
        );

        assert_eq!(
            config.fixture_pixel_byte_ranges(0, 2, 2),
            vec![2 * 3..4 * 3]
        );
    }

    #[test]
    fn decode_fixtures_accepts_json() {
        let fixtures = decode_fixtures(
            br#"[{"name":"a","layout":{"linear_array":{}},"spans":[
                {"name":"s","channel":0,"start":0,"length":4}
            ]}]"#,
        )
        .unwrap();
        assert_eq!(fixtures.as_slice()[0].name().as_str(), "a");
    }

    #[test]
    fn decode_fixtures_accepts_postcard() {
        let original: Fixtures = bled_core::io::decode_json(
            br#"[{"name":"a","layout":{"linear_array":{}},"spans":[
                {"name":"s","channel":0,"start":0,"length":4}
            ]}]"#,
        )
        .unwrap();
        let mut buffer = [0u8; 512];
        let len = bled_core::io::encode_postcard(&original, &mut buffer).unwrap();

        let decoded = decode_fixtures(&buffer[..len]).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn decode_fixtures_rejects_garbage() {
        assert!(decode_fixtures(b"not fixtures").is_err());
    }

    #[test]
    fn fixture_pixel_byte_ranges_on_unknown_fixture_is_empty() {
        let config = config(r#"[]"#);
        assert_eq!(
            config.fixture_pixel_byte_ranges(0, 0, 1),
            Vec::<Range<usize>>::new()
        );
    }
}
