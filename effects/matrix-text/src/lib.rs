#![no_std]

use bled_effect::guest::prelude::*;
use core::convert::Infallible;
use embedded_graphics::{
    Pixel,
    draw_target::DrawTarget,
    geometry::OriginDimensions,
    pixelcolor::{Rgb888, RgbColor},
};
use u8g2_fonts::{
    FontRenderer, fonts,
    types::{FontColor, VerticalPosition},
};

const MAX_TEXT_BYTES: usize = 64;

const DEFAULT_SCROLL_SPEED: u8 = 10;
const DEFAULT_SCROLL_STEP: u8 = 1;
const DEFAULT_TEXT: &str = "Hello, BLED!";
const STATIC_POLL_INTERVAL_MS: u32 = 100;

buffer_enum! {
    enum FontChoice {
        0 => HelvR08 ("Helvetica 8", "10px Helvetica regular (extended Latin)"),
        1 => HelvB08 ("Helvetica Bold 8", "10px Helvetica bold"),
        2 => NcenR08 ("New Century 8", "10px New Century Schoolbook regular"),
        3 => NcenB08 ("New Century Bold 8", "10px New Century Schoolbook bold"),
        4 => TimR08 ("Times 8", "10px Times New Roman regular"),
        5 => TimB08 ("Times Bold 8", "10px Times New Roman bold"),
        6 => TenFatGuys ("Ten Fat Guys", "10px bold pixel font"),
        7 => TenThinGuys ("Ten Thin Guys", "10px thin pixel font"),
        8 => HelvR10 ("Helvetica 10", "12px Helvetica regular"),
        9 => HelvB10 ("Helvetica Bold 10", "12px Helvetica bold"),
        10 => NcenR10 ("New Century 10", "12px New Century Schoolbook regular"),
        11 => NcenB10 ("New Century Bold 10", "12px New Century Schoolbook bold"),
        12 => TimR10 ("Times 10", "12px Times New Roman regular"),
        13 => TimB10 ("Times Bold 10", "12px Times New Roman bold"),
        14 => DigitalDisco ("Digital Disco", "12px bold display font"),
        15 => DigitalDiscoThin ("Digital Disco Thin", "12px thin display font"),
    }
}

const PARAM_FONT: Field<FontChoice> = Field::at_byte(0)
    .with_name("Font")
    .with_description("Font used to render the text");
const PARAM_SCROLL_SPEED: Field<u8> = Field::at_byte(1)
    .with_name("Scroll Speed")
    .with_description("Horizontal scroll speed in pixels per second (0 = static)");
const PARAM_SCROLL_STEP: Field<u8> = Field::at_byte(2)
    .with_name("Scroll Step")
    .with_description("Horizontal scroll step in pixels per render (0 = static)");
const PARAM_TEXT_COLOUR: Field<RGB8> = Field::at_byte(3)
    .with_name("Text Colour")
    .with_description("Foreground RGB colour of the text");
const PARAM_BG_COLOUR: Field<RGB8> = Field::at_byte(6)
    .with_name("Background Colour")
    .with_description("Background RGB colour behind the text");
const PARAM_TEXT: Field<Utf8<MAX_TEXT_BYTES>> = Field::at_byte(9)
    .with_name("Text")
    .with_description("NUL-terminated UTF-8 text to display");

const MANIFEST: ManifestDef<'static> = ManifestDef::new("Matrix Text").parameters(&[
    PARAM_FONT.manifest(),
    PARAM_SCROLL_SPEED.manifest(),
    PARAM_SCROLL_STEP.manifest(),
    PARAM_TEXT_COLOUR.manifest(),
    PARAM_BG_COLOUR.manifest(),
    PARAM_TEXT.manifest(),
]);

const PARAMETER_LEN: usize = MANIFEST.parameter_bytes();

#[cfg(target_arch = "wasm32")]
wasm_effect!(MANIFEST, MatrixText, 4096);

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

const FONTS: &[FontRenderer] = &[
    // 10px high proportional fonts (ID 0 = extended Latin default, IDs 1..=7 = ASCII)
    FontRenderer::new::<fonts::u8g2_font_helvR08_tf>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_helvB08_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_ncenR08_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_ncenB08_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_timR08_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_timB08_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_tenfatguys_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_tenthinguys_tr>().with_ignore_unknown_chars(true),
    // 12px high proportional fonts (IDs 8..=15 = ASCII)
    FontRenderer::new::<fonts::u8g2_font_helvR10_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_helvB10_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_ncenR10_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_ncenB10_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_timR10_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_timB10_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_DigitalDisco_tr>().with_ignore_unknown_chars(true),
    FontRenderer::new::<fonts::u8g2_font_DigitalDiscoThin_tr>().with_ignore_unknown_chars(true),
];

fn select_font(font: FontChoice) -> &'static FontRenderer {
    FONTS.get(font.to_u8() as usize).unwrap_or(&FONTS[0])
}

struct MatrixText {
    last_parameters: [u8; PARAMETER_LEN],
    has_rendered: bool,
    scroll_pos: u32,
    last_timestamp_ms: Option<u32>,
}

impl Effect for MatrixText {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        let mut last_parameters = [0u8; PARAMETER_LEN];
        {
            let mut params = ctx.parameters_mut();
            params.fill(0);
            params.set(&PARAM_FONT, FontChoice::HelvR08).unwrap();
            params
                .set(&PARAM_SCROLL_SPEED, DEFAULT_SCROLL_SPEED)
                .unwrap();
            params.set(&PARAM_SCROLL_STEP, DEFAULT_SCROLL_STEP).unwrap();
            params
                .set(&PARAM_TEXT_COLOUR, RGB8::new(255, 255, 255))
                .unwrap();
            params.set(&PARAM_BG_COLOUR, RGB8::new(0, 0, 0)).unwrap();
            params.set(&PARAM_TEXT, DEFAULT_TEXT).unwrap();
            last_parameters.copy_from_slice(params.as_bytes());
        }

        Ok(Self {
            last_parameters,
            has_rendered: false,
            scroll_pos: 0,
            last_timestamp_ms: None,
        })
    }

    fn next_frame_time(&self, ctx: &Context<'_>) -> u32 {
        let params = ctx.parameters();
        let speed = params.get(&PARAM_SCROLL_SPEED).unwrap();
        let step = params.get(&PARAM_SCROLL_STEP).unwrap();
        let interval = if speed == 0 || step == 0 {
            STATIC_POLL_INTERVAL_MS
        } else {
            let speed = speed as u32;
            let step = step as u32;
            ((step * 1000 + (speed / 2)) / speed).max(1)
        };
        self.last_timestamp_ms
            .map_or(0, |last| last.saturating_add(interval))
    }

    fn render(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> RenderResult {
        // Copy parameters locally so `ctx` can be split into `fixtures` and `frame_mut`.
        let mut parameters = [0u8; PARAMETER_LEN];
        parameters.copy_from_slice(ctx.parameters().as_bytes());

        let fixtures = ctx.fixtures();
        let pixels = ctx.frame_mut().pixels_mut();
        self.render_with(fixtures, pixels, &parameters, timestamp_ms)
    }
}

impl MatrixText {
    fn render_with(
        &mut self,
        fixtures: &Fixtures,
        pixels: &mut [RGB8],
        parameters: &[u8; PARAMETER_LEN],
        timestamp_ms: u32,
    ) -> RenderResult {
        let first_matrix = fixtures
            .as_slice()
            .iter()
            .enumerate()
            .find_map(|(idx, fixture)| match fixture.layout() {
                PixelLayout::Matrix2d(matrix) => Some((idx, *matrix)),
                _ => None,
            });

        let Some((target_fixture_idx, target_matrix)) = first_matrix else {
            self.last_timestamp_ms = Some(timestamp_ms);
            return RenderResult::Unchanged;
        };

        let width = *target_matrix.width();
        let height = *target_matrix.height();
        if width == 0 || height == 0 {
            self.last_timestamp_ms = Some(timestamp_ms);
            return RenderResult::Unchanged;
        }

        let params = TypedBuffer::new(parameters);
        let last = TypedBuffer::new(&self.last_parameters);

        let params_changed = parameters != &self.last_parameters;
        let font_or_text_changed = params.get(&PARAM_FONT).unwrap()
            != last.get(&PARAM_FONT).unwrap()
            || params.get_utf8_lossy(&PARAM_TEXT).unwrap()
                != last.get_utf8_lossy(&PARAM_TEXT).unwrap();

        if font_or_text_changed {
            self.scroll_pos = 0;
        }

        let font = select_font(params.get(&PARAM_FONT).unwrap());
        let scroll_speed = params.get(&PARAM_SCROLL_SPEED).unwrap();
        let scroll_step = params.get(&PARAM_SCROLL_STEP).unwrap();
        let text_rgb = params.get(&PARAM_TEXT_COLOUR).unwrap();
        let bg_rgb = params.get(&PARAM_BG_COLOUR).unwrap();
        let text_colour = Rgb888::new(text_rgb.r, text_rgb.g, text_rgb.b);
        let bg_colour = Rgb888::new(bg_rgb.r, bg_rgb.g, bg_rgb.b);
        let text = params.get_utf8_lossy(&PARAM_TEXT).unwrap();

        let text_width = if text.is_empty() {
            0
        } else {
            font.get_rendered_dimensions(text.as_str(), Point::zero(), VerticalPosition::Top)
                .ok()
                .and_then(|dims| dims.bounding_box)
                .map_or(0, |bbox| bbox.size.width)
        };

        self.last_timestamp_ms = Some(timestamp_ms);

        let is_static = scroll_speed == 0 || scroll_step == 0;
        let advance = if is_static || text_width == 0 {
            self.scroll_pos = 0;
            0
        } else if !self.has_rendered || font_or_text_changed {
            0
        } else {
            let step_pixels = scroll_step as u32;
            let cycle_len = width.saturating_add(text_width);
            if cycle_len > 0 {
                self.scroll_pos = (self.scroll_pos + step_pixels) % cycle_len;
            }
            step_pixels
        };

        if self.has_rendered && !params_changed && advance == 0 {
            return RenderResult::Unchanged;
        }

        self.last_parameters.copy_from_slice(parameters);
        self.has_rendered = true;

        let draw_x = if is_static {
            0
        } else {
            (width as i32).saturating_sub(self.scroll_pos as i32)
        };
        let font_height = font
            .get_font_bounding_box(VerticalPosition::Top)
            .size
            .height as i32;
        let draw_y = (height as i32 - font_height) / 2;

        let mut canvas = MatrixCanvas::new(target_fixture_idx, target_matrix, fixtures, pixels);

        let _ = canvas.clear(bg_colour);
        if !text.is_empty() {
            let _ = font.render(
                text.as_str(),
                Point::new(draw_x, draw_y),
                VerticalPosition::Top,
                FontColor::Transparent(text_colour),
                &mut canvas,
            );
        }

        RenderResult::Changed
    }
}
