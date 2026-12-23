#![no_std]
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use bled_effect::guest::prelude::*;

const PARAM_DELAY: Field<u16> = Field::at_byte(0)
    .with_name("Delay")
    .with_description("Time between pixel steps in milliseconds");
const PARAM_BRIGHTNESS: Field<u8> = Field::at_byte(2)
    .with_name("Brightness")
    .with_description("Maximum channel intensity");

#[cfg(target_arch = "wasm32")]
wasm_effect!(
    ManifestDef::new("Mat. Col. Chase")
        .parameters(&[PARAM_DELAY.manifest(), PARAM_BRIGHTNESS.manifest(),]),
    MatrixColourChase,
    4096
);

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
