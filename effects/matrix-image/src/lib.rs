#![no_std]
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use bled_effect::guest::prelude::*;

const MAX_PATH_BYTES: usize = 64;
const STATIC_POLL_INTERVAL_MS: u32 = 100;

const PARAM_PATH: Field<Utf8<MAX_PATH_BYTES>> = Field::at_byte(0)
    .with_name("Image Path")
    .with_description("Path to a binary PPM (P6) image on the SD card");

const MANIFEST: ManifestDef<'static> =
    ManifestDef::new("Matrix Image").parameters(&[PARAM_PATH.manifest()]);

const PARAMETER_LEN: usize = MANIFEST.parameter_bytes();

#[cfg(target_arch = "wasm32")]
wasm_effect!(MANIFEST, MatrixImage, 4096);

fn first_matrix(fixtures: &Fixtures) -> Option<(usize, Matrix2d)> {
    fixtures
        .as_slice()
        .iter()
        .enumerate()
        .find_map(|(idx, fixture)| match fixture.layout() {
            PixelLayout::Matrix2d(matrix) if *matrix.width() > 0 && *matrix.height() > 0 => {
                Some((idx, *matrix))
            }
            _ => None,
        })
}

struct ChunkReader<F> {
    read_chunk: F,
    buf: [u8; FILE_CHUNK_SIZE],
    offset: u32,
    pos: usize,
    len: usize,
    eof: bool,
}

impl<F> ChunkReader<F>
where
    F: FnMut(u32, &mut [u8; FILE_CHUNK_SIZE]) -> Result<usize, FileError>,
{
    const fn new(read_chunk: F) -> Self {
        Self {
            read_chunk,
            buf: [0u8; FILE_CHUNK_SIZE],
            offset: 0,
            pos: 0,
            len: 0,
            eof: false,
        }
    }

    fn next_byte(&mut self) -> Result<Option<u8>, ()> {
        if self.pos >= self.len {
            if self.eof {
                return Ok(None);
            }
            let n = (self.read_chunk)(self.offset, &mut self.buf).map_err(|_| ())?;
            if n > FILE_CHUNK_SIZE {
                return Err(());
            }
            if n == 0 {
                self.eof = true;
                return Ok(None);
            }
            self.offset = self.offset.checked_add(n as u32).ok_or(())?;
            self.pos = 0;
            self.len = n;
            if n < FILE_CHUNK_SIZE {
                self.eof = true;
            }
        }

        let byte = self.buf[self.pos];
        self.pos += 1;
        Ok(Some(byte))
    }

    fn skip_comment_line(&mut self) -> Result<(), ()> {
        loop {
            match self.next_byte()? {
                Some(b'\n') => return Ok(()),
                Some(_) => {}
                None => return Err(()),
            }
        }
    }

    fn read_u32_token(&mut self) -> Result<u32, ()> {
        let mut first_digit = loop {
            match self.next_byte()? {
                Some(b) if b.is_ascii_whitespace() => {}
                Some(b'#') => self.skip_comment_line()?,
                Some(b @ b'0'..=b'9') => break b,
                _ => return Err(()),
            }
        };

        let mut value = 0u32;
        loop {
            value = value
                .checked_mul(10)
                .and_then(|v| v.checked_add((first_digit - b'0') as u32))
                .ok_or(())?;

            match self.next_byte()? {
                Some(b @ b'0'..=b'9') => first_digit = b,
                Some(b) if b.is_ascii_whitespace() => return Ok(value),
                Some(b'#') => {
                    self.skip_comment_line()?;
                    return Ok(value);
                }
                _ => return Err(()),
            }
        }
    }
}

fn load_and_draw_ppm<F>(
    target_fixture_idx: usize,
    target_matrix: Matrix2d,
    fixtures: &Fixtures,
    pixels: &mut [RGB8],
    read_chunk: F,
) -> Result<(), ()>
where
    F: FnMut(u32, &mut [u8; FILE_CHUNK_SIZE]) -> Result<usize, FileError>,
{
    let mut reader = ChunkReader::new(read_chunk);

    if reader.next_byte()? != Some(b'P') || reader.next_byte()? != Some(b'6') {
        return Err(());
    }
    match reader.next_byte()? {
        Some(b) if b.is_ascii_whitespace() => {}
        Some(b'#') => reader.skip_comment_line()?,
        _ => return Err(()),
    }

    let width = reader.read_u32_token()?;
    let height = reader.read_u32_token()?;
    let maxval = reader.read_u32_token()?;

    if width != *target_matrix.width() || height != *target_matrix.height() || maxval != 255 {
        return Err(());
    }

    for row in 0..height {
        for col in 0..width {
            let r = reader.next_byte()?.ok_or(())?;
            let g = reader.next_byte()?.ok_or(())?;
            let b = reader.next_byte()?.ok_or(())?;

            let local_pixel_idx = target_matrix
                .pixel_index(Point::new(col as i32, row as i32))
                .ok_or(())?;
            let global_pixel_idx = fixtures
                .fixture_pixel_index::<4>(target_fixture_idx, local_pixel_idx)
                .ok_or(())?;
            let slot = pixels.get_mut(global_pixel_idx).ok_or(())?;
            *slot = RGB8::new(r, g, b);
        }
    }

    // Fail if the file contains any extra trailing bytes beyond the expected raster.
    if reader.next_byte()?.is_some() {
        return Err(());
    }

    Ok(())
}

struct MatrixImage {
    last_parameters: [u8; PARAMETER_LEN],
    has_rendered: bool,
    last_timestamp_ms: Option<u32>,
}

impl Effect for MatrixImage {
    fn new(ctx: &mut Context<'_>) -> Result<Self, ()> {
        if first_matrix(ctx.fixtures()).is_none() {
            return Err(());
        }

        let mut last_parameters = [0u8; PARAMETER_LEN];
        {
            let mut params = ctx.parameters_mut();
            params.fill(0);
            last_parameters.copy_from_slice(params.as_bytes());
        }

        Ok(Self {
            last_parameters,
            has_rendered: false,
            last_timestamp_ms: None,
        })
    }

    fn next_frame_time(&self, _ctx: &Context<'_>) -> u32 {
        self.last_timestamp_ms
            .map_or(0, |last| last.saturating_add(STATIC_POLL_INTERVAL_MS))
    }

    fn render(&mut self, ctx: &mut Context<'_>, timestamp_ms: u32) -> RenderResult {
        let mut parameters = [0u8; PARAMETER_LEN];
        parameters.copy_from_slice(ctx.parameters().as_bytes());

        let Ok(path) = TypedBuffer::new(&parameters).get(&PARAM_PATH) else {
            return RenderResult::Error;
        };

        let mut read_chunk = |offset: u32, chunk: &mut [u8; FILE_CHUNK_SIZE]| {
            read_file_chunk(path.as_str(), offset, chunk)
        };

        let fixtures = ctx.fixtures();
        let pixels = ctx.frame_mut().pixels_mut();
        self.render_with(fixtures, pixels, &parameters, timestamp_ms, &mut read_chunk)
    }
}

impl MatrixImage {
    fn render_with<F>(
        &mut self,
        fixtures: &Fixtures,
        pixels: &mut [RGB8],
        parameters: &[u8; PARAMETER_LEN],
        timestamp_ms: u32,
        read_chunk: &mut F,
    ) -> RenderResult
    where
        F: FnMut(u32, &mut [u8; FILE_CHUNK_SIZE]) -> Result<usize, FileError>,
    {
        self.last_timestamp_ms = Some(timestamp_ms);

        let Some((target_fixture_idx, target_matrix)) = first_matrix(fixtures) else {
            return RenderResult::Error;
        };

        let params = TypedBuffer::new(parameters);
        let Ok(path) = params.get(&PARAM_PATH) else {
            return RenderResult::Error;
        };

        if path.is_empty() {
            self.last_parameters.copy_from_slice(parameters);
            self.has_rendered = false;
            return RenderResult::Unchanged;
        }

        if self.has_rendered && parameters == &self.last_parameters {
            return RenderResult::Unchanged;
        }

        if load_and_draw_ppm(
            target_fixture_idx,
            target_matrix,
            fixtures,
            pixels,
            read_chunk,
        )
        .is_err()
        {
            return RenderResult::Error;
        }

        self.last_parameters.copy_from_slice(parameters);
        self.has_rendered = true;
        RenderResult::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: RGB8 = RGB8::new(0, 0, 0);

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

    fn params_with_path(path: &str) -> [u8; PARAMETER_LEN] {
        let mut raw = [0u8; PARAMETER_LEN];
        let mut buf = TypedBufferMut::new(&mut raw);
        buf.set(&PARAM_PATH, path).unwrap();
        raw
    }

    fn make_effect() -> MatrixImage {
        MatrixImage {
            last_parameters: [0u8; PARAMETER_LEN],
            has_rendered: false,
            last_timestamp_ms: None,
        }
    }

    fn slice_chunk_reader(
        file_bytes: &[u8],
    ) -> impl FnMut(u32, &mut [u8; FILE_CHUNK_SIZE]) -> Result<usize, FileError> + '_ {
        move |offset, chunk| {
            let start = offset as usize;
            if start >= file_bytes.len() {
                return Ok(0);
            }
            let n = (file_bytes.len() - start).min(FILE_CHUNK_SIZE);
            chunk[..n].copy_from_slice(&file_bytes[start..start + n]);
            Ok(n)
        }
    }

    #[test]
    fn stays_idle_while_path_parameter_is_empty() {
        let fixtures = matrix_fixtures(2, 2);
        let mut effect = make_effect();
        let params = [0u8; PARAMETER_LEN];
        let mut pixels = [BLACK; 4];
        let mut reader = |_: u32, _: &mut [u8; FILE_CHUNK_SIZE]| -> Result<usize, FileError> {
            panic!("should not attempt to read file when path is empty");
        };

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0, &mut reader),
            RenderResult::Unchanged
        );
    }

    #[test]
    fn loads_valid_ppm_with_comments_and_renders_once_per_path_change() {
        let fixtures = matrix_fixtures(2, 2);
        let mut effect = make_effect();
        let params = params_with_path("/test.ppm");
        let mut pixels = [BLACK; 4];

        let mut ppm = [0u8; 64];
        let header = b"P6\n# generated test image\n2 2\n255\n";
        let raster = [
            10, 20, 30, // (0, 0)
            40, 50, 60, // (1, 0)
            70, 80, 90, // (0, 1)
            100, 110, 120, // (1, 1)
        ];
        let total_len = header.len() + raster.len();
        ppm[..header.len()].copy_from_slice(header);
        ppm[header.len()..total_len].copy_from_slice(&raster);

        let mut reader = slice_chunk_reader(&ppm[..total_len]);
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0, &mut reader),
            RenderResult::Changed
        );
        assert_eq!(
            pixels,
            [
                RGB8::new(10, 20, 30),
                RGB8::new(40, 50, 60),
                RGB8::new(70, 80, 90),
                RGB8::new(100, 110, 120),
            ]
        );

        // Subsequent render with unchanged parameters does not re-read or re-draw.
        let mut failing_reader = |_: u32, _: &mut [u8; FILE_CHUNK_SIZE]| Err(FileError::OtherError);
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 100, &mut failing_reader),
            RenderResult::Unchanged
        );
    }

    #[test]
    fn streams_multi_chunk_image_across_chunk_boundaries() {
        // 16x12 = 192 pixels = 576 RGB bytes (> 512 byte FILE_CHUNK_SIZE)
        let fixtures = matrix_fixtures(16, 12);
        let mut effect = make_effect();
        let params = params_with_path("/effects/matrix_image/demo-16x12.ppm");
        let mut pixels = [BLACK; 192];

        let header = b"P6\n16 12\n255\n";
        let mut ppm = [0u8; 13 + 576];
        ppm[..header.len()].copy_from_slice(header);
        for i in 0..192 {
            let base = header.len() + i * 3;
            ppm[base] = i as u8;
            ppm[base + 1] = (i as u8).wrapping_mul(3);
            ppm[base + 2] = 255 - (i as u8);
        }

        let mut chunk_calls = 0usize;
        let mut reader = |offset: u32, chunk: &mut [u8; FILE_CHUNK_SIZE]| {
            chunk_calls += 1;
            slice_chunk_reader(&ppm)(offset, chunk)
        };

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0, &mut reader),
            RenderResult::Changed
        );
        assert_eq!(chunk_calls, 2);

        for (i, px) in pixels.iter().enumerate() {
            assert_eq!(
                *px,
                RGB8::new(i as u8, (i as u8).wrapping_mul(3), 255 - (i as u8))
            );
        }
    }

    #[test]
    fn fails_when_image_dimensions_do_not_match_matrix() {
        let fixtures = matrix_fixtures(2, 2);
        let mut effect = make_effect();
        let params = params_with_path("/wrong-size.ppm");
        let mut pixels = [BLACK; 4];

        // 3x2 image on a 2x2 matrix
        let mut ppm = [0u8; 64];
        let header = b"P6\n3 2\n255\n";
        let total_len = header.len() + 3 * 2 * 3;
        ppm[..header.len()].copy_from_slice(header);

        let mut reader = slice_chunk_reader(&ppm[..total_len]);
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0, &mut reader),
            RenderResult::Error
        );
    }

    #[test]
    fn fails_when_pixel_data_is_truncated_or_has_trailing_bytes() {
        let fixtures = matrix_fixtures(2, 2);
        let params = params_with_path("/bad-len.ppm");
        let mut pixels = [BLACK; 4];

        let header = b"P6\n2 2\n255\n";
        let mut ppm = [0u8; 32];
        ppm[..header.len()].copy_from_slice(header);

        // Truncated (only 11 bytes instead of 12)
        let mut effect = make_effect();
        let mut truncated = slice_chunk_reader(&ppm[..header.len() + 11]);
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0, &mut truncated),
            RenderResult::Error
        );

        // Extra trailing byte (13 bytes instead of 12)
        let mut effect = make_effect();
        let mut extra = slice_chunk_reader(&ppm[..header.len() + 13]);
        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0, &mut extra),
            RenderResult::Error
        );
    }

    #[test]
    fn fails_when_file_not_found() {
        let fixtures = matrix_fixtures(2, 2);
        let mut effect = make_effect();
        let params = params_with_path("/missing.ppm");
        let mut pixels = [BLACK; 4];
        let mut reader = |_: u32, _: &mut [u8; FILE_CHUNK_SIZE]| Err(FileError::NotFound);

        assert_eq!(
            effect.render_with(&fixtures, &mut pixels, &params, 0, &mut reader),
            RenderResult::Error
        );
    }
}
