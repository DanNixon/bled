#![no_std]
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use bled_effect::guest::prelude::*;

const CMD_DRAW: Field<bool> = Field::at_bit(0, 0)
    .with_name("Draw")
    .with_description("Set to paint the selected span");
const CMD_FIXTURE: Field<u8> = Field::at_byte(1)
    .with_name("Fixture")
    .with_description("Zero-based target fixture index");
const CMD_SPAN: Field<u8> = Field::at_byte(2)
    .with_name("Span")
    .with_description("Zero-based span index within the fixture");

const PARAM_COLOUR: Field<RGB8> = Field::at_byte(0)
    .with_name("Colour")
    .with_description("RGB colour to paint onto the span");

const MANIFEST: ManifestDef<'static> = ManifestDef::new("Span Painter")
    .commands(&[
        CMD_DRAW.manifest(),
        CMD_FIXTURE.manifest(),
        CMD_SPAN.manifest(),
    ])
    .parameters(&[PARAM_COLOUR.manifest()]);

#[cfg(target_arch = "wasm32")]
wasm_effect!(MANIFEST, SpanPainter, 4096);

struct SpanPainter {
    last_timestamp_ms: Option<u32>,
}

impl Effect for SpanPainter {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        // Set default colour to white
        ctx.parameters_mut()
            .set(&PARAM_COLOUR, RGB8::new(255, 255, 255))
            .unwrap();

        Ok(Self {
            last_timestamp_ms: None,
        })
    }

    fn next_frame_time(&self, _ctx: &Context<'_>) -> u32 {
        self.last_timestamp_ms
            .map_or(0, |last| last.saturating_add(100))
    }

    fn render(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> RenderResult {
        self.last_timestamp_ms = Some(timestamp_ms);

        let command = ctx.command();
        let draw = command.get(&CMD_DRAW).unwrap();
        if !draw {
            return RenderResult::Unchanged;
        }

        let fixture_index = command.get(&CMD_FIXTURE).unwrap();
        let span_index = command.get(&CMD_SPAN).unwrap();
        let colour = ctx.parameters().get(&PARAM_COLOUR).unwrap();

        let Some(pixel_range) = ctx
            .fixtures()
            .span_pixel_range_at::<4>(fixture_index as usize, span_index as usize)
        else {
            return RenderResult::Error;
        };

        ctx.frame_mut().pixels_mut()[pixel_range.start as usize..pixel_range.end as usize]
            .fill(colour);

        ctx.command_mut().set(&CMD_DRAW, false).unwrap();

        RenderResult::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARAMETER_LEN: usize = MANIFEST.parameter_bytes();
    const COMMAND_LEN: usize = MANIFEST.command_bytes();

    const WHITE: RGB8 = RGB8::new(255, 255, 255);
    const GREEN: RGB8 = RGB8::new(0, 200, 0);
    const BLUE: RGB8 = RGB8::new(0, 0, 200);
    const BLACK: RGB8 = RGB8::new(0, 0, 0);

    fn fixtures_from_json(json: &[u8]) -> Fixtures {
        bled_effect::bled_core::io::decode_json(json).unwrap()
    }

    /// Fixture 0 has spans over pixels 0..3 and 3..8; fixture 1 over pixels 8..12.
    fn two_fixture_fixtures() -> Fixtures {
        fixtures_from_json(
            br#"[
                {"name":"strip","layout":{"linear_array":{}},"spans":[
                    {"name":"a","channel":0,"start":0,"length":3},
                    {"name":"b","channel":0,"start":3,"length":5}
                ]},
                {"name":"other","layout":{"linear_array":{}},"spans":[
                    {"name":"c","channel":0,"start":8,"length":4}
                ]}
            ]"#,
        )
    }

    fn params_with_colour(colour: RGB8) -> [u8; PARAMETER_LEN] {
        let mut raw = [0u8; PARAMETER_LEN];
        TypedBufferMut::new(&mut raw)
            .set(&PARAM_COLOUR, colour)
            .unwrap();
        raw
    }

    fn command_with(draw: bool, fixture: u8, span: u8) -> [u8; COMMAND_LEN] {
        let mut raw = [0u8; COMMAND_LEN];
        let mut buf = TypedBufferMut::new(&mut raw);
        buf.set(&CMD_DRAW, draw).unwrap();
        buf.set(&CMD_FIXTURE, fixture).unwrap();
        buf.set(&CMD_SPAN, span).unwrap();
        raw
    }

    fn render_frame(
        effect: &mut SpanPainter,
        fixtures: &Fixtures,
        pixels: &mut [RGB8],
        params: &mut [u8; PARAMETER_LEN],
        command: &mut [u8; COMMAND_LEN],
        timestamp_ms: u32,
    ) -> RenderResult {
        let mut ctx = Context::from_pixels(fixtures, pixels, command, params);
        effect.render(&mut ctx, timestamp_ms)
    }

    #[test]
    fn new_initializes_default_colour_and_schedule() {
        let fixtures = two_fixture_fixtures();
        let mut frame = [0u8; 12 * 3];
        let mut command = [0u8; COMMAND_LEN];
        let mut params = [0u8; PARAMETER_LEN];

        let mut ctx = Context::new(&fixtures, &mut frame, &mut command, &mut params);
        let mut effect = SpanPainter::new(&mut ctx).unwrap();
        assert_eq!(ctx.parameters().get(&PARAM_COLOUR).unwrap(), WHITE);
        assert_eq!(effect.next_frame_time(&ctx), 0);

        assert_eq!(effect.render(&mut ctx, 250), RenderResult::Unchanged);
        assert_eq!(effect.next_frame_time(&ctx), 350);
    }

    #[test]
    fn paints_the_selected_span_and_clears_the_draw_command() {
        let fixtures = two_fixture_fixtures();
        let mut params = params_with_colour(GREEN);
        let mut command = command_with(true, 0, 1);
        let mut effect = SpanPainter {
            last_timestamp_ms: None,
        };
        let mut pixels = [BLACK; 12];

        assert_eq!(
            render_frame(
                &mut effect,
                &fixtures,
                &mut pixels,
                &mut params,
                &mut command,
                0
            ),
            RenderResult::Changed
        );
        assert!(pixels[3..8].iter().all(|&pixel| pixel == GREEN));
        assert!(pixels[..3].iter().all(|&pixel| pixel == BLACK));
        assert!(pixels[8..].iter().all(|&pixel| pixel == BLACK));
        // The draw flag is consumed in the command buffer so the span is not repainted every frame.
        assert!(!TypedBuffer::new(&command).get(&CMD_DRAW).unwrap());
    }

    #[test]
    fn selects_the_span_within_the_selected_fixture() {
        let fixtures = two_fixture_fixtures();
        let mut params = params_with_colour(BLUE);
        let mut command = command_with(true, 1, 0);
        let mut effect = SpanPainter {
            last_timestamp_ms: None,
        };
        let mut pixels = [BLACK; 12];

        assert_eq!(
            render_frame(
                &mut effect,
                &fixtures,
                &mut pixels,
                &mut params,
                &mut command,
                0
            ),
            RenderResult::Changed
        );
        assert!(pixels[8..12].iter().all(|&pixel| pixel == BLUE));
        assert!(pixels[..8].iter().all(|&pixel| pixel == BLACK));
    }

    #[test]
    fn does_nothing_without_the_draw_command() {
        let fixtures = two_fixture_fixtures();
        let mut params = params_with_colour(GREEN);
        let mut command = command_with(false, 0, 1);
        let mut effect = SpanPainter {
            last_timestamp_ms: None,
        };
        let mut pixels = [BLACK; 12];

        assert_eq!(
            render_frame(
                &mut effect,
                &fixtures,
                &mut pixels,
                &mut params,
                &mut command,
                0
            ),
            RenderResult::Unchanged
        );
        assert!(pixels.iter().all(|&pixel| pixel == BLACK));
    }

    #[test]
    fn reports_an_error_for_an_unknown_span_and_keeps_the_draw_command() {
        let fixtures = two_fixture_fixtures();
        let mut params = params_with_colour(GREEN);
        let mut command = command_with(true, 0, 9);
        let mut effect = SpanPainter {
            last_timestamp_ms: None,
        };
        let mut pixels = [BLACK; 12];

        assert_eq!(
            render_frame(
                &mut effect,
                &fixtures,
                &mut pixels,
                &mut params,
                &mut command,
                0
            ),
            RenderResult::Error
        );
        assert!(pixels.iter().all(|&pixel| pixel == BLACK));
        // The command is left intact so the caller can retry with a valid target.
        assert!(TypedBuffer::new(&command).get(&CMD_DRAW).unwrap());
    }
}
