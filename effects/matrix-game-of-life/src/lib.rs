#![no_std]
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use bled_effect::guest::prelude::*;
use rand::{Rng, SeedableRng, rngs::SmallRng};

const MAX_CELLS: usize = 4096;
const BITSET_WORDS: usize = MAX_CELLS / 64;

const CMD_RESET_RED: Field<bool> = Field::at_bit(0, 0)
    .with_name("Reset Red")
    .with_description("Randomize the red layer");
const CMD_RESET_GREEN: Field<bool> = Field::at_bit(0, 1)
    .with_name("Reset Green")
    .with_description("Randomize the green layer");
const CMD_RESET_BLUE: Field<bool> = Field::at_bit(0, 2)
    .with_name("Reset Blue")
    .with_description("Randomize the blue layer");

const PARAM_STEP_INTERVAL: Field<u16> = Field::at_byte(0)
    .with_name("Step Interval")
    .with_description("Time between simulation steps in milliseconds");
const PARAM_BRIGHTNESS_RED: Field<u8> = Field::at_byte(2)
    .with_name("Brightness Red")
    .with_description("Brightness of live red cells");
const PARAM_BRIGHTNESS_GREEN: Field<u8> = Field::at_byte(3)
    .with_name("Brightness Green")
    .with_description("Brightness of live green cells");
const PARAM_BRIGHTNESS_BLUE: Field<u8> = Field::at_byte(4)
    .with_name("Brightness Blue")
    .with_description("Brightness of live blue cells");

const MANIFEST: ManifestDef<'static> = ManifestDef::new("Game of Life")
    .commands(&[
        CMD_RESET_RED.manifest(),
        CMD_RESET_GREEN.manifest(),
        CMD_RESET_BLUE.manifest(),
    ])
    .parameters(&[
        PARAM_STEP_INTERVAL.manifest(),
        PARAM_BRIGHTNESS_RED.manifest(),
        PARAM_BRIGHTNESS_GREEN.manifest(),
        PARAM_BRIGHTNESS_BLUE.manifest(),
    ]);

#[cfg(target_arch = "wasm32")]
wasm_effect!(MANIFEST, MatrixGameOfLife, 4096);

#[derive(Clone, Copy)]
struct LifeGame {
    cells: [u64; BITSET_WORDS],
}

impl LifeGame {
    const fn new() -> Self {
        Self {
            cells: [0; BITSET_WORDS],
        }
    }

    fn get(&self, idx: usize) -> bool {
        if idx >= MAX_CELLS {
            return false;
        }
        (self.cells[idx / 64] & (1 << (idx % 64))) != 0
    }

    fn set(&mut self, idx: usize, val: bool) {
        if idx >= MAX_CELLS {
            return;
        }
        if val {
            self.cells[idx / 64] |= 1 << (idx % 64);
        } else {
            self.cells[idx / 64] &= !(1 << (idx % 64));
        }
    }

    fn randomize(&mut self, rng: &mut SmallRng, count: usize) {
        self.cells = [0; BITSET_WORDS];
        let active_count = count.min(MAX_CELLS);
        for i in 0..active_count {
            self.set(i, rng.random());
        }
    }

    /// Advances the simulation by one generation into `next`, returning whether any
    /// cell changed state. An oversized grid abandons the step and leaves `next`
    /// clear, which always counts as a change.
    fn step(&self, next: &mut Self, width: u32, height: u32) -> bool {
        next.cells = [0; BITSET_WORDS];
        let fits = (width as usize)
            .checked_mul(height as usize)
            .is_some_and(|total| total <= MAX_CELLS);
        if !fits {
            return true;
        }
        let w = width as usize;
        let h = height as usize;
        let mut changed = false;

        for y in 0..h {
            let row = y * w;
            let up = if y == 0 { (h - 1) * w } else { row - w };
            let down = if y + 1 == h { 0 } else { row + w };

            for x in 0..w {
                let left = if x == 0 { w - 1 } else { x - 1 };
                let right = if x + 1 == w { 0 } else { x + 1 };

                let neighbours = is_live(&self.cells, up + left) as u8
                    + is_live(&self.cells, up + x) as u8
                    + is_live(&self.cells, up + right) as u8
                    + is_live(&self.cells, row + left) as u8
                    + is_live(&self.cells, row + right) as u8
                    + is_live(&self.cells, down + left) as u8
                    + is_live(&self.cells, down + x) as u8
                    + is_live(&self.cells, down + right) as u8;

                let alive = is_live(&self.cells, row + x);
                let next_alive = matches!((alive, neighbours), (true, 2) | (true, 3) | (false, 3));
                changed |= next_alive != alive;
                if next_alive {
                    let idx = row + x;
                    next.cells[idx >> 6] |= 1u64 << (idx & 63);
                }
            }
        }
        changed
    }
}

fn is_live(cells: &[u64; BITSET_WORDS], idx: usize) -> bool {
    (cells[idx >> 6] & (1u64 << (idx & 63))) != 0
}

fn matrix_cell_count(matrix: &Matrix2d) -> Option<usize> {
    (*matrix.width() as usize)
        .checked_mul(*matrix.height() as usize)
        .filter(|&total| total <= MAX_CELLS)
}

struct MatrixGameOfLife {
    games: [LifeGame; 3],
    rng: SmallRng,
    last_timestamp_ms: Option<u32>,
    /// The first matrix fixture in the configuration, resolved once at init because
    /// the fixture configuration is immutable for the instance's lifetime.
    target: Option<(usize, Matrix2d)>,
    /// Brightness the frame was last painted with, and whether it has been painted
    /// at all, so renders that would not change a pixel can be skipped.
    last_painted_brightness: (u8, u8, u8),
    has_painted: bool,
}

impl Effect for MatrixGameOfLife {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        {
            let mut params = ctx.parameters_mut();
            params.set(&PARAM_STEP_INTERVAL, 500).unwrap();
            params.set(&PARAM_BRIGHTNESS_RED, 255).unwrap();
            params.set(&PARAM_BRIGHTNESS_GREEN, 255).unwrap();
            params.set(&PARAM_BRIGHTNESS_BLUE, 255).unwrap();
        }

        let mut rng = SmallRng::from_seed(ctx.entropy());
        let mut games = [LifeGame::new(); 3];

        let target = ctx
            .fixtures()
            .as_slice()
            .iter()
            .enumerate()
            .find_map(|(idx, fixture)| match fixture.layout() {
                PixelLayout::Matrix2d(matrix) => Some((idx, *matrix)),
                _ => None,
            });

        let total_cells = match target {
            Some((_, ref matrix)) => matrix_cell_count(matrix).ok_or(())?,
            None => 0,
        };

        for game in &mut games {
            game.randomize(&mut rng, total_cells);
        }

        Ok(Self {
            games,
            rng,
            last_timestamp_ms: None,
            target,
            last_painted_brightness: (0, 0, 0),
            has_painted: false,
        })
    }

    fn next_frame_time(&self, ctx: &Context<'_>) -> u32 {
        let delay = (ctx.parameters().get(&PARAM_STEP_INTERVAL).unwrap() as u32).max(1);
        self.last_timestamp_ms
            .map_or(0, |last| last.saturating_add(delay))
    }

    fn render(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> RenderResult {
        self.last_timestamp_ms = Some(timestamp_ms);

        let Some((target_fixture_idx, target_matrix)) = self.target else {
            return RenderResult::Unchanged;
        };

        let width = *target_matrix.width();
        let height = *target_matrix.height();

        if width == 0 || height == 0 {
            return RenderResult::Unchanged;
        }

        let Some(total_cells) = matrix_cell_count(&target_matrix) else {
            return RenderResult::Error;
        };

        let mut randomized = false;
        {
            let mut command = ctx.command_mut();
            if command.get(&CMD_RESET_RED).unwrap() {
                self.games[0].randomize(&mut self.rng, total_cells);
                command.set(&CMD_RESET_RED, false).unwrap();
                randomized = true;
            }
            if command.get(&CMD_RESET_GREEN).unwrap() {
                self.games[1].randomize(&mut self.rng, total_cells);
                command.set(&CMD_RESET_GREEN, false).unwrap();
                randomized = true;
            }
            if command.get(&CMD_RESET_BLUE).unwrap() {
                self.games[2].randomize(&mut self.rng, total_cells);
                command.set(&CMD_RESET_BLUE, false).unwrap();
                randomized = true;
            }
        }

        let mut next_game = LifeGame::new();
        let mut cells_changed = randomized;
        for game in &mut self.games {
            cells_changed |= game.step(&mut next_game, width, height);
            *game = next_game;
        }

        let params = ctx.parameters();
        let brightness = (
            params.get(&PARAM_BRIGHTNESS_RED).unwrap(),
            params.get(&PARAM_BRIGHTNESS_GREEN).unwrap(),
            params.get(&PARAM_BRIGHTNESS_BLUE).unwrap(),
        );

        if !cells_changed && brightness == self.last_painted_brightness && self.has_painted {
            return RenderResult::Unchanged;
        }

        let fixtures = ctx.fixtures();
        let pixels = ctx.frame_mut().pixels_mut();
        let mut canvas = MatrixCanvas::new(target_fixture_idx, target_matrix, fixtures, pixels);

        for row in 0..height {
            for col in 0..width {
                let cell_idx = (row as usize) * (width as usize) + (col as usize);

                let r = if self.games[0].get(cell_idx) {
                    brightness.0
                } else {
                    0
                };
                let g = if self.games[1].get(cell_idx) {
                    brightness.1
                } else {
                    0
                };
                let b = if self.games[2].get(cell_idx) {
                    brightness.2
                } else {
                    0
                };

                canvas.set_pixel(Point::new(col as i32, row as i32), Rgb888::new(r, g, b));
            }
        }

        self.last_painted_brightness = brightness;
        self.has_painted = true;

        RenderResult::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bled_effect::bled_core::config::{MatrixLayout, MatrixOrigin, MatrixWiringOrder};

    const COMMAND_LEN: usize = MANIFEST.command_bytes();
    const PARAMETER_LEN: usize = MANIFEST.parameter_bytes();

    fn cell(width: u32, x: u32, y: u32) -> usize {
        (y * width + x) as usize
    }

    #[test]
    fn set_and_get_round_trip_within_capacity() {
        let mut game = LifeGame::new();
        assert!(!game.get(0));

        game.set(0, true);
        assert!(game.get(0));

        // Bits in the second and last words are addressed independently.
        game.set(64, true);
        game.set(MAX_CELLS - 1, true);
        assert!(game.get(64));
        assert!(game.get(MAX_CELLS - 1));
        assert!(!game.get(63));
        assert!(!game.get(65));

        game.set(0, false);
        game.set(64, false);
        game.set(MAX_CELLS - 1, false);
        assert!(!game.get(0));
        assert!(!game.get(64));
        assert!(!game.get(MAX_CELLS - 1));
        assert_eq!(game.cells, [0; BITSET_WORDS]);
    }

    #[test]
    fn out_of_range_cells_are_ignored() {
        let mut game = LifeGame::new();
        game.set(MAX_CELLS, true);
        game.set(usize::MAX, true);
        assert!(!game.get(MAX_CELLS));
        assert!(!game.get(usize::MAX));
        assert_eq!(game.cells, [0; BITSET_WORDS]);
    }

    #[test]
    fn randomize_clears_the_board_and_limits_active_cells() {
        let mut rng = SmallRng::from_seed([7; 32]);
        let mut game = LifeGame::new();
        game.set(100, true);

        game.randomize(&mut rng, 10);

        // Only the first `count` cells are candidates, and the board starts clear.
        for idx in 10..MAX_CELLS {
            assert!(!game.get(idx), "cell {idx} should be dead");
        }
        let alive = (0..MAX_CELLS).filter(|&idx| game.get(idx)).count();
        assert!(alive <= 10);
    }

    #[test]
    fn randomize_clamps_count_to_capacity() {
        let mut rng = SmallRng::from_seed([7; 32]);
        let mut game = LifeGame::new();
        game.randomize(&mut rng, usize::MAX);
        // The whole bitset is addressable and the first MAX_CELLS cells were seeded.
        assert!(!game.get(MAX_CELLS));
        assert!((0..MAX_CELLS).any(|idx| game.get(idx)));
    }

    #[test]
    fn blinker_oscillates_with_period_two() {
        let width = 8;
        let mut game = LifeGame::new();
        // Vertical blinker centred on (4, 4).
        for y in [3, 4, 5] {
            game.set(cell(width, 4, y), true);
        }

        let mut next = LifeGame::new();
        game.step(&mut next, width, 8);

        // One step rotates it to horizontal.
        assert!(!next.get(cell(width, 4, 3)));
        assert!(next.get(cell(width, 3, 4)));
        assert!(next.get(cell(width, 4, 4)));
        assert!(next.get(cell(width, 5, 4)));
        assert!(!next.get(cell(width, 4, 5)));

        // A second step returns to the original orientation.
        let mut after = LifeGame::new();
        next.step(&mut after, width, 8);
        assert_eq!(after.cells, game.cells);
    }

    #[test]
    fn block_is_a_still_life() {
        let width = 8;
        let mut game = LifeGame::new();
        for (x, y) in [(3, 3), (4, 3), (3, 4), (4, 4)] {
            game.set(cell(width, x, y), true);
        }

        let mut next = LifeGame::new();
        game.step(&mut next, width, 8);
        assert_eq!(next.cells, game.cells);
    }

    #[test]
    fn neighbour_counts_wrap_across_torus_edges() {
        // A 2x2 block split across all four corners of a 4x4 torus:
        // every live cell sees exactly three wrapped neighbours, so the
        // configuration is stable only because neighbour counting wraps.
        let mut game = LifeGame::new();
        for (x, y) in [(0, 0), (3, 0), (0, 3), (3, 3)] {
            game.set(cell(4, x, y), true);
        }

        let mut next = LifeGame::new();
        game.step(&mut next, 4, 4);
        assert_eq!(next.cells, game.cells);
    }

    #[test]
    fn step_on_an_oversized_grid_clears_the_board() {
        let mut game = LifeGame::new();
        game.set(0, true);

        let mut next = LifeGame::new();
        next.set(5, true);
        // 100x100 exceeds MAX_CELLS, so the step is abandoned and `next` stays clear.
        game.step(&mut next, 100, 100);
        assert_eq!(next.cells, [0; BITSET_WORDS]);
    }

    #[test]
    fn matrix_cell_count_rejects_grids_beyond_capacity() {
        let matrix = |width: u32, height: u32| {
            Matrix2d::new(
                Size::new(width, height),
                MatrixOrigin::TopLeft,
                MatrixLayout::RowMajor,
                MatrixWiringOrder::Linear,
            )
        };

        assert_eq!(matrix_cell_count(&matrix(8, 8)), Some(64));
        assert_eq!(
            matrix_cell_count(&matrix(64, 64)),
            Some(MAX_CELLS),
            "exactly MAX_CELLS cells is allowed"
        );
        assert_eq!(matrix_cell_count(&matrix(65, 64)), None);
        assert_eq!(matrix_cell_count(&matrix(u32::MAX, u32::MAX)), None);
    }

    fn matrix_fixtures_4x4() -> Fixtures {
        bled_effect::bled_core::io::decode_json(
            br#"[{"name":"matrix","layout":{"matrix2d":{"width":4,"height":4,"origin":"TopLeft","layout":"RowMajor","wiring_order":"Linear"}},"spans":[{"name":"panel","channel":0,"start":0,"length":16}]}]"#,
        )
        .unwrap()
    }

    #[test]
    fn effect_new_sets_defaults_and_rejects_oversized_matrix() {
        let fixtures = matrix_fixtures_4x4();
        let mut frame = [0u8; 16 * 3];
        let mut command = [0u8; COMMAND_LEN];
        let mut params = [0u8; PARAMETER_LEN];

        let mut ctx = Context::new(&fixtures, &mut frame, &mut command, &mut params);
        let effect = MatrixGameOfLife::new(&mut ctx).unwrap();
        assert_eq!(ctx.parameters().get(&PARAM_STEP_INTERVAL).unwrap(), 500);
        assert_eq!(ctx.parameters().get(&PARAM_BRIGHTNESS_RED).unwrap(), 255);
        assert_eq!(ctx.parameters().get(&PARAM_BRIGHTNESS_GREEN).unwrap(), 255);
        assert_eq!(ctx.parameters().get(&PARAM_BRIGHTNESS_BLUE).unwrap(), 255);
        assert_eq!(effect.next_frame_time(&ctx), 0);

        let oversized: Fixtures = bled_effect::bled_core::io::decode_json(
            br#"[{"name":"big","layout":{"matrix2d":{"width":65,"height":64,"origin":"TopLeft","layout":"RowMajor","wiring_order":"Linear"}},"spans":[{"name":"panel","channel":0,"start":0,"length":16}]}]"#,
        )
        .unwrap();
        let mut ctx = Context::new(&oversized, &mut frame, &mut command, &mut params);
        assert!(MatrixGameOfLife::new(&mut ctx).is_err());
    }

    #[test]
    fn effect_renders_rgb_layers_and_consumes_reset_commands() {
        let fixtures = matrix_fixtures_4x4();
        let mut pixels = [RGB8::new(0, 0, 0); 16];
        let mut command = [0u8; COMMAND_LEN];
        let mut params = [0u8; PARAMETER_LEN];

        let mut effect = {
            let mut ctx = Context::from_pixels(&fixtures, &mut pixels, &mut command, &mut params);
            MatrixGameOfLife::new(&mut ctx).unwrap()
        };

        // Place a 2x2 still-life block on the red and blue layers, leaving green empty.
        effect.games = [LifeGame::new(); 3];
        for (x, y) in [(1, 1), (2, 1), (1, 2), (2, 2)] {
            let idx = cell(4, x, y);
            effect.games[0].set(idx, true);
            effect.games[2].set(idx, true);
        }

        {
            let mut p = TypedBufferMut::new(&mut params);
            p.set(&PARAM_BRIGHTNESS_RED, 100).unwrap();
            p.set(&PARAM_BRIGHTNESS_GREEN, 150).unwrap();
            p.set(&PARAM_BRIGHTNESS_BLUE, 200).unwrap();
            p.set(&PARAM_STEP_INTERVAL, 0).unwrap();
        }

        {
            let mut ctx = Context::from_pixels(&fixtures, &mut pixels, &mut command, &mut params);
            assert_eq!(effect.render(&mut ctx, 100), RenderResult::Changed);
            // Zero step interval is clamped to 1 ms.
            assert_eq!(effect.next_frame_time(&ctx), 101);
        }

        let live_colour = RGB8::new(100, 0, 200);
        for y in 0..4 {
            for x in 0..4 {
                let idx = cell(4, x, y);
                let expected = if matches!((x, y), (1, 1) | (2, 1) | (1, 2) | (2, 2)) {
                    live_colour
                } else {
                    RGB8::new(0, 0, 0)
                };
                assert_eq!(pixels[idx], expected);
            }
        }

        // Triggering reset commands re-seeds the layers and clears the command bits.
        {
            let mut c = TypedBufferMut::new(&mut command);
            c.set(&CMD_RESET_RED, true).unwrap();
            c.set(&CMD_RESET_GREEN, true).unwrap();
            c.set(&CMD_RESET_BLUE, true).unwrap();
        }
        {
            let mut ctx = Context::from_pixels(&fixtures, &mut pixels, &mut command, &mut params);
            assert_eq!(effect.render(&mut ctx, 200), RenderResult::Changed);
            assert!(!ctx.command().get(&CMD_RESET_RED).unwrap());
            assert!(!ctx.command().get(&CMD_RESET_GREEN).unwrap());
            assert!(!ctx.command().get(&CMD_RESET_BLUE).unwrap());
        }
    }
}
