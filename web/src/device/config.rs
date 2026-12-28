//! Byte-offset maths over a device's fixture configuration.
//!
//! `bled_core::config::Fixtures` already computes pixel ranges;
//! this module layers the LED data buffer's byte addressing (3 bytes per RGB8 pixel)
//! and the span-splitting needed to address a fixture by its own local pixel numbering (its spans concatenated in definition order).

use bled_core::config::{BrightnessLimit, Fixtures};
use std::ops::Range;

/// Validates a `Fixtures` configuration (from Postcard or JSON) and returns it Postcard-encoded,
/// as the simulator needs to pass it to an effect's host imports.
pub fn validate_and_encode_fixtures(data: &[u8]) -> Result<Vec<u8>, String> {
    let fixtures = decode_fixtures(data)?;
    fixtures
        .validate::<CHANNEL_COUNT>()
        .map_err(|error| format!("invalid fixtures: {error}"))?;

    let required_bytes = fixtures
        .total_length::<CHANNEL_COUNT>()
        .checked_mul(BYTES_PER_PIXEL)
        .ok_or("fixtures total pixel byte length overflows")?;
    const SIMULATOR_LED_MEMORY: usize = 16 * 1024;
    if required_bytes > SIMULATOR_LED_MEMORY {
        return Err(format!(
            "fixtures require {required_bytes} bytes, exceeding the simulator's LED buffer capacity of {SIMULATOR_LED_MEMORY} bytes"
        ));
    }

    if bled_core::config::ChannelBrightnessLimits::<CHANNEL_COUNT>::from_fixtures(&fixtures)
        .is_none()
    {
        return Err("failed to build brightness limits from fixtures".to_string());
    }

    let mut buf = vec![0u8; bled_core::config::MAX_FIXTURES_POSTCARD_SIZE];
    let len = bled_core::io::encode_postcard(&fixtures, &mut buf)
        .map_err(|error| format!("failed to encode fixtures as Postcard: {error}"))?;
    buf.truncate(len);
    Ok(buf)
}

/// Decodes a `Fixtures` configuration from either Postcard (as returned by the device's fixtures RPC)
/// or JSON (as stored in `/fixtures.json` on the SD card).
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

/// A fixture configuration plus the byte-offset maths needed to address the device's LED data buffer.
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

    /// Byte range in the LED data buffer covered by `count` pixels starting at channel-local pixel index `start` on `channel`,
    /// or `None` if the range would not fit in the buffer.
    ///
    /// `start` and `count` originate from unrestricted numeric inputs, so the arithmetic is checked and the result bounded:
    /// on 32-bit wasm an overflow would otherwise wrap and target arbitrary buffer offsets.
    fn channel_byte_range(&self, channel: u8, start: u32, count: u32) -> Option<Range<usize>> {
        let preceding: usize = self.channel_lengths().iter().take(channel as usize).sum();
        let start_pixel = preceding.checked_add(start as usize)?;
        let end_pixel = start_pixel.checked_add(count as usize)?;
        let start_byte = start_pixel.checked_mul(BYTES_PER_PIXEL)?;
        let end_byte = end_pixel.checked_mul(BYTES_PER_PIXEL)?;
        if end_byte > self.total_buffer_len() {
            return None;
        }
        Some(start_byte..end_byte)
    }

    /// Byte range in the LED data buffer covered by `count` pixels starting at span-local pixel index `start` within one span.
    pub fn span_pixel_byte_range(
        &self,
        fixture_index: usize,
        span_index: usize,
        start: u32,
        count: u32,
    ) -> Option<Range<usize>> {
        let span = self.fixtures.span(fixture_index, span_index)?;
        let channel = *span.channel().as_ref();
        let absolute_start = span.start().checked_add(start)?;
        self.channel_byte_range(channel, absolute_start, count)
    }

    /// Splits `count` pixels starting at local pixel index `start`,
    /// expressed in a fixture's own pixel numbering (its spans concatenated in definition order),
    /// into the one or more contiguous byte ranges in the LED data buffer they map to.
    ///
    /// A span boundary within the requested range yields more than one byte range,
    /// since a fixture's spans need not be contiguous in the buffer (they may even be on different output channels).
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

    /// Builds a lookup from a fixture's own local pixel numbering (its spans concatenated in definition order)
    /// to which span/channel/byte offset it maps to, for use by the simulator's fixture visualization.
    pub fn pixel_lookup(&self, fixture_index: usize) -> Vec<PixelLookupEntry> {
        let Some(fixture) = self.fixtures.as_slice().get(fixture_index) else {
            return Vec::new();
        };

        let mut lookup = Vec::new();
        for (span_index, span) in fixture.spans().iter().enumerate() {
            let span_len = *span.length();
            let Some(byte_range) =
                self.span_pixel_byte_range(fixture_index, span_index, 0, span_len)
            else {
                continue;
            };
            for channel_pixel_offset in 0..span_len {
                lookup.push(PixelLookupEntry {
                    span_name: span.name().as_str().to_string(),
                    span_index,
                    channel: *span.channel().as_ref(),
                    channel_pixel: span.start() + channel_pixel_offset,
                    byte_offset: byte_range.start + channel_pixel_offset as usize * BYTES_PER_PIXEL,
                    brightness_limit: *span.brightness_limit(),
                });
            }
        }
        lookup
    }
}

/// Where one fixture-local pixel index reads from in the LED data buffer, and which span/channel it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct PixelLookupEntry {
    pub span_name: String,
    pub span_index: usize,
    pub channel: u8,
    pub channel_pixel: u32,
    pub byte_offset: usize,
    pub brightness_limit: BrightnessLimit,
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
    fn span_pixel_byte_range_rejects_ranges_outside_the_led_buffer() {
        let config = config(
            r#"[
                {"name":"first","layout":{"linear_array":{}},"spans":[
                    {"name":"a","channel":0,"start":0,"length":4}
                ]}
            ]"#,
        );

        // The full span fits exactly.
        assert_eq!(config.span_pixel_byte_range(0, 0, 0, 4), Some(0..12));
        // A count running past the end of the channel does not fit the buffer.
        assert_eq!(config.span_pixel_byte_range(0, 0, 0, 5), None);
        // Nor does a start large enough to overflow when added to the span's start.
        assert_eq!(config.span_pixel_byte_range(0, 0, u32::MAX, 1), None);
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
                // First two pixels of span "b" (channel 1, pixels 0..2),
                // offset by channel 0's 2-pixel length.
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
    fn validate_and_encode_fixtures_round_trips_through_postcard() {
        let json = br#"[{"name":"strip","layout":{"linear_array":{}},"spans":[
            {"name":"a","channel":0,"start":0,"length":10}
        ]}]"#;
        let encoded = validate_and_encode_fixtures(json).unwrap();
        let decoded = decode_fixtures(&encoded).unwrap();
        assert_eq!(decoded.as_slice()[0].name().as_str(), "strip");
    }

    #[test]
    fn validate_and_encode_fixtures_rejects_overlapping_spans() {
        let json = br#"[{"name":"strip","layout":{"linear_array":{}},"spans":[
            {"name":"a","channel":0,"start":0,"length":10},
            {"name":"b","channel":0,"start":5,"length":5}
        ]}]"#;
        assert!(validate_and_encode_fixtures(json).is_err());
    }

    #[test]
    fn validate_and_encode_fixtures_rejects_invalid_channel() {
        let json = br#"[{"name":"strip","layout":{"linear_array":{}},"spans":[
            {"name":"a","channel":4,"start":0,"length":1}
        ]}]"#;
        assert!(validate_and_encode_fixtures(json).is_err());
    }

    #[test]
    fn pixel_lookup_covers_every_pixel_in_definition_order() {
        let config = config(
            r#"[
                {"name":"fixture","layout":{"linear_array":{}},"spans":[
                    {"name":"a","channel":0,"start":0,"length":2},
                    {"name":"b","channel":1,"start":2,"length":1,
                     "limit":{"mode":"rescale","limit":{"r":64,"g":64,"b":64}}}
                ]}
            ]"#,
        );

        let lookup = config.pixel_lookup(0);
        assert_eq!(lookup.len(), 3);

        assert_eq!(lookup[0].span_name, "a");
        assert_eq!(lookup[0].channel, 0);
        assert_eq!(lookup[0].channel_pixel, 0);
        assert_eq!(lookup[0].byte_offset, 0);

        assert_eq!(lookup[1].span_name, "a");
        assert_eq!(lookup[1].channel_pixel, 1);
        assert_eq!(lookup[1].byte_offset, 3);

        // Channel 0 is 2 pixels long, so channel 1 starts at byte 6;
        // span "b" itself starts at channel-local pixel 2, adding another 2 pixels (6 bytes).
        assert_eq!(lookup[2].span_name, "b");
        assert_eq!(lookup[2].channel, 1);
        assert_eq!(lookup[2].channel_pixel, 2);
        assert_eq!(lookup[2].byte_offset, 12);
        assert_eq!(
            *lookup[2].brightness_limit.mode(),
            bled_core::config::BrightnessLimitMode::Rescale
        );
    }

    #[test]
    fn pixel_lookup_on_unknown_fixture_is_empty() {
        let config = config(r#"[]"#);
        assert!(config.pixel_lookup(0).is_empty());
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
