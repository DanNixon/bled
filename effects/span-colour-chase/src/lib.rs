#![no_std]

use bled_effect::guest::prelude::*;

const PARAM_DELAY: Field<u16> = Field::at_byte(0)
    .with_name("Delay")
    .with_description("Time between colour steps in milliseconds");
const PARAM_BRIGHTNESS: Field<u8> = Field::at_byte(2)
    .with_name("Brightness")
    .with_description("Maximum channel intensity");

wasm_effect!(
    ManifestDef::new("Span Col. Chase")
        .parameters(&[PARAM_DELAY.manifest(), PARAM_BRIGHTNESS.manifest(),]),
    SpanColourChase,
    4096,
    0,
    3
);

struct SpanColourChase {
    span_index: usize,
    colour_index: usize,
}

impl Effect for SpanColourChase {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        let mut params = ctx.parameters_mut();
        params.set(&PARAM_DELAY, 500).map_err(|_| ())?;
        params.set(&PARAM_BRIGHTNESS, 0x0F).map_err(|_| ())?;

        Ok(Self {
            span_index: 0,
            colour_index: 0,
        })
    }

    fn step_time(&self, ctx: &Context<'_>) -> u32 {
        ctx.parameters().get(&PARAM_DELAY).unwrap_or(500) as u32
    }

    fn step(&mut self, ctx: &mut Context<'_>, _timestamp_ms: u32) -> StepResult {
        let Ok(brightness) = ctx.parameters().get(&PARAM_BRIGHTNESS) else {
            return StepResult::Error;
        };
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
            return StepResult::Unchanged;
        }

        let target_span = self.span_index % total_spans;
        let Some((_, _, span)) = ctx.fixtures().span_at(target_span) else {
            return StepResult::Error;
        };
        let Some(pixel_range) = ctx.fixtures().span_pixel_range::<4>(span) else {
            return StepResult::Error;
        };

        let (red, green, blue) = colours[self.colour_index % colours.len()];
        ctx.frame_mut().pixels_mut()[pixel_range.start as usize..pixel_range.end as usize]
            .fill(RGB8::new(red, green, blue));

        self.colour_index = (self.colour_index + 1) % colours.len();
        if self.colour_index == 0 {
            self.span_index = (self.span_index + 1) % total_spans;
        }

        StepResult::Changed
    }
}
