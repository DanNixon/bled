use bled_core::{
    RGB8,
    config::{Fixtures, MAX_SPAN_PER_FIXTURE_COUNT, Matrix2d, Point, Size},
};
use core::convert::Infallible;
use embedded_graphics::{
    Pixel,
    draw_target::DrawTarget,
    geometry::OriginDimensions,
    pixelcolor::{Rgb888, RgbColor},
};

/// An [`embedded_graphics::draw_target::DrawTarget`] that renders onto a [`Matrix2d`] fixture in an effect frame buffer.
pub struct MatrixCanvas<'a> {
    matrix: Matrix2d,
    /// `(span_length, global_start)` for each of the target fixture's spans,
    /// in span order. Precomputed once in [`Self::new`] so that [`Self::set_pixel`]
    /// does not need to re-walk every fixture and span on the device for
    /// every pixel drawn.
    pixel_map: [(usize, usize); MAX_SPAN_PER_FIXTURE_COUNT],
    pixel_map_len: usize,
    pixels: &'a mut [RGB8],
}

impl<'a> MatrixCanvas<'a> {
    /// Create a new canvas targeting the given matrix fixture.
    pub fn new(
        fixture_idx: usize,
        matrix: Matrix2d,
        fixtures: &Fixtures,
        pixels: &'a mut [RGB8],
    ) -> Self {
        let mut pixel_map = [(0usize, 0usize); MAX_SPAN_PER_FIXTURE_COUNT];
        let mut pixel_map_len = 0;

        if let Some(fixture) = fixtures.as_slice().get(fixture_idx) {
            for span in fixture.spans() {
                let (Some(slot), Some(range)) = (
                    pixel_map.get_mut(pixel_map_len),
                    fixtures.span_pixel_range::<4>(span),
                ) else {
                    break;
                };
                *slot = (*span.length() as usize, range.start as usize);
                pixel_map_len += 1;
            }
        }

        Self {
            matrix,
            pixel_map,
            pixel_map_len,
            pixels,
        }
    }

    /// Set the colour of the pixel at `point`, ignoring out-of-bounds coordinates.
    pub fn set_pixel(&mut self, point: Point, color: Rgb888) {
        if let Some(slot) = self.pixel_slot(point) {
            *slot = RGB8::new(color.r(), color.g(), color.b());
        }
    }

    /// Additively blend `add` into the pixel at `point`, saturating each channel,
    /// ignoring out-of-bounds coordinates.
    pub fn blend_pixel(&mut self, point: Point, add: RGB8) {
        if let Some(slot) = self.pixel_slot(point) {
            *slot = RGB8::new(
                slot.r.saturating_add(add.r),
                slot.g.saturating_add(add.g),
                slot.b.saturating_add(add.b),
            );
        }
    }

    /// Resolves `point` to its mutable frame-buffer slot, or `None` when the
    /// coordinate is outside the matrix or its pixels are not mapped into the frame.
    fn pixel_slot(&mut self, point: Point) -> Option<&mut RGB8> {
        let local_idx = self.matrix.pixel_index(point)?;
        let global_idx = self.global_pixel_index(local_idx)?;
        self.pixels.get_mut(global_idx)
    }

    /// Resolves a pixel index local to the fixture into the frame's global pixel buffer index.
    fn global_pixel_index(&self, local_idx: usize) -> Option<usize> {
        let mut remaining = local_idx;
        for &(len, global_start) in &self.pixel_map[..self.pixel_map_len] {
            if remaining < len {
                return Some(global_start + remaining);
            }
            remaining -= len;
        }
        None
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
        let rgb = RGB8::new(color.r(), color.g(), color.b());
        let Some(total) =
            (*self.matrix.width() as usize).checked_mul(*self.matrix.height() as usize)
        else {
            return Ok(());
        };
        // Walk local pixel indices directly: unlike `set_pixel`, clearing does not need
        // to map coordinates through the matrix layout, only local index to frame offset.
        for local_idx in 0..total {
            if let Some(global_idx) = self.global_pixel_index(local_idx)
                && let Some(slot) = self.pixels.get_mut(global_idx)
            {
                *slot = rgb;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bled_core::config::PixelLayout;

    fn fixtures_with_matrix() -> (Fixtures, Matrix2d) {
        let fixtures: Fixtures = bled_core::io::decode_json(
            br#"[
                {
                    "name": "strip",
                    "layout": {"linear_array": {}},
                    "spans": [
                        {"name": "lead", "channel": 0, "start": 0, "length": 2}
                    ]
                },
                {
                    "name": "matrix",
                    "layout": {
                        "matrix2d": {
                            "width": 2,
                            "height": 2,
                            "origin": "TopLeft",
                            "layout": "RowMajor",
                            "wiring_order": "Linear"
                        }
                    },
                    "spans": [
                        {"name": "panel", "channel": 0, "start": 2, "length": 4}
                    ]
                }
            ]"#,
        )
        .unwrap();

        let PixelLayout::Matrix2d(matrix) = *fixtures.as_slice()[1].layout() else {
            panic!("expected matrix2d layout");
        };

        (fixtures, matrix)
    }

    #[test]
    fn draws_and_clips_pixels() {
        let (fixtures, matrix) = fixtures_with_matrix();
        let mut pixels = [RGB8::new(0, 0, 0); 6];
        let mut canvas = MatrixCanvas::new(1, matrix, &fixtures, &mut pixels);

        assert_eq!(canvas.size(), Size::new(2, 2));

        canvas
            .draw_iter([
                Pixel(Point::new(0, 0), Rgb888::new(10, 20, 30)),
                Pixel(Point::new(1, 1), Rgb888::new(40, 50, 60)),
                Pixel(Point::new(-1, 0), Rgb888::new(255, 0, 0)),
                Pixel(Point::new(2, 0), Rgb888::new(255, 0, 0)),
            ])
            .unwrap();

        assert_eq!(
            pixels,
            [
                RGB8::new(0, 0, 0),
                RGB8::new(0, 0, 0),
                RGB8::new(10, 20, 30),
                RGB8::new(0, 0, 0),
                RGB8::new(0, 0, 0),
                RGB8::new(40, 50, 60),
            ]
        );
    }

    #[test]
    fn clears_only_target_matrix_fixture() {
        let (fixtures, matrix) = fixtures_with_matrix();
        let mut pixels = [RGB8::new(1, 1, 1); 6];
        let mut canvas = MatrixCanvas::new(1, matrix, &fixtures, &mut pixels);

        canvas.clear(Rgb888::new(7, 8, 9)).unwrap();

        assert_eq!(
            pixels,
            [
                RGB8::new(1, 1, 1),
                RGB8::new(1, 1, 1),
                RGB8::new(7, 8, 9),
                RGB8::new(7, 8, 9),
                RGB8::new(7, 8, 9),
                RGB8::new(7, 8, 9),
            ]
        );
    }

    #[test]
    fn blends_pixels_additively_with_saturation_and_clipping() {
        let (fixtures, matrix) = fixtures_with_matrix();
        let mut pixels = [RGB8::new(0, 0, 0); 6];
        let mut canvas = MatrixCanvas::new(1, matrix, &fixtures, &mut pixels);

        // Fixture 1's panel starts at pixel 2 and is 2x2.
        canvas.blend_pixel(Point::new(0, 0), RGB8::new(100, 200, 250));
        canvas.blend_pixel(Point::new(0, 0), RGB8::new(100, 100, 100));
        canvas.blend_pixel(Point::new(1, 1), RGB8::new(200, 0, 0));
        // Out-of-bounds coordinates are ignored.
        canvas.blend_pixel(Point::new(-1, 0), RGB8::new(255, 255, 255));
        canvas.blend_pixel(Point::new(2, 0), RGB8::new(255, 255, 255));

        assert_eq!(
            pixels,
            [
                RGB8::new(0, 0, 0),
                RGB8::new(0, 0, 0),
                RGB8::new(200, 255, 255),
                RGB8::new(0, 0, 0),
                RGB8::new(0, 0, 0),
                RGB8::new(200, 0, 0),
            ]
        );
    }
}
