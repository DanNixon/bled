#![no_std]
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use bled_effect::guest::prelude::*;

const PARAM_DELAY: Field<u16> = Field::at_byte(0)
    .with_name("Delay")
    .with_description("Time between pixel steps in milliseconds");
const PARAM_BRIGHTNESS: Field<u8> = Field::at_byte(2)
    .with_name("Brightness")
    .with_description("Maximum channel intensity");

const MANIFEST: ManifestDef<'static> = ManifestDef::new("Mat. Col. Chase")
    .parameters(&[PARAM_DELAY.manifest(), PARAM_BRIGHTNESS.manifest()]);

#[cfg(target_arch = "wasm32")]
wasm_effect!(MANIFEST, MatrixColourChase, 4096);

struct MatrixColourChase {
    colour_index: usize,
    fixture_index: usize,
    column: u32,
    row: u32,
    last_timestamp_ms: Option<u32>,
}

impl Effect for MatrixColourChase {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        let mut params = ctx.parameters_mut();
        params.set(&PARAM_DELAY, 100).unwrap();
        params.set(&PARAM_BRIGHTNESS, 0xFF).unwrap();

        Ok(Self {
            colour_index: 0,
            fixture_index: 0,
            column: 0,
            row: 0,
            last_timestamp_ms: None,
        })
    }

    fn next_frame_time(&self, ctx: &Context<'_>) -> u32 {
        let delay = (ctx.parameters().get(&PARAM_DELAY).unwrap() as u32).max(1);
        self.last_timestamp_ms
            .map_or(0, |last| last.saturating_add(delay))
    }

    fn render(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> RenderResult {
        self.last_timestamp_ms = Some(timestamp_ms);

        let brightness = ctx.parameters().get(&PARAM_BRIGHTNESS).unwrap();
        let colours = [
            RGB8::new(brightness, 0, 0),                   // Red
            RGB8::new(0, brightness, 0),                   // Green
            RGB8::new(0, 0, brightness),                   // Blue
            RGB8::new(0, brightness, brightness),          // Cyan
            RGB8::new(brightness, 0, brightness),          // Magenta
            RGB8::new(brightness, brightness, 0),          // Yellow
            RGB8::new(brightness, brightness, brightness), // White
            RGB8::new(0, 0, 0),                            // Black
        ];

        let matrix_fixtures: heapless::Vec<(usize, Matrix2d), MAX_FIXTURE_COUNT> = ctx
            .fixtures()
            .as_slice()
            .iter()
            .enumerate()
            .filter_map(|(idx, fixture)| match fixture.layout() {
                PixelLayout::Matrix2d(matrix) => Some((idx, *matrix)),
                _ => None,
            })
            .collect();

        if matrix_fixtures.is_empty() {
            return RenderResult::Unchanged;
        }

        let (target_fixture_idx, target_matrix) =
            matrix_fixtures[self.fixture_index % matrix_fixtures.len()];

        let width = *target_matrix.width();
        let height = *target_matrix.height();

        if width == 0 || height == 0 {
            return RenderResult::Unchanged;
        }

        let col = self.column % width;
        let row = self.row % height;

        let Some(local_pixel_idx) = target_matrix.pixel_index(Point::new(col as i32, row as i32))
        else {
            return RenderResult::Error;
        };

        let Some(global_pixel_idx) = ctx
            .fixtures()
            .fixture_pixel_index::<4>(target_fixture_idx, local_pixel_idx)
        else {
            return RenderResult::Error;
        };

        let colour = colours[self.colour_index % colours.len()];
        let pixels = ctx.frame_mut().pixels_mut();
        if global_pixel_idx >= pixels.len() {
            return RenderResult::Error;
        }
        pixels[global_pixel_idx] = colour;

        self.row = row + 1;
        if self.row >= height {
            self.row = 0;
            self.column = col + 1;
            if self.column >= width {
                self.column = 0;
                self.fixture_index = (self.fixture_index + 1) % matrix_fixtures.len();
                if self.fixture_index == 0 {
                    self.colour_index = (self.colour_index + 1) % colours.len();
                }
            }
        }

        RenderResult::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::fmt::Write;

    const PARAMETER_LEN: usize = MANIFEST.parameter_bytes();

    const BRIGHTNESS: u8 = 200;
    const RED: RGB8 = RGB8::new(BRIGHTNESS, 0, 0);
    const GREEN: RGB8 = RGB8::new(0, BRIGHTNESS, 0);
    const BLACK: RGB8 = RGB8::new(0, 0, 0);

    struct SliceWriter<'a> {
        buf: &'a mut [u8],
        pos: usize,
    }

    impl core::fmt::Write for SliceWriter<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let bytes = s.as_bytes();
            self.buf[self.pos..self.pos + bytes.len()].copy_from_slice(bytes);
            self.pos += bytes.len();
            Ok(())
        }
    }

    fn fixtures_from_json(json: &[u8]) -> Fixtures {
        bled_effect::bled_core::io::decode_json(json).unwrap()
    }

    fn matrix_json(buf: &mut [u8], width: u32, height: u32, length: u32) -> &[u8] {
        let mut writer = SliceWriter { buf, pos: 0 };
        write!(
            writer,
            r#"[{{"name":"matrix","layout":{{"matrix2d":{{"width":{width},"height":{height},"origin":"TopLeft","layout":"RowMajor","wiring_order":"Linear"}}}},"spans":[{{"name":"panel","channel":0,"start":0,"length":{length}}}]}}]"#
        )
        .unwrap();
        let pos = writer.pos;
        &buf[..pos]
    }

    fn matrix_fixtures(width: u32, height: u32) -> Fixtures {
        let mut buf = [0u8; 512];
        let json = matrix_json(&mut buf, width, height, width * height);
        fixtures_from_json(json)
    }

    fn two_matrix_fixtures() -> Fixtures {
        fixtures_from_json(
            br#"[
                {"name":"m0","layout":{"matrix2d":{"width":2,"height":2,"origin":"TopLeft","layout":"RowMajor","wiring_order":"Linear"}},"spans":[{"name":"s0","channel":0,"start":0,"length":4}]},
                {"name":"m1","layout":{"matrix2d":{"width":2,"height":2,"origin":"TopLeft","layout":"RowMajor","wiring_order":"Linear"}},"spans":[{"name":"s1","channel":0,"start":4,"length":4}]}
            ]"#,
        )
    }

    fn default_params() -> [u8; PARAMETER_LEN] {
        let mut raw = [0u8; PARAMETER_LEN];
        let mut params = TypedBufferMut::new(&mut raw);
        params.set(&PARAM_DELAY, 100).unwrap();
        params.set(&PARAM_BRIGHTNESS, BRIGHTNESS).unwrap();
        raw
    }

    fn make_effect() -> MatrixColourChase {
        MatrixColourChase {
            colour_index: 0,
            fixture_index: 0,
            column: 0,
            row: 0,
            last_timestamp_ms: None,
        }
    }

    fn render_frame(
        effect: &mut MatrixColourChase,
        fixtures: &Fixtures,
        pixels: &mut [RGB8],
        params: &mut [u8; PARAMETER_LEN],
        timestamp_ms: u32,
    ) -> RenderResult {
        let mut command = [];
        let mut ctx = Context::from_pixels(fixtures, pixels, &mut command, params);
        effect.render(&mut ctx, timestamp_ms)
    }

    #[test]
    fn new_initializes_defaults_and_schedules_frames() {
        let fixtures = matrix_fixtures(2, 2);
        let mut frame = [0u8; 4 * 3];
        let mut command = [];
        let mut params = [0u8; PARAMETER_LEN];

        let mut ctx = Context::new(&fixtures, &mut frame, &mut command, &mut params);
        let mut effect = MatrixColourChase::new(&mut ctx).unwrap();
        assert_eq!(ctx.parameters().get(&PARAM_DELAY).unwrap(), 100);
        assert_eq!(ctx.parameters().get(&PARAM_BRIGHTNESS).unwrap(), 0xFF);
        assert_eq!(effect.next_frame_time(&ctx), 0);

        assert_eq!(effect.render(&mut ctx, 50), RenderResult::Changed);
        assert_eq!(effect.next_frame_time(&ctx), 150);

        // Zero delay is clamped to at least 1 ms.
        ctx.parameters_mut().set(&PARAM_DELAY, 0).unwrap();
        assert_eq!(effect.next_frame_time(&ctx), 51);
    }

    #[test]
    fn paints_one_pixel_per_frame_down_each_column() {
        let fixtures = matrix_fixtures(4, 2);
        let mut params = default_params();
        let mut effect = make_effect();
        let mut pixels = [BLACK; 8];

        // The scan walks down each column before moving to the next,
        // so on a 4x2 matrix the global pixel order is 0, 4, 1, 5, 2, 6, 3, 7.
        let order = [0, 4, 1, 5, 2, 6, 3, 7];
        for painted in 0..order.len() {
            assert_eq!(
                render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0),
                RenderResult::Changed
            );
            for (idx, &pixel) in pixels.iter().enumerate() {
                let expected = if order[..=painted].contains(&idx) {
                    RED
                } else {
                    BLACK
                };
                assert_eq!(pixel, expected, "pixel {idx} after {} renders", painted + 1);
            }
        }
        // A full sweep advances to the next palette colour.
        assert_eq!(effect.colour_index, 1);

        // The next sweep starts over at the first pixel, in green.
        render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0);
        assert_eq!(pixels[0], GREEN);
    }

    #[test]
    fn palette_wraps_after_eight_sweeps() {
        let fixtures = matrix_fixtures(4, 2);
        let mut params = default_params();
        let mut effect = make_effect();
        let mut pixels = [BLACK; 8];

        // Eight sweeps of eight pixels consume all eight palette entries,
        // the last of which is black.
        for _ in 0..64 {
            assert_eq!(
                render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0),
                RenderResult::Changed
            );
        }
        assert_eq!(effect.colour_index, 0);
        assert_eq!(effect.fixture_index, 0);
        assert!(pixels.iter().all(|&pixel| pixel == BLACK));
    }

    #[test]
    fn cycles_across_multiple_matrix_fixtures() {
        let fixtures = two_matrix_fixtures();
        let mut params = default_params();
        let mut effect = make_effect();
        let mut pixels = [BLACK; 8];

        // One sweep covers the first fixture only; the colour stays put.
        for _ in 0..4 {
            render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0);
        }
        assert_eq!(effect.fixture_index, 1);
        assert_eq!(effect.colour_index, 0);
        assert!(pixels[..4].iter().all(|&pixel| pixel == RED));
        assert!(pixels[4..].iter().all(|&pixel| pixel == BLACK));

        // Sweeping the second fixture wraps back to the first and advances the colour.
        for _ in 0..4 {
            render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0);
        }
        assert_eq!(effect.fixture_index, 0);
        assert_eq!(effect.colour_index, 1);
        assert!(pixels.iter().all(|&pixel| pixel == RED));
    }

    #[test]
    fn returns_unchanged_without_a_matrix_fixture() {
        let fixtures = fixtures_from_json(
            br#"[{"name":"line","layout":{"linear_array":{}},"spans":[{"name":"s","channel":0,"start":0,"length":8}]}]"#,
        );
        let mut params = default_params();
        let mut effect = make_effect();
        let mut pixels = [BLACK; 8];

        assert_eq!(
            render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0),
            RenderResult::Unchanged
        );
        assert!(pixels.iter().all(|&pixel| pixel == BLACK));
    }

    #[test]
    fn returns_unchanged_for_a_degenerate_matrix() {
        let fixtures = matrix_fixtures(0, 0);
        let mut params = default_params();
        let mut effect = make_effect();
        let mut pixels = [BLACK; 8];

        assert_eq!(
            render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0),
            RenderResult::Unchanged
        );
        assert!(pixels.iter().all(|&pixel| pixel == BLACK));
    }
}
