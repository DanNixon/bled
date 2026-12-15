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

#[cfg(target_arch = "wasm32")]
wasm_effect!(
    ManifestDef::new("Game of Life")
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
        ]),
    MatrixGameOfLife,
    4096
);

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

    fn step(&self, next: &mut Self, width: u32, height: u32) {
        next.cells = [0; BITSET_WORDS];
        let Some(total_cells) = (width as usize)
            .checked_mul(height as usize)
            .filter(|&total| total <= MAX_CELLS)
        else {
            return;
        };
        let w = width as i32;
        let h = height as i32;

        for y in 0..h {
            for x in 0..w {
                let idx = (y as usize) * (width as usize) + (x as usize);
                if idx >= total_cells {
                    continue;
                }

                let mut live_neighbours = 0;
                for dy in [-1, 0, 1] {
                    for dx in [-1, 0, 1] {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = (x + dx).rem_euclid(w);
                        let ny = (y + dy).rem_euclid(h);
                        let n_idx = (ny as usize) * (width as usize) + (nx as usize);
                        if self.get(n_idx) {
                            live_neighbours += 1;
                        }
                    }
                }

                let alive = self.get(idx);
                let next_alive =
                    matches!((alive, live_neighbours), (true, 2) | (true, 3) | (false, 3));
                next.set(idx, next_alive);
            }
        }
    }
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

        let target_matrix = ctx.fixtures().as_slice().iter().find_map(|fixture| {
            if let PixelLayout::Matrix2d(matrix) = fixture.layout() {
                Some(*matrix)
            } else {
                None
            }
        });

        let total_cells = match target_matrix {
            Some(ref matrix) => matrix_cell_count(matrix).ok_or(())?,
            None => 0,
        };

        for game in &mut games {
            game.randomize(&mut rng, total_cells);
        }

        Ok(Self {
            games,
            rng,
            last_timestamp_ms: None,
        })
    }

    fn next_frame_time(&self, ctx: &Context<'_>) -> u32 {
        let delay = (ctx.parameters().get(&PARAM_STEP_INTERVAL).unwrap() as u32).max(1);
        self.last_timestamp_ms
            .map_or(0, |last| last.saturating_add(delay))
    }

    fn render(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> RenderResult {
        self.last_timestamp_ms = Some(timestamp_ms);

        let first_matrix =
            ctx.fixtures()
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

        let Some(total_cells) = matrix_cell_count(&target_matrix) else {
            return RenderResult::Error;
        };

        {
            let mut command = ctx.command_mut();
            if command.get(&CMD_RESET_RED).unwrap() {
                self.games[0].randomize(&mut self.rng, total_cells);
                command.set(&CMD_RESET_RED, false).unwrap();
            }
            if command.get(&CMD_RESET_GREEN).unwrap() {
                self.games[1].randomize(&mut self.rng, total_cells);
                command.set(&CMD_RESET_GREEN, false).unwrap();
            }
            if command.get(&CMD_RESET_BLUE).unwrap() {
                self.games[2].randomize(&mut self.rng, total_cells);
                command.set(&CMD_RESET_BLUE, false).unwrap();
            }
        }

        let mut next_game = LifeGame::new();
        for game in &mut self.games {
            game.step(&mut next_game, width, height);
            *game = next_game;
        }

        let params = ctx.parameters();
        let r_bright = params.get(&PARAM_BRIGHTNESS_RED).unwrap();
        let g_bright = params.get(&PARAM_BRIGHTNESS_GREEN).unwrap();
        let b_bright = params.get(&PARAM_BRIGHTNESS_BLUE).unwrap();

        let fixtures = ctx.fixtures();
        let pixels = ctx.frame_mut().pixels_mut();

        for row in 0..height {
            for col in 0..width {
                let cell_idx = (row as usize) * (width as usize) + (col as usize);

                let r = if self.games[0].get(cell_idx) {
                    r_bright
                } else {
                    0
                };
                let g = if self.games[1].get(cell_idx) {
                    g_bright
                } else {
                    0
                };
                let b = if self.games[2].get(cell_idx) {
                    b_bright
                } else {
                    0
                };

                let Some(local_pixel_idx) =
                    target_matrix.pixel_index(Point::new(col as i32, row as i32))
                else {
                    return RenderResult::Error;
                };

                let Some(global_pixel_idx) =
                    fixtures.fixture_pixel_index::<4>(target_fixture_idx, local_pixel_idx)
                else {
                    return RenderResult::Error;
                };

                if global_pixel_idx >= pixels.len() {
                    return RenderResult::Error;
                }

                pixels[global_pixel_idx] = RGB8::new(r, g, b);
            }
        }

        RenderResult::Changed
    }
}
