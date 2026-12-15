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

#[cfg(target_arch = "wasm32")]
wasm_effect!(
    ManifestDef::new("Span Painter")
        .commands(&[
            CMD_DRAW.manifest(),
            CMD_FIXTURE.manifest(),
            CMD_SPAN.manifest(),
        ])
        .parameters(&[PARAM_COLOUR.manifest()]),
    SpanPainter,
    4096
);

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
