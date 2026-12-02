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

const MAX_TEXT_BYTES: usize = 64;
const PARAMETER_LEN: usize = 8 + MAX_TEXT_BYTES;

const DEFAULT_SCROLL_SPEED: u8 = 10;
const DEFAULT_TEXT: &str = "Hello, BLED!";
const STATIC_POLL_INTERVAL_MS: u32 = 100;

buffer_enum! {
    enum FontChoice {
        0 => Font5x8 ("5x8", "Compact 5x8 pixel monospace font"),
    }
}

const PARAM_FONT: Field<FontChoice> = Field::at_byte(0)
    .with_name("Font")
    .with_description("Monospace font used to render the text");
const PARAM_SCROLL_SPEED: Field<u8> = Field::at_byte(1)
    .with_name("Scroll Speed")
    .with_description("Horizontal scroll speed in pixels per second (0 = static)");
const PARAM_TEXT_COLOUR: Field<RGB8> = Field::at_byte(2)
    .with_name("Text Colour")
    .with_description("Foreground RGB colour of the text");
const PARAM_BG_COLOUR: Field<RGB8> = Field::at_byte(5)
    .with_name("Background Colour")
    .with_description("Background RGB colour behind the text");
const PARAM_TEXT: Field<Utf8<MAX_TEXT_BYTES>> = Field::at_byte(8)
    .with_name("Text")
    .with_description("NUL-terminated UTF-8 text to display");

#[cfg(target_arch = "wasm32")]
wasm_effect!(
    ManifestDef::new("Matrix Text").parameters(&[
        PARAM_FONT.manifest(),
        PARAM_SCROLL_SPEED.manifest(),
        PARAM_TEXT_COLOUR.manifest(),
        PARAM_BG_COLOUR.manifest(),
        PARAM_TEXT.manifest(),
    ]),
    MatrixText,
    4096,
    0,
    PARAMETER_LEN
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

fn select_font(font: FontChoice) -> &'static MonoFont<'static> {
    match font {
        FontChoice::Font5x8 => &FONT_5X8,
    }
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
        let mut last_parameters = [0u8; PARAMETER_LEN];
        {
            let mut params = ctx.parameters_mut();
            params.fill(0);
            params
                .set(&PARAM_FONT, FontChoice::Font5x8)
                .map_err(|_| ())?;
            params
                .set(&PARAM_SCROLL_SPEED, DEFAULT_SCROLL_SPEED)
                .map_err(|_| ())?;
            params
                .set(&PARAM_TEXT_COLOUR, RGB8::new(255, 255, 255))
                .map_err(|_| ())?;
            params
                .set(&PARAM_BG_COLOUR, RGB8::new(0, 0, 0))
                .map_err(|_| ())?;
            params.set(&PARAM_TEXT, DEFAULT_TEXT).map_err(|_| ())?;
            last_parameters.copy_from_slice(params.as_bytes());
        }

        Ok(Self {
            last_parameters,
            has_rendered: false,
            scroll_pos: 0,
            accum_ms: 0,
            last_timestamp_ms: None,
        })
    }

    fn step_time(&self, ctx: &Context<'_>) -> u32 {
        let speed = ctx.parameters().get(&PARAM_SCROLL_SPEED).unwrap_or(0);
        if speed == 0 {
            STATIC_POLL_INTERVAL_MS
        } else {
            (1000 / speed as u32).max(1)
        }
    }

    fn step(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> StepResult {
        // Copy parameters locally so `ctx` can be split into `fixtures` and `frame_mut`.
        let mut parameters = [0u8; PARAMETER_LEN];
        parameters.copy_from_slice(ctx.parameters().as_bytes());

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

        let params = TypedBuffer::new(parameters);
        let last = TypedBuffer::new(&self.last_parameters);

        let params_changed = parameters != &self.last_parameters;
        let font_or_text_changed = params.get(&PARAM_FONT).ok() != last.get(&PARAM_FONT).ok()
            || params.get_utf8_lossy(&PARAM_TEXT).ok() != last.get_utf8_lossy(&PARAM_TEXT).ok();

        if font_or_text_changed {
            self.scroll_pos = 0;
            self.accum_ms = 0;
        }

        let font = select_font(params.get(&PARAM_FONT).unwrap_or(FontChoice::Font5x8));
        let scroll_speed = params.get(&PARAM_SCROLL_SPEED).unwrap_or(0);
        let text_rgb = params.get(&PARAM_TEXT_COLOUR).unwrap_or_default();
        let bg_rgb = params.get(&PARAM_BG_COLOUR).unwrap_or_default();
        let text_colour = Rgb888::new(text_rgb.r, text_rgb.g, text_rgb.b);
        let bg_colour = Rgb888::new(bg_rgb.r, bg_rgb.g, bg_rgb.b);
        let text = params.get_utf8_lossy(&PARAM_TEXT).unwrap_or_default();

        let style = MonoTextStyle::new(font, text_colour);
        let text_width = if text.is_empty() {
            0
        } else {
            Text::with_baseline(text.as_str(), Point::zero(), style, Baseline::Top)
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
            let _ = Text::with_baseline(
                text.as_str(),
                Point::new(draw_x, draw_y),
                style,
                Baseline::Top,
            )
            .draw(&mut canvas);
        }

        StepResult::Changed
    }
}
