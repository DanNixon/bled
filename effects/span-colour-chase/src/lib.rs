#![no_std]
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use bled_effect::guest::prelude::*;

const PARAM_DELAY: Field<u16> = Field::at_byte(0)
    .with_name("Delay")
    .with_description("Time between colour steps in milliseconds");
const PARAM_BRIGHTNESS: Field<u8> = Field::at_byte(2)
    .with_name("Brightness")
    .with_description("Maximum channel intensity");

#[cfg(target_arch = "wasm32")]
wasm_effect!(
    ManifestDef::new("Span Col. Chase")
        .parameters(&[PARAM_DELAY.manifest(), PARAM_BRIGHTNESS.manifest(),]),
    SpanColourChase,
    4096
);

struct SpanColourChase {
    span_index: usize,
    colour_index: usize,
    last_timestamp_ms: Option<u32>,
}

impl Effect for SpanColourChase {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        let mut params = ctx.parameters_mut();
        params.set(&PARAM_DELAY, 500).unwrap();
        params.set(&PARAM_BRIGHTNESS, 0x0F).unwrap();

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
