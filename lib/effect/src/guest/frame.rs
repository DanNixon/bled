use bled_core::RGB8;

/// A view over a three-bytes-per-pixel RGB frame buffer.
pub struct Frame<'a> {
    data: &'a mut [u8],
}

impl<'a> Frame<'a> {
    pub(crate) fn new(data: &'a mut [u8]) -> Self {
        assert!(data.len().is_multiple_of(3));
        Self { data }
    }

    /// View the frame as raw bytes.
    pub fn as_bytes(&self) -> &[u8] {
        self.data
    }

    /// View the frame as mutable raw bytes.
    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        self.data
    }

    /// View the frame as RGB pixels.
    pub fn pixels(&self) -> &[RGB8] {
        bytemuck::cast_slice(self.data)
    }

    /// View the frame as mutable RGB pixels.
    pub fn pixels_mut(&mut self) -> &mut [RGB8] {
        bytemuck::cast_slice_mut(self.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_views_alias_the_byte_buffer() {
        let mut data = [0u8; 6];
        let mut frame = Frame::new(&mut data);
        assert_eq!(frame.as_bytes(), &[0, 0, 0, 0, 0, 0]);
        assert_eq!(frame.pixels().len(), 2);

        frame.pixels_mut()[1] = RGB8::new(0x11, 0x22, 0x33);
        assert_eq!(frame.as_bytes(), &[0, 0, 0, 0x11, 0x22, 0x33]);

        frame.as_bytes_mut()[0] = 0xFF;
        assert_eq!(frame.pixels()[0].r, 0xFF);
    }

    #[test]
    #[should_panic]
    fn rejects_buffers_that_are_not_a_multiple_of_three_bytes() {
        let mut data = [0u8; 4];
        let _frame = Frame::new(&mut data);
    }
}
