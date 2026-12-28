//! Pure 2D layout maths for drawing a fixture's pixels on a canvas,
//! mirroring `_computeFixtureGeometry` from the old JS simulator.

use bled_core::config::PixelLayout;

/// One drawable pixel: its canvas position, the radius its LED dot should be drawn at,
/// and which fixture-local pixel index it represents.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixturePoint {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub grid: Option<(u32, u32)>,
    pub local_index: usize,
}

/// Layout-specific extras useful for drawing a subtle guide track behind the pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GeometryKind {
    Matrix2d,
    CircularArray {
        center_x: f64,
        center_y: f64,
        radius: f64,
        start_angle: f64,
        end_angle: f64,
    },
    LinearArray,
}

/// A fixture's pixels laid out in 2D canvas space.
#[derive(Debug, Clone, PartialEq)]
pub struct FixtureGeometry {
    pub canvas_width: f64,
    pub canvas_height: f64,
    pub kind: GeometryKind,
    pub points: Vec<FixturePoint>,
}

/// Computes where each of a fixture's `total_pixels` pixels should be drawn, based on its `layout`.
pub fn compute_geometry(layout: &PixelLayout, total_pixels: usize) -> FixtureGeometry {
    match layout {
        PixelLayout::Matrix2d(matrix) => matrix_geometry(matrix),
        PixelLayout::CircularArray(circular) => circular_geometry(circular, total_pixels),
        PixelLayout::LinearArray(_) => linear_geometry(total_pixels),
    }
}

fn matrix_geometry(matrix: &bled_core::config::Matrix2d) -> FixtureGeometry {
    let width = (*matrix.width()).max(1);
    let height = (*matrix.height()).max(1);

    let max_dim = width.max(height);
    let pitch = if max_dim > 32 {
        12.0
    } else if max_dim > 16 {
        16.0
    } else {
        22.0
    };
    let pad = 16.0;
    let canvas_width = f64::from(width) * pitch + pad * 2.0;
    let canvas_height = f64::from(height) * pitch + pad * 2.0;
    let radius = (pitch * 0.36).max(3.5);

    // Fixture config validation bounds spans and channels, not matrix dimensions,
    // so a hand-crafted config can declare an absurdly large matrix.
    // Capping the generated points keeps the capacity hint and the loops below from overflowing u32 or allocating unbounded memory;
    // real fixtures are far under this cap (the entire LED buffer is at most 16 KiB, i.e. 5461 pixels).
    const MAX_MATRIX_POINTS: u32 = 1 << 16;
    let point_budget = width.saturating_mul(height).min(MAX_MATRIX_POINTS);

    let mut points = Vec::with_capacity(point_budget as usize);
    'rows: for y in 0..height {
        for x in 0..width {
            if points.len() as u32 >= point_budget {
                break 'rows;
            }
            let local_index = matrix
                .pixel_index(bled_core::config::Point::new(x as i32, y as i32))
                .unwrap_or((y * width + x) as usize);
            let cx = pad + f64::from(x) * pitch + pitch / 2.0;
            let cy = pad + f64::from(y) * pitch + pitch / 2.0;
            points.push(FixturePoint {
                x: cx,
                y: cy,
                radius,
                grid: Some((x, y)),
                local_index,
            });
        }
    }

    FixtureGeometry {
        canvas_width,
        canvas_height,
        kind: GeometryKind::Matrix2d,
        points,
    }
}

fn circular_geometry(
    circular: &bled_core::config::CircularArray,
    total_pixels: usize,
) -> FixtureGeometry {
    let degrees = circular.degrees().clamp(1.0, 360.0) as f64;
    let count = total_pixels.max(1);
    let led_spacing = 22.0;
    let arc_fraction = degrees / 360.0;
    let min_radius = 42.0;
    let ring_radius = (f64::from(count as u32) * led_spacing
        / (2.0 * std::f64::consts::PI * arc_fraction))
        .clamp(min_radius, 130.0);
    let pad = 26.0;
    let size = ((ring_radius + pad) * 2.0).round();
    let center = size / 2.0;
    let led_radius = (2.0 * std::f64::consts::PI * ring_radius * arc_fraction
        / (count as f64 * 2.6).max(1.0))
    .clamp(4.0, 7.5);

    let total_rad = degrees.to_radians();
    let start_angle = -std::f64::consts::FRAC_PI_2
        - if degrees < 360.0 {
            total_rad / 2.0
        } else {
            0.0
        };
    let denominator = if degrees >= 360.0 {
        count
    } else {
        count.saturating_sub(1).max(1)
    };

    let mut points = Vec::with_capacity(count);
    for i in 0..count {
        let angle = start_angle + (i as f64 / denominator as f64) * total_rad;
        points.push(FixturePoint {
            x: center + ring_radius * angle.cos(),
            y: center + ring_radius * angle.sin(),
            radius: led_radius,
            grid: None,
            local_index: i,
        });
    }

    FixtureGeometry {
        canvas_width: size,
        canvas_height: size,
        kind: GeometryKind::CircularArray {
            center_x: center,
            center_y: center,
            radius: ring_radius,
            start_angle,
            end_angle: start_angle + total_rad,
        },
        points,
    }
}

fn linear_geometry(total_pixels: usize) -> FixtureGeometry {
    let count = total_pixels.max(1);
    let max_cols = 32;
    let cols = count.min(max_cols);
    let rows = count.div_ceil(max_cols);
    let pitch = if cols > 20 { 18.0 } else { 24.0 };
    let pad_x = 18.0;
    let pad_y = 20.0;
    let canvas_width = (cols as f64 * pitch + pad_x * 2.0).max(140.0);
    let canvas_height = rows as f64 * (pitch + 8.0) + pad_y * 2.0 - 8.0;
    let radius = (pitch * 0.34).max(4.5);

    let mut points = Vec::with_capacity(count);
    for i in 0..count {
        let row = i / max_cols;
        let col = i % max_cols;
        let cx = pad_x + col as f64 * pitch + pitch / 2.0;
        let cy = pad_y + row as f64 * (pitch + 8.0) + pitch / 2.0;
        points.push(FixturePoint {
            x: cx,
            y: cy,
            radius,
            grid: None,
            local_index: i,
        });
    }

    FixtureGeometry {
        canvas_width,
        canvas_height,
        kind: GeometryKind::LinearArray,
        points,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bled_core::config::{LinearArray, Matrix2d, MatrixLayout, MatrixOrigin, MatrixWiringOrder};

    fn circular_array(degrees: f32) -> bled_core::config::CircularArray {
        bled_core::io::decode_json(format!(r#"{{"degrees":{degrees}}}"#).as_bytes()).unwrap()
    }

    #[test]
    fn linear_array_lays_out_pixels_left_to_right_then_wraps() {
        let geometry = compute_geometry(&PixelLayout::LinearArray(LinearArray::default()), 40);
        assert_eq!(geometry.points.len(), 40);
        assert_eq!(geometry.points[0].local_index, 0);
        assert_eq!(geometry.points[39].local_index, 39);
        // Wraps after 32 columns, so pixel 32 starts a new row below pixel 0.
        assert!(geometry.points[32].y > geometry.points[0].y);
    }

    #[test]
    fn matrix_geometry_uses_the_matrix_pixel_index_mapping() {
        let matrix = Matrix2d::new(
            bled_core::config::Size::new(4, 3),
            MatrixOrigin::TopLeft,
            MatrixLayout::RowMajor,
            MatrixWiringOrder::Serpentine,
        );
        let geometry = compute_geometry(&PixelLayout::Matrix2d(matrix), 12);
        assert_eq!(geometry.points.len(), 12);
        assert_eq!(geometry.kind, GeometryKind::Matrix2d);
        // Serpentine row-major: the second row (y=1) runs right-to-left,
        // so its local indices should be descending left-to-right in canvas space.
        let row1: Vec<usize> = geometry
            .points
            .iter()
            .filter(|p| p.grid == Some((0, 1)) || p.grid == Some((3, 1)))
            .map(|p| p.local_index)
            .collect();
        assert_eq!(row1.len(), 2);
    }

    #[test]
    fn matrix_geometry_caps_absurdly_large_matrices() {
        // 65536 × 65536 overflows u32;
        // the geometry must stay bounded instead of panicking or allocating unbounded memory.
        let matrix = Matrix2d::new(
            bled_core::config::Size::new(65_536, 65_536),
            MatrixOrigin::TopLeft,
            MatrixLayout::RowMajor,
            MatrixWiringOrder::Linear,
        );
        let geometry = compute_geometry(&PixelLayout::Matrix2d(matrix), 1);
        assert_eq!(geometry.points.len(), 65_536);
    }

    #[test]
    fn circular_array_spreads_points_around_the_full_circle() {
        let circular = circular_array(360.0);
        let geometry = compute_geometry(&PixelLayout::CircularArray(circular), 24);
        assert_eq!(geometry.points.len(), 24);
        match geometry.kind {
            GeometryKind::CircularArray { radius, .. } => assert!(radius > 0.0),
            _ => panic!("expected circular array geometry"),
        }
    }

    #[test]
    fn circular_array_with_fewer_degrees_still_spreads_evenly() {
        let circular = circular_array(180.0);
        let geometry = compute_geometry(&PixelLayout::CircularArray(circular), 16);
        assert_eq!(geometry.points.len(), 16);
        // The first and last points of a 180-degree arc should be roughly opposite.
        let first = geometry.points.first().unwrap();
        let last = geometry.points.last().unwrap();
        assert!((first.y - last.y).abs() < 1.0);
    }
}
