#![no_std]
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use bled_effect::guest::prelude::*;
use embedded_graphics::{draw_target::DrawTarget, pixelcolor::Rgb888};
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
    /// Cached pixel width of the rendered text, valid whenever `has_rendered`
    /// is `true` and the font/text parameters match `last_parameters`.
    /// Avoids re-measuring the text with the font engine on every render.
    cached_text_width: u32,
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
            cached_text_width: 0,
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
        let text = params.get_utf8_lossy(&PARAM_TEXT).unwrap();
        let font_or_text_changed = params.get(&PARAM_FONT).unwrap()
            != last.get(&PARAM_FONT).unwrap()
            || text != last.get_utf8_lossy(&PARAM_TEXT).unwrap();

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

        let needs_metrics_refresh = !self.has_rendered || font_or_text_changed;
        let text_width = if needs_metrics_refresh {
            let width = if text.is_empty() {
                0
            } else {
                font.get_rendered_dimensions(text.as_str(), Point::zero(), VerticalPosition::Top)
                    .ok()
                    .and_then(|dims| dims.bounding_box)
                    .map_or(0, |bbox| bbox.size.width)
            };
            self.cached_text_width = width;
            width
        } else {
            self.cached_text_width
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

#[cfg(test)]
mod tests {
    use super::*;
    use core::fmt::Write;

    const WIDTH: u32 = 48;
    const HEIGHT: u32 = 16;
    const PIXEL_COUNT: usize = (WIDTH * HEIGHT) as usize;

    const WHITE: RGB8 = RGB8::new(255, 255, 255);
    const RED: RGB8 = RGB8::new(255, 0, 0);
    const BLACK: RGB8 = RGB8::new(0, 0, 0);

    struct SliceWriter<'a> {
        buf: &'a mut [u8],
        pos: usize,
    }

    impl core::fmt::Write for SliceWriter<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let bytes = s.as_bytes();
            self.buf[self.pos..self.pos + bytes.len()].copy_from_slice(bytes);
            self.pos += bytes.len();
            Ok(())
        }
    }

    fn matrix_fixtures() -> Fixtures {
        let mut buf = [0u8; 512];
        let pos = {
            let mut writer = SliceWriter {
                buf: &mut buf,
                pos: 0,
            };
            write!(
                writer,
                r#"[{{"name":"matrix","layout":{{"matrix2d":{{"width":{WIDTH},"height":{HEIGHT},"origin":"TopLeft","layout":"RowMajor","wiring_order":"Linear"}}}},"spans":[{{"name":"panel","channel":0,"start":0,"length":{PIXEL_COUNT}}}]}}]"#
            )
            .unwrap();
            writer.pos
        };
        bled_effect::bled_core::io::decode_json(&buf[..pos]).unwrap()
    }

    fn params_with(text: &str, speed: u8, step: u8, text_colour: RGB8) -> [u8; PARAMETER_LEN] {
        let mut raw = [0u8; PARAMETER_LEN];
        let mut params = TypedBufferMut::new(&mut raw);
        params.set(&PARAM_FONT, FontChoice::HelvR08).unwrap();
        params.set(&PARAM_SCROLL_SPEED, speed).unwrap();
        params.set(&PARAM_SCROLL_STEP, step).unwrap();
        params.set(&PARAM_TEXT_COLOUR, text_colour).unwrap();
        params.set(&PARAM_BG_COLOUR, BLACK).unwrap();
        params.set(&PARAM_TEXT, text).unwrap();
        raw
    }

    fn make_effect(params: &[u8; PARAMETER_LEN]) -> MatrixText {
        MatrixText {
            last_parameters: *params,
            has_rendered: false,
            scroll_pos: 0,
            last_timestamp_ms: None,
            cached_text_width: 0,
        }
    }

    #[test]
    fn static_text_is_painted_once_and_then_left_unchanged() {
        let fixtures = matrix_fixtures();
        let params = params_with("Hi", 0, 1, WHITE);
        let mut effect = make_effect(&params);
        let mut pixels = [BLACK; PIXEL_COUNT];

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0),
            RenderResult::Changed
        );
        assert!(pixels.contains(&WHITE));
        assert!(pixels.contains(&BLACK));

        // Nothing changed: a static frame is not redrawn.
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 100),
            RenderResult::Unchanged
        );
    }

    #[test]
    fn a_parameter_change_forces_a_repaint() {
        let fixtures = matrix_fixtures();
        let params = params_with("Hi", 0, 1, WHITE);
        let mut effect = make_effect(&params);
        let mut pixels = [BLACK; PIXEL_COUNT];

        effect.render_with(&fixtures, &mut pixels, &params, 0);

        let recoloured = params_with("Hi", 0, 1, RED);
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &recoloured, 100),
            RenderResult::Changed
        );
        // The whole frame is repainted, so no stale white pixels remain.
        assert!(pixels.contains(&RED));
        assert!(!pixels.contains(&WHITE));
    }

    #[test]
    fn empty_text_fills_only_the_background() {
        let fixtures = matrix_fixtures();
        let params = params_with("", 10, 1, WHITE);
        let mut effect = make_effect(&params);
        let mut pixels = [WHITE; PIXEL_COUNT];

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0),
            RenderResult::Changed
        );
        assert!(pixels.iter().all(|&pixel| pixel == BLACK));
        assert_eq!(effect.cached_text_width, 0);
    }

    #[test]
    fn scrolling_advances_by_the_step_each_frame() {
        let fixtures = matrix_fixtures();
        let params = params_with("Hello, BLED!", 10, 2, WHITE);
        let mut effect = make_effect(&params);
        let mut pixels = [BLACK; PIXEL_COUNT];

        // The first frame anchors the text off-screen and does not advance.
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0),
            RenderResult::Changed
        );
        assert_eq!(effect.scroll_pos, 0);

        // Every later frame advances the scroll position by the step,
        // and scrolling frames are always redrawn.
        for frame in 1..=5 {
            assert_eq!(
                effect.render_with(&fixtures, &mut pixels, &params, frame * 100),
                RenderResult::Changed
            );
            assert_eq!(effect.scroll_pos, 2 * frame);
        }
    }

    #[test]
    fn scrolled_text_becomes_visible_as_it_enters_the_matrix() {
        let fixtures = matrix_fixtures();
        let params = params_with("Hello, BLED!", 10, 1, WHITE);
        let mut effect = make_effect(&params);
        let mut pixels = [BLACK; PIXEL_COUNT];

        effect.render_with(&fixtures, &mut pixels, &params, 0);

        // The text is drawn at `width - scroll_pos`, so it is fully on the
        // matrix once the scroll position has covered the matrix width.
        let mut visible = false;
        for frame in 1..=(WIDTH + 1) {
            effect.render_with(&fixtures, &mut pixels, &params, frame * 100);
            if pixels.contains(&WHITE) {
                visible = true;
                break;
            }
        }
        assert!(visible, "scrolled text should enter the matrix");
    }

    #[test]
    fn a_zero_scroll_step_makes_scrolling_text_static() {
        let fixtures = matrix_fixtures();
        let params = params_with("Hi", 10, 0, WHITE);
        let mut effect = make_effect(&params);
        let mut pixels = [BLACK; PIXEL_COUNT];

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0),
            RenderResult::Changed
        );
        // With no step the text never moves, so repeated frames are unchanged.
        assert_eq!(effect.scroll_pos, 0);
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 100),
            RenderResult::Unchanged
        );
    }

    #[test]
    fn changing_text_or_font_resets_scroll_and_wraps_at_cycle_end() {
        let fixtures = matrix_fixtures();
        let params = params_with("Hello, BLED!", 10, 4, WHITE);
        let mut effect = make_effect(&params);
        let mut pixels = [BLACK; PIXEL_COUNT];

        effect.render_with(&fixtures, &mut pixels, &params, 0);
        effect.render_with(&fixtures, &mut pixels, &params, 100);
        assert_eq!(effect.scroll_pos, 4);
        let initial_width = effect.cached_text_width;
        assert!(initial_width > 0);

        // Changing the text resets scroll_pos to 0 and recomputes cached_text_width.
        let shorter = params_with("!", 10, 1, WHITE);
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &shorter, 200),
            RenderResult::Changed
        );
        assert_eq!(effect.scroll_pos, 0);
        assert!(effect.cached_text_width < initial_width);

        // Advancing exactly `WIDTH + cached_text_width` steps wraps scroll_pos back to 0.
        let cycle_len = WIDTH + effect.cached_text_width;
        for step in 1..=cycle_len {
            effect.render_with(&fixtures, &mut pixels, &shorter, 200 + step * 10);
        }
        assert_eq!(effect.scroll_pos, 0);
    }

    #[test]
    fn new_sets_defaults_and_next_frame_time_computes_scroll_interval() {
        let fixtures = matrix_fixtures();
        let mut frame = [0u8; PIXEL_COUNT * 3];
        let mut command = [];
        let mut params = [0u8; PARAMETER_LEN];

        let mut ctx = Context::new(&fixtures, &mut frame, &mut command, &mut params);
        let mut effect = MatrixText::new(&mut ctx).unwrap();
        assert_eq!(
            ctx.parameters().get_utf8_lossy(&PARAM_TEXT).unwrap(),
            DEFAULT_TEXT
        );
        assert_eq!(effect.next_frame_time(&ctx), 0);

        // Default speed = 10 px/s, step = 1 px -> 100 ms interval.
        assert_eq!(effect.render(&mut ctx, 50), RenderResult::Changed);
        assert_eq!(effect.next_frame_time(&ctx), 150);

        // Speed = 3 px/s, step = 1 px -> rounded to ((1000 + 1) / 3) = 333 ms.
        ctx.parameters_mut().set(&PARAM_SCROLL_SPEED, 3).unwrap();
        assert_eq!(effect.next_frame_time(&ctx), 50 + 333);

        // Static text falls back to STATIC_POLL_INTERVAL_MS.
        ctx.parameters_mut().set(&PARAM_SCROLL_SPEED, 0).unwrap();
        assert_eq!(effect.next_frame_time(&ctx), 50 + STATIC_POLL_INTERVAL_MS);
    }
}
