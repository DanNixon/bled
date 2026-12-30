use super::Frame;
use bled_core::{
    RGB8,
    config::Fixtures,
    effect::{
        TypedBuffer, TypedBufferMut,
        abi::{FILE_CHUNK_SIZE, import::FileError},
    },
};

/// Buffers and state made available to an effect while it runs.
pub struct Context<'a> {
    fixtures: &'a Fixtures,
    frame: Frame<'a>,
    command: &'a mut [u8],
    parameters: &'a mut [u8],
}

impl<'a> Context<'a> {
    /// Create a new effect execution context over the given buffers.
    pub fn new(
        fixtures: &'a Fixtures,
        frame: &'a mut [u8],
        command: &'a mut [u8],
        parameters: &'a mut [u8],
    ) -> Self {
        Self {
            fixtures,
            frame: Frame::new(frame),
            command,
            parameters,
        }
    }

    /// Create a new effect execution context over a slice of [`RGB8`] pixels.
    pub fn from_pixels(
        fixtures: &'a Fixtures,
        pixels: &'a mut [RGB8],
        command: &'a mut [u8],
        parameters: &'a mut [u8],
    ) -> Self {
        Self::new(
            fixtures,
            bytemuck::cast_slice_mut(pixels),
            command,
            parameters,
        )
    }

    /// Read the device's fixture configuration.
    pub fn fixtures(&self) -> &'a Fixtures {
        self.fixtures
    }

    /// Read the effect's output frame.
    pub fn frame(&self) -> &Frame<'a> {
        &self.frame
    }

    /// Mutate the effect's output frame.
    pub fn frame_mut(&mut self) -> &mut Frame<'a> {
        &mut self.frame
    }

    /// Read the effect's command buffer.
    pub fn command(&self) -> TypedBuffer<'_> {
        TypedBuffer::new(self.command)
    }

    /// Mutate the effect's command buffer.
    pub fn command_mut(&mut self) -> TypedBufferMut<'_> {
        TypedBufferMut::new(self.command)
    }

    /// Read the effect's parameter buffer.
    pub fn parameters(&self) -> TypedBuffer<'_> {
        TypedBuffer::new(self.parameters)
    }

    /// Mutate the effect's parameter buffer.
    pub fn parameters_mut(&mut self) -> TypedBufferMut<'_> {
        TypedBufferMut::new(self.parameters)
    }

    /// Return 64 bits of entropy from the host.
    pub fn entropy_u64(&self) -> u64 {
        super::runtime::entropy_u64()
    }

    /// Fill a byte array with entropy by chaining 64-bit calls to the host.
    pub fn entropy<const N: usize>(&self) -> [u8; N] {
        let mut buf = [0u8; N];
        for chunk in buf.chunks_mut(8) {
            let bytes = self.entropy_u64().to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
        buf
    }

    /// Read up to [`FILE_CHUNK_SIZE`] bytes from a file on the SD card starting at `offset`.
    ///
    /// Returns the number of bytes written to `buf` (`0` at or past EOF).
    pub fn read_file_chunk(
        &self,
        path: &str,
        offset: u32,
        buf: &mut [u8; FILE_CHUNK_SIZE],
    ) -> Result<usize, FileError> {
        read_file_chunk(path, offset, buf)
    }

    /// Read an entire file from `path` on the SD card into `out` in chunks.
    ///
    /// Returns the total number of bytes read, or [`FileError::InvalidArgument`] if the file is
    /// larger than `out`.
    pub fn read_file(&self, path: &str, out: &mut [u8]) -> Result<usize, FileError> {
        read_file(path, out)
    }
}

/// Read up to [`FILE_CHUNK_SIZE`] bytes from a file on the SD card starting at `offset`.
///
/// Returns the number of bytes written to `buf` (`0` at or past EOF).
pub fn read_file_chunk(
    path: &str,
    offset: u32,
    buf: &mut [u8; FILE_CHUNK_SIZE],
) -> Result<usize, FileError> {
    super::runtime::read_file_chunk(path, offset, buf)
}

/// Read an entire file from `path` on the SD card into `out` in chunks.
///
/// Returns the total number of bytes read, or [`FileError::InvalidArgument`] if the file is
/// larger than `out`.
pub fn read_file(path: &str, out: &mut [u8]) -> Result<usize, FileError> {
    read_file_with(out, |offset, chunk| read_file_chunk(path, offset, chunk))
}

pub(crate) fn read_file_with(
    out: &mut [u8],
    mut read_chunk: impl FnMut(u32, &mut [u8; FILE_CHUNK_SIZE]) -> Result<usize, FileError>,
) -> Result<usize, FileError> {
    let mut chunk = [0u8; FILE_CHUNK_SIZE];
    let mut total = 0usize;

    loop {
        let offset = u32::try_from(total).map_err(|_| FileError::InvalidArgument)?;
        let n = read_chunk(offset, &mut chunk)?;
        if n == 0 {
            return Ok(total);
        }
        if n > FILE_CHUNK_SIZE {
            return Err(FileError::OtherError);
        }
        let end = total
            .checked_add(n)
            .filter(|&end| end <= out.len())
            .ok_or(FileError::InvalidArgument)?;
        out[total..end].copy_from_slice(&chunk[..n]);
        total = end;
        if n < FILE_CHUNK_SIZE {
            return Ok(total);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slice_reader(
        source: &[u8],
    ) -> impl FnMut(u32, &mut [u8; FILE_CHUNK_SIZE]) -> Result<usize, FileError> + '_ {
        move |offset, chunk| {
            let start = offset as usize;
            if start >= source.len() {
                return Ok(0);
            }
            let n = (source.len() - start).min(FILE_CHUNK_SIZE);
            chunk[..n].copy_from_slice(&source[start..start + n]);
            Ok(n)
        }
    }

    #[test]
    fn reads_multi_chunk_file_to_completion() {
        let mut source = [0u8; FILE_CHUNK_SIZE * 2 + 37];
        for (i, byte) in source.iter_mut().enumerate() {
            *byte = (i % 251) as u8;
        }

        let mut out = [0u8; FILE_CHUNK_SIZE * 3];
        let len = read_file_with(&mut out, slice_reader(&source)).unwrap();
        assert_eq!(len, source.len());
        assert_eq!(&out[..len], &source[..]);
    }

    #[test]
    fn reads_exact_multiple_of_chunk_size() {
        let source = [0xABu8; FILE_CHUNK_SIZE * 2];
        let mut out = [0u8; FILE_CHUNK_SIZE * 2];
        let len = read_file_with(&mut out, slice_reader(&source)).unwrap();
        assert_eq!(len, source.len());
        assert_eq!(&out[..len], &source[..]);
    }

    #[test]
    fn rejects_file_larger_than_destination_buffer() {
        let source = [0xCDu8; FILE_CHUNK_SIZE + 1];
        let mut out = [0u8; FILE_CHUNK_SIZE];
        assert_eq!(
            read_file_with(&mut out, slice_reader(&source)),
            Err(FileError::InvalidArgument)
        );
    }

    #[test]
    fn validates_path_arguments_before_host_call() {
        let mut buf = [0u8; FILE_CHUNK_SIZE];
        assert_eq!(
            super::super::runtime::read_file_chunk("", 0, &mut buf),
            Err(FileError::InvalidArgument)
        );
        let too_long = "a".repeat(bled_core::api::MAX_PATH_LEN + 1);
        assert_eq!(
            super::super::runtime::read_file_chunk(&too_long, 0, &mut buf),
            Err(FileError::InvalidArgument)
        );
    }
}
