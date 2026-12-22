#![no_std]

use bled_effect::guest::prelude::*;
use rand::{Rng, SeedableRng, rngs::SmallRng};

const MAX_PULSES: usize = 32;
const FP_SCALE: u32 = 1000;

const DEFAULT_FRAME_INTERVAL_MS: u16 = 50;
const DEFAULT_SPAWN_INTERVAL_MS: u16 = 500;
const DEFAULT_TRAIL_LENGTH: u8 = 8;
const DEFAULT_SPEED: u8 = 15;
const DEFAULT_BRIGHTNESS: u8 = 255;

const DEFAULT_BG_COLOUR: RGB8 = RGB8::new(0x00, 0x00, 0x00);
const DEFAULT_COLOUR_1: RGB8 = RGB8::new(0xFF, 0x00, 0x00); // Nexus Red
const DEFAULT_COLOUR_2: RGB8 = RGB8::new(0x00, 0xCC, 0x00); // Nexus Green
const DEFAULT_COLOUR_3: RGB8 = RGB8::new(0x00, 0x66, 0xE6); // Nexus Blue
const DEFAULT_COLOUR_4: RGB8 = RGB8::new(0xFF, 0xCC, 0x00); // Nexus Yellow

const PARAM_FRAME_INTERVAL: Field<u16> = Field::at_byte(0)
    .with_name("Frame Interval")
    .with_description("Time between animation frames in milliseconds");
const PARAM_SPAWN_INTERVAL: Field<u16> = Field::at_byte(2)
    .with_name("Spawn Interval")
    .with_description("Approximate time between pulse spawns in milliseconds");
const PARAM_TRAIL_LENGTH: Field<u8> = Field::at_byte(4)
    .with_name("Trail Length")
    .with_description("Length of each pulse trail in pixels");
const PARAM_SPEED: Field<u8> = Field::at_byte(5)
    .with_name("Speed")
    .with_description("Base pulse speed in pixels per second");
const PARAM_BRIGHTNESS: Field<u8> = Field::at_byte(6)
    .with_name("Brightness")
    .with_description("Maximum pulse brightness (0-255)");
const PARAM_BG_COLOUR: Field<RGB8> = Field::at_byte(7)
    .with_name("Background Colour")
    .with_description("Background RGB colour");
const PARAM_COLOUR_1: Field<RGB8> = Field::at_byte(10)
    .with_name("Colour 1")
    .with_description("First pulse RGB colour");
const PARAM_COLOUR_2: Field<RGB8> = Field::at_byte(13)
    .with_name("Colour 2")
    .with_description("Second pulse RGB colour");
const PARAM_COLOUR_3: Field<RGB8> = Field::at_byte(16)
    .with_name("Colour 3")
    .with_description("Third pulse RGB colour");
const PARAM_COLOUR_4: Field<RGB8> = Field::at_byte(19)
    .with_name("Colour 4")
    .with_description("Fourth pulse RGB colour");

const MANIFEST: ManifestDef<'static> = ManifestDef::new("Nexus").parameters(&[
    PARAM_FRAME_INTERVAL.manifest(),
    PARAM_SPAWN_INTERVAL.manifest(),
    PARAM_TRAIL_LENGTH.manifest(),
    PARAM_SPEED.manifest(),
    PARAM_BRIGHTNESS.manifest(),
    PARAM_BG_COLOUR.manifest(),
    PARAM_COLOUR_1.manifest(),
    PARAM_COLOUR_2.manifest(),
    PARAM_COLOUR_3.manifest(),
    PARAM_COLOUR_4.manifest(),
]);

const PARAMETER_LEN: usize = MANIFEST.parameter_bytes();

#[cfg(target_arch = "wasm32")]
wasm_effect!(MANIFEST, MatrixNexus, 4096);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Direction {
    Right,
    Left,
    Down,
    Up,
}

impl Direction {
    const fn delta(self) -> (i32, i32) {
        match self {
            Self::Right => (1, 0),
            Self::Left => (-1, 0),
            Self::Down => (0, 1),
            Self::Up => (0, -1),
        }
    }
}

#[derive(Clone, Copy)]
struct Pulse {
    active: bool,
    origin_x: i32,
    origin_y: i32,
    direction: Direction,
    colour_idx: u8,
    speed_pct: u8,
    distance_fp: u32,
}

impl Pulse {
    const fn inactive() -> Self {
        Self {
            active: false,
            origin_x: 0,
            origin_y: 0,
            direction: Direction::Right,
            colour_idx: 0,
            speed_pct: 100,
            distance_fp: 0,
        }
    }

    fn head_steps(&self) -> i32 {
        (self.distance_fp / FP_SCALE) as i32
    }

    fn is_offscreen(&self, width: u32, height: u32, trail_len: u8) -> bool {
        let tail_steps = self.head_steps() - (trail_len as i32);
        let (dx, dy) = self.direction.delta();
        let tail_x = self.origin_x + dx * tail_steps;
        let tail_y = self.origin_y + dy * tail_steps;

        match self.direction {
            Direction::Right => tail_x >= width as i32,
            Direction::Left => tail_x < 0,
            Direction::Down => tail_y >= height as i32,
            Direction::Up => tail_y < 0,
        }
    }
}

fn jitter_spawn_delay(rng: &mut SmallRng, spawn_interval_ms: u16) -> u32 {
    let base = (spawn_interval_ms as u32).max(1);
    let min_delay = (base / 2).max(1);
    let max_delay = base.saturating_add(base / 2).max(min_delay);
    rng.random_range(min_delay..=max_delay)
}

fn scale_colour(colour: RGB8, brightness: u8, intensity: u8) -> RGB8 {
    let scale = (brightness as u32) * (intensity as u32);
    let div = 255 * 255;
    RGB8::new(
        (((colour.r as u32) * scale + (div / 2)) / div) as u8,
        (((colour.g as u32) * scale + (div / 2)) / div) as u8,
        (((colour.b as u32) * scale + (div / 2)) / div) as u8,
    )
}

fn add_pixel(
    target_fixture_idx: usize,
    target_matrix: &Matrix2d,
    fixtures: &Fixtures,
    pixels: &mut [RGB8],
    x: i32,
    y: i32,
    add: RGB8,
) -> Result<(), ()> {
    if add.r == 0 && add.g == 0 && add.b == 0 {
        return Ok(());
    }
    if x < 0 || y < 0 || x >= *target_matrix.width() as i32 || y >= *target_matrix.height() as i32 {
        return Ok(());
    }
    let local_idx = target_matrix.pixel_index(Point::new(x, y)).ok_or(())?;
    let global_idx = fixtures
        .fixture_pixel_index::<4>(target_fixture_idx, local_idx)
        .ok_or(())?;
    let slot = pixels.get_mut(global_idx).ok_or(())?;
    *slot = RGB8::new(
        slot.r.saturating_add(add.r),
        slot.g.saturating_add(add.g),
        slot.b.saturating_add(add.b),
    );
    Ok(())
}

struct MatrixNexus {
    pulses: [Pulse; MAX_PULSES],
    rng: SmallRng,
    ms_until_next_spawn: u32,
    last_timestamp_ms: Option<u32>,
}

impl Effect for MatrixNexus {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        {
            let mut params = ctx.parameters_mut();
            params.fill(0);
            params
                .set(&PARAM_FRAME_INTERVAL, DEFAULT_FRAME_INTERVAL_MS)
                .unwrap();
            params
                .set(&PARAM_SPAWN_INTERVAL, DEFAULT_SPAWN_INTERVAL_MS)
                .unwrap();
            params
                .set(&PARAM_TRAIL_LENGTH, DEFAULT_TRAIL_LENGTH)
                .unwrap();
            params.set(&PARAM_SPEED, DEFAULT_SPEED).unwrap();
            params.set(&PARAM_BRIGHTNESS, DEFAULT_BRIGHTNESS).unwrap();
            params.set(&PARAM_BG_COLOUR, DEFAULT_BG_COLOUR).unwrap();
            params.set(&PARAM_COLOUR_1, DEFAULT_COLOUR_1).unwrap();
            params.set(&PARAM_COLOUR_2, DEFAULT_COLOUR_2).unwrap();
            params.set(&PARAM_COLOUR_3, DEFAULT_COLOUR_3).unwrap();
            params.set(&PARAM_COLOUR_4, DEFAULT_COLOUR_4).unwrap();
        }

        let rng = SmallRng::from_seed(ctx.entropy());

        Ok(Self {
            pulses: [Pulse::inactive(); MAX_PULSES],
            rng,
            ms_until_next_spawn: 0,
            last_timestamp_ms: None,
        })
    }

    fn next_frame_time(&self, ctx: &Context<'_>) -> u32 {
        let interval = (ctx
            .parameters()
            .get(&PARAM_FRAME_INTERVAL)
            .unwrap_or(DEFAULT_FRAME_INTERVAL_MS) as u32)
            .max(1);
        self.last_timestamp_ms
            .map_or(0, |last| last.saturating_add(interval))
    }

    fn render(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> RenderResult {
        let mut parameters = [0u8; PARAMETER_LEN];
        parameters.copy_from_slice(ctx.parameters().as_bytes());

        let fixtures = ctx.fixtures();
        let pixels = ctx.frame_mut().pixels_mut();
        self.render_with(fixtures, pixels, &parameters, timestamp_ms)
    }
}

impl MatrixNexus {
    fn spawn_edge_pulse(&mut self, width: u32, height: u32) {
        let Some(slot) = self.pulses.iter_mut().find(|p| !p.active) else {
            return;
        };

        let speed_pct = self.rng.random_range(70u8..=170u8);
        let colour_idx = self.rng.random_range(0u8..4u8);
        let (direction, origin_x, origin_y) = match self.rng.random_range(0u8..4u8) {
            0 => (Direction::Right, 0, self.rng.random_range(0..height) as i32),
            1 => (
                Direction::Left,
                (width - 1) as i32,
                self.rng.random_range(0..height) as i32,
            ),
            2 => (Direction::Down, self.rng.random_range(0..width) as i32, 0),
            _ => (
                Direction::Up,
                self.rng.random_range(0..width) as i32,
                (height - 1) as i32,
            ),
        };

        *slot = Pulse {
            active: true,
            origin_x,
            origin_y,
            direction,
            colour_idx,
            speed_pct,
            distance_fp: 0,
        };
    }

    fn spawn_burst(&mut self, width: u32, height: u32) {
        let origin_x = self.rng.random_range(0..width) as i32;
        let origin_y = self.rng.random_range(0..height) as i32;
        let speed_pct = self.rng.random_range(90u8..=170u8);
        let start_colour = self.rng.random_range(0u8..4u8);

        let directions = [
            Direction::Right,
            Direction::Left,
            Direction::Down,
            Direction::Up,
        ];

        for (i, direction) in directions.into_iter().enumerate() {
            let Some(slot) = self.pulses.iter_mut().find(|p| !p.active) else {
                break;
            };
            *slot = Pulse {
                active: true,
                origin_x,
                origin_y,
                direction,
                colour_idx: (start_colour + i as u8) % 4,
                speed_pct,
                distance_fp: 0,
            };
        }
    }

    fn spawn_random(&mut self, width: u32, height: u32) {
        let free_slots = self.pulses.iter().filter(|p| !p.active).count();
        if free_slots == 0 {
            return;
        }

        // Match the original wallpaper's 4-way tap burst occasionally when space permits.
        if free_slots >= 4 && width >= 3 && height >= 3 && self.rng.random_range(0u8..8u8) == 0 {
            self.spawn_burst(width, height);
        } else {
            self.spawn_edge_pulse(width, height);
        }
    }

    fn render_with(
        &mut self,
        fixtures: &Fixtures,
        pixels: &mut [RGB8],
        parameters: &[u8; PARAMETER_LEN],
        timestamp_ms: u32,
    ) -> RenderResult {
        let dt_ms = self
            .last_timestamp_ms
            .map_or(0, |last| timestamp_ms.saturating_sub(last));
        let is_first_frame = self.last_timestamp_ms.is_none();
        self.last_timestamp_ms = Some(timestamp_ms);

        let first_matrix = fixtures
            .as_slice()
            .iter()
            .enumerate()
            .find_map(|(idx, fixture)| match fixture.layout() {
                PixelLayout::Matrix2d(matrix) => Some((idx, *matrix)),
                _ => None,
            });

        let Some((target_fixture_idx, target_matrix)) = first_matrix else {
            return RenderResult::Unchanged;
        };

        let width = *target_matrix.width();
        let height = *target_matrix.height();
        if width == 0 || height == 0 {
            return RenderResult::Unchanged;
        }

        let params = TypedBuffer::new(parameters);
        let spawn_interval = params
            .get(&PARAM_SPAWN_INTERVAL)
            .unwrap_or(DEFAULT_SPAWN_INTERVAL_MS);
        let trail_len = params
            .get(&PARAM_TRAIL_LENGTH)
            .unwrap_or(DEFAULT_TRAIL_LENGTH);
        let speed = params.get(&PARAM_SPEED).unwrap_or(DEFAULT_SPEED);
        let brightness = params.get(&PARAM_BRIGHTNESS).unwrap_or(DEFAULT_BRIGHTNESS);
        let bg_colour = params.get(&PARAM_BG_COLOUR).unwrap_or(DEFAULT_BG_COLOUR);
        let palette = [
            params.get(&PARAM_COLOUR_1).unwrap_or(DEFAULT_COLOUR_1),
            params.get(&PARAM_COLOUR_2).unwrap_or(DEFAULT_COLOUR_2),
            params.get(&PARAM_COLOUR_3).unwrap_or(DEFAULT_COLOUR_3),
            params.get(&PARAM_COLOUR_4).unwrap_or(DEFAULT_COLOUR_4),
        ];

        // Advance active pulses and retire any whose tails have left the matrix.
        if dt_ms > 0 && speed > 0 {
            for pulse in &mut self.pulses {
                if !pulse.active {
                    continue;
                }
                let step_fp = (dt_ms as u64 * speed as u64 * pulse.speed_pct as u64) / 100;
                pulse.distance_fp = pulse
                    .distance_fp
                    .saturating_add(u32::try_from(step_fp).unwrap_or(u32::MAX));
                if pulse.is_offscreen(width, height, trail_len) {
                    pulse.active = false;
                }
            }
        } else {
            for pulse in &mut self.pulses {
                if pulse.active && pulse.is_offscreen(width, height, trail_len) {
                    pulse.active = false;
                }
            }
        }

        // Spawn new pulses when the spawn timer elapses.
        if spawn_interval > 0 {
            let max_wait = (spawn_interval as u32)
                .saturating_add((spawn_interval as u32) / 2)
                .max(1);
            if self.ms_until_next_spawn > max_wait {
                self.ms_until_next_spawn = max_wait;
            }

            if is_first_frame || dt_ms >= self.ms_until_next_spawn {
                self.spawn_random(width, height);
                self.ms_until_next_spawn = jitter_spawn_delay(&mut self.rng, spawn_interval);
            } else {
                self.ms_until_next_spawn -= dt_ms;
            }
        }

        // Fill target matrix with the background colour.
        for row in 0..height {
            for col in 0..width {
                let Some(local_idx) = target_matrix.pixel_index(Point::new(col as i32, row as i32))
                else {
                    return RenderResult::Error;
                };
                let Some(global_idx) =
                    fixtures.fixture_pixel_index::<4>(target_fixture_idx, local_idx)
                else {
                    return RenderResult::Error;
                };
                let Some(slot) = pixels.get_mut(global_idx) else {
                    return RenderResult::Error;
                };
                *slot = bg_colour;
            }
        }

        // Draw active pulses additively over the background.
        for pulse in &self.pulses {
            if !pulse.active {
                continue;
            }

            let base_colour = palette[(pulse.colour_idx as usize) % palette.len()];
            let steps = pulse.head_steps();
            let (dx, dy) = pulse.direction.delta();
            let head_x = pulse.origin_x + dx * steps;
            let head_y = pulse.origin_y + dy * steps;

            // Leading head (full intensity) + subtle orthogonal glow around the head.
            let head_rgb = scale_colour(base_colour, brightness, 255);
            if add_pixel(
                target_fixture_idx,
                &target_matrix,
                fixtures,
                pixels,
                head_x,
                head_y,
                head_rgb,
            )
            .is_err()
            {
                return RenderResult::Error;
            }

            let glow_rgb = scale_colour(base_colour, brightness, 64);
            for (gx, gy) in [
                (head_x + 1, head_y),
                (head_x - 1, head_y),
                (head_x, head_y + 1),
                (head_x, head_y - 1),
            ] {
                if add_pixel(
                    target_fixture_idx,
                    &target_matrix,
                    fixtures,
                    pixels,
                    gx,
                    gy,
                    glow_rgb,
                )
                .is_err()
                {
                    return RenderResult::Error;
                }
            }

            // Fading trail behind the head, bounded by how far the pulse has travelled.
            let visible_trail = (trail_len as i32).min(steps);
            let denominator = (trail_len as u32) + 1;
            for d in 1..=visible_trail {
                let tx = head_x - dx * d;
                let ty = head_y - dy * d;
                let numerator = ((trail_len as u32) + 1 - (d as u32)) * 192;
                let intensity = (numerator / denominator) as u8;
                let trail_rgb = scale_colour(base_colour, brightness, intensity);
                if add_pixel(
                    target_fixture_idx,
                    &target_matrix,
                    fixtures,
                    pixels,
                    tx,
                    ty,
                    trail_rgb,
                )
                .is_err()
                {
                    return RenderResult::Error;
                }
            }
        }

        RenderResult::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix_fixtures(width: u32, height: u32) -> Fixtures {
        let len = width * height;
        let mut buf = [0u8; 512];
        let json = build_matrix_json(&mut buf, width, height, len);
        bled_effect::bled_core::io::decode_json(json).unwrap()
    }

    fn build_matrix_json(buf: &mut [u8], width: u32, height: u32, length: u32) -> &[u8] {
        use core::fmt::Write;
        struct SliceWriter<'a> {
            buf: &'a mut [u8],
            pos: usize,
        }
        impl Write for SliceWriter<'_> {
            fn write_str(&mut self, s: &str) -> core::fmt::Result {
                let bytes = s.as_bytes();
                self.buf[self.pos..self.pos + bytes.len()].copy_from_slice(bytes);
                self.pos += bytes.len();
                Ok(())
            }
        }
        let mut writer = SliceWriter { buf, pos: 0 };
        write!(
            writer,
            r#"[{{"name":"matrix","layout":{{"matrix2d":{{"width":{width},"height":{height},"origin":"TopLeft","layout":"RowMajor","wiring_order":"Linear"}}}},"spans":[{{"name":"panel","channel":0,"start":0,"length":{length}}}]}}]"#
        )
        .unwrap();
        let pos = writer.pos;
        &buf[..pos]
    }

    fn default_params() -> [u8; PARAMETER_LEN] {
        let mut raw = [0u8; PARAMETER_LEN];
        let mut params = TypedBufferMut::new(&mut raw);
        params
            .set(&PARAM_FRAME_INTERVAL, DEFAULT_FRAME_INTERVAL_MS)
            .unwrap();
        params
            .set(&PARAM_SPAWN_INTERVAL, DEFAULT_SPAWN_INTERVAL_MS)
            .unwrap();
        params
            .set(&PARAM_TRAIL_LENGTH, DEFAULT_TRAIL_LENGTH)
            .unwrap();
        params.set(&PARAM_SPEED, DEFAULT_SPEED).unwrap();
        params.set(&PARAM_BRIGHTNESS, DEFAULT_BRIGHTNESS).unwrap();
        params.set(&PARAM_BG_COLOUR, DEFAULT_BG_COLOUR).unwrap();
        params.set(&PARAM_COLOUR_1, DEFAULT_COLOUR_1).unwrap();
        params.set(&PARAM_COLOUR_2, DEFAULT_COLOUR_2).unwrap();
        params.set(&PARAM_COLOUR_3, DEFAULT_COLOUR_3).unwrap();
        params.set(&PARAM_COLOUR_4, DEFAULT_COLOUR_4).unwrap();
        raw
    }

    fn make_effect() -> MatrixNexus {
        MatrixNexus {
            pulses: [Pulse::inactive(); MAX_PULSES],
            rng: SmallRng::from_seed([0x42; 32]),
            ms_until_next_spawn: 0,
            last_timestamp_ms: None,
        }
    }

    #[test]
    fn spawns_initial_pulse_and_advances_across_matrix() {
        let fixtures = matrix_fixtures(8, 8);
        let mut effect = make_effect();
        let params = default_params();
        let mut pixels = [DEFAULT_BG_COLOUR; 64];

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0),
            RenderResult::Changed
        );
        assert!(effect.pulses.iter().any(|p| p.active));
        assert!(pixels.iter().any(|&px| px != DEFAULT_BG_COLOUR));

        let initial_frame = pixels;
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 200),
            RenderResult::Changed
        );
        assert_ne!(pixels, initial_frame);
    }

    #[test]
    fn retires_pulse_once_tail_leaves_matrix() {
        let fixtures = matrix_fixtures(4, 4);
        let mut effect = make_effect();
        let mut params = default_params();
        {
            let mut buf = TypedBufferMut::new(&mut params);
            // Disable automatic respawning so we can observe a single pulse exit.
            buf.set(&PARAM_SPAWN_INTERVAL, 0).unwrap();
            buf.set(&PARAM_TRAIL_LENGTH, 2).unwrap();
            buf.set(&PARAM_SPEED, 10).unwrap();
        }

        effect.pulses[0] = Pulse {
            active: true,
            origin_x: 0,
            origin_y: 1,
            direction: Direction::Right,
            colour_idx: 0,
            speed_pct: 100,
            distance_fp: 0,
        };

        let mut pixels = [DEFAULT_BG_COLOUR; 16];
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0),
            RenderResult::Changed
        );
        assert!(effect.pulses[0].active);

        // After 1000 ms at 10 px/s, head is at x = 10 and tail end (head - 2) is at x = 8 >= width (4).
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 1000),
            RenderResult::Changed
        );
        assert!(!effect.pulses[0].active);
        assert!(pixels.iter().all(|&px| px == DEFAULT_BG_COLOUR));
    }

    #[test]
    fn blends_overlapping_pulses_additively() {
        let fixtures = matrix_fixtures(5, 5);
        let mut effect = make_effect();
        let mut params = default_params();
        {
            let mut buf = TypedBufferMut::new(&mut params);
            buf.set(&PARAM_SPAWN_INTERVAL, 0).unwrap();
            buf.set(&PARAM_TRAIL_LENGTH, 0).unwrap();
            buf.set(&PARAM_COLOUR_1, RGB8::new(200, 0, 0)).unwrap();
            buf.set(&PARAM_COLOUR_2, RGB8::new(0, 150, 0)).unwrap();
        }

        // Place two pulses whose heads intersect at (2, 2).
        effect.pulses[0] = Pulse {
            active: true,
            origin_x: 2,
            origin_y: 2,
            direction: Direction::Right,
            colour_idx: 0,
            speed_pct: 100,
            distance_fp: 0,
        };
        effect.pulses[1] = Pulse {
            active: true,
            origin_x: 2,
            origin_y: 2,
            direction: Direction::Down,
            colour_idx: 1,
            speed_pct: 100,
            distance_fp: 0,
        };

        let mut pixels = [DEFAULT_BG_COLOUR; 25];
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0),
            RenderResult::Changed
        );

        assert_eq!(pixels[2 * 5 + 2], RGB8::new(200, 150, 0));
    }

    #[test]
    fn spawn_interval_controls_pulse_creation_frequency() {
        let fixtures = matrix_fixtures(16, 16);
        let mut effect = make_effect();
        let mut params = default_params();
        {
            let mut buf = TypedBufferMut::new(&mut params);
            buf.set(&PARAM_SPAWN_INTERVAL, 100).unwrap();
            buf.set(&PARAM_SPEED, 1).unwrap();
        }

        let mut pixels = [DEFAULT_BG_COLOUR; 256];
        for step in 0..10 {
            assert_eq!(
                effect.render_with(&fixtures, &mut pixels, &params, step * 100),
                RenderResult::Changed
            );
        }

        let active_count = effect.pulses.iter().filter(|p| p.active).count();
        assert!(active_count >= 5);
    }
}
