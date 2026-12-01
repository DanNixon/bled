#![no_std]

use bled_effect::guest::prelude::*;
use core::convert::Infallible;
use embedded_graphics::{
    Drawable, Pixel,
    draw_target::DrawTarget,
    geometry::{Dimensions, OriginDimensions},
    mono_font::{MonoFont, MonoTextStyle, ascii::FONT_5X8},
    pixelcolor::{Rgb888, RgbColor},
    text::{Baseline, Text},
};

const PARAM_FONT_INDEX: usize = 0;
const PARAM_SCROLL_SPEED_INDEX: usize = 1;
const PARAM_TEXT_RED_INDEX: usize = 2;
const PARAM_TEXT_GREEN_INDEX: usize = 3;
const PARAM_TEXT_BLUE_INDEX: usize = 4;
const PARAM_BG_RED_INDEX: usize = 5;
const PARAM_BG_GREEN_INDEX: usize = 6;
const PARAM_BG_BLUE_INDEX: usize = 7;
const PARAM_TEXT_START: usize = 8;
const MAX_TEXT_BYTES: usize = 64;
const PARAMETER_LEN: usize = PARAM_TEXT_START + MAX_TEXT_BYTES;

const DEFAULT_SCROLL_SPEED: u8 = 10;
const DEFAULT_TEXT: &[u8] = b"Hello, BLED!";
const STATIC_POLL_INTERVAL_MS: u32 = 100;

#[cfg(target_arch = "wasm32")]
wasm_effect!(
    br#"{
        "name": "Matrix Text",
        "command_descriptors": [],
        "parameter_descriptors": [
            { "name": "Font", "start": 0, "end": 7 },
            { "name": "Scroll Speed", "start": 8, "end": 15 },
            { "name": "Text Red", "start": 16, "end": 23 },
            { "name": "Text Green", "start": 24, "end": 31 },
            { "name": "Text Blue", "start": 32, "end": 39 },
            { "name": "Background Red", "start": 40, "end": 47 },
            { "name": "Background Green", "start": 48, "end": 55 },
            { "name": "Background Blue", "start": 56, "end": 63 },
            { "name": "Text", "start": 64, "end": 575 }
        ]
    }"#,
    MatrixText,
    4096,
    0,
    72
);

struct MatrixCanvas<'a> {
    fixture_idx: usize,
    matrix: Matrix2d,
    fixtures: &'a Fixtures,
    pixels: &'a mut [RGB8],
}

impl<'a> MatrixCanvas<'a> {
    fn new(
        fixture_idx: usize,
        matrix: Matrix2d,
        fixtures: &'a Fixtures,
        pixels: &'a mut [RGB8],
    ) -> Self {
        Self {
            fixture_idx,
            matrix,
            fixtures,
            pixels,
        }
    }

    fn set_pixel(&mut self, point: Point, color: Rgb888) {
        let Some(local_idx) = self.matrix.pixel_index(point) else {
            return;
        };
        let Some(global_idx) = self
            .fixtures
            .fixture_pixel_index::<4>(self.fixture_idx, local_idx)
        else {
            return;
        };
        if let Some(slot) = self.pixels.get_mut(global_idx) {
            *slot = RGB8::new(color.r(), color.g(), color.b());
        }
    }
}

impl OriginDimensions for MatrixCanvas<'_> {
    fn size(&self) -> Size {
        self.matrix.size()
    }
}

impl DrawTarget for MatrixCanvas<'_> {
    type Color = Rgb888;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, color) in pixels {
            self.set_pixel(point, color);
        }
        Ok(())
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        let width = *self.matrix.width() as i32;
        let height = *self.matrix.height() as i32;
        for y in 0..height {
            for x in 0..width {
                self.set_pixel(Point::new(x, y), color);
            }
        }
        Ok(())
    }
}

fn select_font(font_id: u8) -> &'static MonoFont<'static> {
    match font_id {
        0 => &FONT_5X8,
        _ => &FONT_5X8,
    }
}

fn decode_text<'a>(raw: &[u8], scratch: &'a mut [u8; MAX_TEXT_BYTES]) -> &'a str {
    let end = raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len());
    let trimmed = &raw[..end];

    if let Ok(valid) = core::str::from_utf8(trimmed) {
        let len = valid.len().min(MAX_TEXT_BYTES);
        scratch[..len].copy_from_slice(&valid.as_bytes()[..len]);
        return core::str::from_utf8(&scratch[..len]).unwrap_or("");
    }

    let mut written = 0;
    for chunk in trimmed.utf8_chunks() {
        let valid_bytes = chunk.valid().as_bytes();
        let copy_len = valid_bytes.len().min(MAX_TEXT_BYTES - written);
        scratch[written..written + copy_len].copy_from_slice(&valid_bytes[..copy_len]);
        written += copy_len;

        if !chunk.invalid().is_empty() && written < MAX_TEXT_BYTES {
            scratch[written] = b'?';
            written += 1;
        }
    }

    // `scratch[..written]` contains only valid UTF-8 slices and ASCII `'?'`.
    core::str::from_utf8(&scratch[..written]).unwrap_or("")
}

struct MatrixText {
    last_parameters: [u8; PARAMETER_LEN],
    has_rendered: bool,
    scroll_pos: u32,
    accum_ms: u32,
    last_timestamp_ms: Option<u32>,
}

impl Effect for MatrixText {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        let params = ctx.parameters_mut();
        params.fill(0);
        params[PARAM_FONT_INDEX] = 0;
        params[PARAM_SCROLL_SPEED_INDEX] = DEFAULT_SCROLL_SPEED;
        params[PARAM_TEXT_RED_INDEX] = 255;
        params[PARAM_TEXT_GREEN_INDEX] = 255;
        params[PARAM_TEXT_BLUE_INDEX] = 255;
        params[PARAM_BG_RED_INDEX] = 0;
        params[PARAM_BG_GREEN_INDEX] = 0;
        params[PARAM_BG_BLUE_INDEX] = 0;
        params[PARAM_TEXT_START..PARAM_TEXT_START + DEFAULT_TEXT.len()]
            .copy_from_slice(DEFAULT_TEXT);

        let mut last_parameters = [0u8; PARAMETER_LEN];
        last_parameters.copy_from_slice(params);

        Ok(Self {
            last_parameters,
            has_rendered: false,
            scroll_pos: 0,
            accum_ms: 0,
            last_timestamp_ms: None,
        })
    }

    fn step_time(&self, ctx: &Context<'_>) -> u32 {
        let speed = ctx.parameters()[PARAM_SCROLL_SPEED_INDEX];
        if speed == 0 {
            STATIC_POLL_INTERVAL_MS
        } else {
            (1000 / speed as u32).max(1)
        }
    }

    fn step(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> StepResult {
        // Copy parameters locally so `ctx` can be split into `fixtures` and `frame_mut`.
        let mut parameters = [0u8; PARAMETER_LEN];
        parameters.copy_from_slice(ctx.parameters());

        let fixtures = ctx.fixtures();
        let pixels = ctx.frame_mut().pixels_mut();
        self.step_with(fixtures, pixels, &parameters, timestamp_ms)
    }
}

impl MatrixText {
    fn step_with(
        &mut self,
        fixtures: &Fixtures,
        pixels: &mut [RGB8],
        parameters: &[u8; PARAMETER_LEN],
        timestamp_ms: u32,
    ) -> StepResult {
        let first_matrix = fixtures
            .as_slice()
            .iter()
            .enumerate()
            .find_map(|(idx, fixture)| match fixture.layout() {
                PixelLayout::Matrix2d(matrix) => Some((idx, *matrix)),
                _ => None,
            });

        let Some((target_fixture_idx, target_matrix)) = first_matrix else {
            return StepResult::Unchanged;
        };

        let width = *target_matrix.width();
        let height = *target_matrix.height();
        if width == 0 || height == 0 {
            return StepResult::Unchanged;
        }

        let params_changed = parameters != &self.last_parameters;
        let font_or_text_changed = parameters[PARAM_FONT_INDEX]
            != self.last_parameters[PARAM_FONT_INDEX]
            || parameters[PARAM_TEXT_START..] != self.last_parameters[PARAM_TEXT_START..];

        if font_or_text_changed {
            self.scroll_pos = 0;
            self.accum_ms = 0;
        }

        let font = select_font(parameters[PARAM_FONT_INDEX]);
        let scroll_speed = parameters[PARAM_SCROLL_SPEED_INDEX];
        let text_colour = Rgb888::new(
            parameters[PARAM_TEXT_RED_INDEX],
            parameters[PARAM_TEXT_GREEN_INDEX],
            parameters[PARAM_TEXT_BLUE_INDEX],
        );
        let bg_colour = Rgb888::new(
            parameters[PARAM_BG_RED_INDEX],
            parameters[PARAM_BG_GREEN_INDEX],
            parameters[PARAM_BG_BLUE_INDEX],
        );

        let mut scratch = [0u8; MAX_TEXT_BYTES];
        let text = decode_text(&parameters[PARAM_TEXT_START..], &mut scratch);

        let style = MonoTextStyle::new(font, text_colour);
        let text_width = if text.is_empty() {
            0
        } else {
            Text::with_baseline(text, Point::zero(), style, Baseline::Top)
                .bounding_box()
                .size
                .width
        };

        let advance = if scroll_speed == 0 || text_width == 0 {
            self.scroll_pos = 0;
            self.accum_ms = 0;
            self.last_timestamp_ms = Some(timestamp_ms);
            0
        } else {
            let dt_ms = timestamp_ms.saturating_sub(self.last_timestamp_ms.unwrap_or(timestamp_ms));
            self.last_timestamp_ms = Some(timestamp_ms);
            self.accum_ms = self
                .accum_ms
                .saturating_add(dt_ms.saturating_mul(scroll_speed as u32));
            let step_pixels = self.accum_ms / 1000;
            self.accum_ms %= 1000;

            let cycle_len = width.saturating_add(text_width);
            if cycle_len > 0 {
                self.scroll_pos = (self.scroll_pos + step_pixels) % cycle_len;
            }
            step_pixels
        };

        if self.has_rendered && !params_changed && advance == 0 {
            return StepResult::Unchanged;
        }

        self.last_parameters.copy_from_slice(parameters);
        self.has_rendered = true;

        let draw_x = if scroll_speed == 0 {
            0
        } else {
            (width as i32).saturating_sub(self.scroll_pos as i32)
        };
        let draw_y = (height as i32 - font.character_size.height as i32) / 2;

        let mut canvas = MatrixCanvas::new(target_fixture_idx, target_matrix, fixtures, pixels);

        let _ = canvas.clear(bg_colour);
        if !text.is_empty() {
            let _ = Text::with_baseline(text, Point::new(draw_x, draw_y), style, Baseline::Top)
                .draw(&mut canvas);
        }

        StepResult::Changed
    }
}
