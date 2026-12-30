#![no_std]
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use bled_effect::guest::prelude::*;

const PARAM_DELAY: Field<u16> = Field::at_byte(0)
    .with_name("Delay")
    .with_description("Time between colour steps in milliseconds");
const PARAM_BRIGHTNESS: Field<u8> = Field::at_byte(2)
    .with_name("Brightness")
    .with_description("Maximum channel intensity");

const MANIFEST: ManifestDef<'static> = ManifestDef::new("Span Col. Chase")
    .parameters(&[PARAM_DELAY.manifest(), PARAM_BRIGHTNESS.manifest()]);

#[cfg(target_arch = "wasm32")]
wasm_effect!(MANIFEST, SpanColourChase, 4096);

struct SpanColourChase {
    span_index: usize,
    colour_index: usize,
    last_timestamp_ms: Option<u32>,
}

impl Effect for SpanColourChase {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        let mut params = ctx.parameters_mut();
        params.set(&PARAM_DELAY, 500).unwrap();
        params.set(&PARAM_BRIGHTNESS, 0xFF).unwrap();

        Ok(Self {
            span_index: 0,
            colour_index: 0,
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
            (brightness, 0, 0),
            (0, brightness, 0),
            (0, 0, brightness),
            (0, brightness, brightness),
            (brightness, 0, brightness),
            (brightness, brightness, 0),
            (brightness, brightness, brightness),
            (0, 0, 0),
        ];

        let total_spans = ctx.fixtures().span_count();
        if total_spans == 0 {
            return RenderResult::Unchanged;
        }

        let target_span = self.span_index % total_spans;
        let Some((_, _, span)) = ctx.fixtures().span_at(target_span) else {
            return RenderResult::Error;
        };
        let Some(pixel_range) = ctx.fixtures().span_pixel_range::<4>(span) else {
            return RenderResult::Error;
        };

        let (red, green, blue) = colours[self.colour_index % colours.len()];
        ctx.frame_mut().pixels_mut()[pixel_range.start as usize..pixel_range.end as usize]
            .fill(RGB8::new(red, green, blue));

        self.colour_index = (self.colour_index + 1) % colours.len();
        if self.colour_index == 0 {
            self.span_index = (self.span_index + 1) % total_spans;
        }

        RenderResult::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARAMETER_LEN: usize = MANIFEST.parameter_bytes();

    const BRIGHTNESS: u8 = 128;
    const RED: RGB8 = RGB8::new(BRIGHTNESS, 0, 0);
    const GREEN: RGB8 = RGB8::new(0, BRIGHTNESS, 0);
    const BLUE: RGB8 = RGB8::new(0, 0, BRIGHTNESS);
    const BLACK: RGB8 = RGB8::new(0, 0, 0);

    fn fixtures_from_json(json: &[u8]) -> Fixtures {
        bled_effect::bled_core::io::decode_json(json).unwrap()
    }

    /// One fixture with two spans covering global pixels 0..3 and 3..8.
    fn two_span_fixtures() -> Fixtures {
        fixtures_from_json(
            br#"[{"name":"strip","layout":{"linear_array":{}},"spans":[
                {"name":"a","channel":0,"start":0,"length":3},
                {"name":"b","channel":0,"start":3,"length":5}
            ]}]"#,
        )
    }

    fn default_params() -> [u8; PARAMETER_LEN] {
        let mut raw = [0u8; PARAMETER_LEN];
        let mut params = TypedBufferMut::new(&mut raw);
        params.set(&PARAM_DELAY, 500).unwrap();
        params.set(&PARAM_BRIGHTNESS, BRIGHTNESS).unwrap();
        raw
    }

    fn make_effect() -> SpanColourChase {
        SpanColourChase {
            span_index: 0,
            colour_index: 0,
            last_timestamp_ms: None,
        }
    }

    fn render_frame(
        effect: &mut SpanColourChase,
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
        let fixtures = two_span_fixtures();
        let mut frame = [0u8; 8 * 3];
        let mut command = [];
        let mut params = [0u8; PARAMETER_LEN];

        let mut ctx = Context::new(&fixtures, &mut frame, &mut command, &mut params);
        let mut effect = SpanColourChase::new(&mut ctx).unwrap();
        assert_eq!(ctx.parameters().get(&PARAM_DELAY).unwrap(), 500);
        assert_eq!(ctx.parameters().get(&PARAM_BRIGHTNESS).unwrap(), 0xFF);
        assert_eq!(effect.next_frame_time(&ctx), 0);

        assert_eq!(effect.render(&mut ctx, 100), RenderResult::Changed);
        assert_eq!(effect.next_frame_time(&ctx), 600);

        // Zero delay is clamped to at least 1 ms.
        ctx.parameters_mut().set(&PARAM_DELAY, 0).unwrap();
        assert_eq!(effect.next_frame_time(&ctx), 101);
    }

    #[test]
    fn refills_the_current_span_with_each_palette_colour() {
        let fixtures = two_span_fixtures();
        let mut params = default_params();
        let mut effect = make_effect();
        let mut pixels = [BLACK; 8];

        // Each render repaints the whole first span with the next colour.
        let first_span_colours = [RED, GREEN, BLUE];
        for (step, colour) in first_span_colours.iter().enumerate() {
            assert_eq!(
                render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0),
                RenderResult::Changed
            );
            assert!(
                pixels[..3].iter().all(|&pixel| pixel == *colour),
                "span 0 should be {colour:?} after {} renders",
                step + 1
            );
            assert!(pixels[3..].iter().all(|&pixel| pixel == BLACK));
        }
        // The remaining palette entries (cyan, magenta, yellow, white, black)
        // finish the cycle, leaving the span black and advancing to span 1.
        for _ in 3..8 {
            render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0);
        }
        assert!(pixels[..3].iter().all(|&pixel| pixel == BLACK));
        assert_eq!(effect.span_index, 1);
        assert_eq!(effect.colour_index, 0);
    }

    #[test]
    fn moves_to_the_next_span_after_a_full_colour_cycle() {
        let fixtures = two_span_fixtures();
        let mut params = default_params();
        let mut effect = make_effect();
        let mut pixels = [BLACK; 8];

        for _ in 0..8 {
            render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0);
        }
        assert_eq!(effect.span_index, 1);

        // Span 1 restarts the palette at red.
        render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0);
        assert!(pixels[3..].iter().all(|&pixel| pixel == RED));
        // The first span keeps whatever the previous cycle left it.
        assert!(pixels[..3].iter().all(|&pixel| pixel == BLACK));
    }

    #[test]
    fn wraps_back_to_the_first_span_after_all_spans() {
        let fixtures = two_span_fixtures();
        let mut params = default_params();
        let mut effect = make_effect();
        let mut pixels = [BLACK; 8];

        // Two spans times eight palette entries completes one full round.
        for _ in 0..16 {
            render_frame(&mut effect, &fixtures, &mut pixels, &mut params, 0);
        }
        assert_eq!(effect.span_index, 0);
        assert_eq!(effect.colour_index, 0);
    }

    #[test]
    fn returns_unchanged_without_spans() {
        let fixtures =
            fixtures_from_json(br#"[{"name":"empty","layout":{"linear_array":{}},"spans":[]}]"#);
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
