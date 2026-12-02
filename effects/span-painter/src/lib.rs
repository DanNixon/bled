#![no_std]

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

wasm_effect!(
    ManifestDef::new("Span Painter")
        .commands(&[
            CMD_DRAW.manifest(),
            CMD_FIXTURE.manifest(),
            CMD_SPAN.manifest(),
        ])
        .parameters(&[PARAM_COLOUR.manifest()]),
    SpanPainter,
    4096,
    3,
    3
);

struct SpanPainter;

impl Effect for SpanPainter {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        // Set default colour to white
        ctx.parameters_mut()
            .set(&PARAM_COLOUR, RGB8::new(255, 255, 255))
            .map_err(|_| ())?;

        Ok(Self)
    }

    fn step_time(&self, _ctx: &Context<'_>) -> u32 {
        100
    }

    fn step(&mut self, ctx: &mut Context<'_>, _timestamp_ms: u32) -> StepResult {
        let command = ctx.command();
        let Ok(draw) = command.get(&CMD_DRAW) else {
            return StepResult::Error;
        };
        if !draw {
            return StepResult::Unchanged;
        }

        let Ok(fixture_index) = command.get(&CMD_FIXTURE) else {
            return StepResult::Error;
        };
        let Ok(span_index) = command.get(&CMD_SPAN) else {
            return StepResult::Error;
        };
        let Ok(colour) = ctx.parameters().get(&PARAM_COLOUR) else {
            return StepResult::Error;
        };

        let Some(pixel_range) = ctx
            .fixtures()
            .span_pixel_range_at::<4>(fixture_index as usize, span_index as usize)
        else {
            return StepResult::Error;
        };

        ctx.frame_mut().pixels_mut()[pixel_range.start as usize..pixel_range.end as usize]
            .fill(colour);

        let _ = ctx.command_mut().set(&CMD_DRAW, false);

        StepResult::Changed
    }
}
