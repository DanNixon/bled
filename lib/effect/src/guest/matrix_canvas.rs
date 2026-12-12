use bled_core::{
    RGB8,
    config::{Fixtures, Matrix2d, Point, Size},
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
    fixture_idx: usize,
    matrix: Matrix2d,
    fixtures: &'a Fixtures,
    pixels: &'a mut [RGB8],
}

impl<'a> MatrixCanvas<'a> {
    /// Create a new canvas targeting the given matrix fixture.
    pub fn new(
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

    /// Set the colour of the pixel at `point`, ignoring out-of-bounds coordinates.
    pub fn set_pixel(&mut self, point: Point, color: Rgb888) {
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
}
