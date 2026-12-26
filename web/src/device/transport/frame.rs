//! Byte-stream framing shared by every transport.
//!
//! The wire protocol (`teeny_rpc`) delimits COBS-encoded frames with a trailing zero
//! byte. Transports hand raw, arbitrarily-chunked bytes to [`FrameAssembler`] as they
//! arrive (BLE notifications, Serial reads, ...) and pull complete frames back out.

use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    task::{Poll, Waker},
};

/// Accumulates bytes from a byte stream and extracts zero-delimited frames.
#[derive(Debug, Default)]
pub struct FrameAssembler {
    buffer: VecDeque<u8>,
}

impl FrameAssembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends newly received bytes to the internal buffer.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend(bytes);
    }

    /// Removes and returns the next complete frame (including its trailing zero byte),
    /// if one is fully buffered.
    pub fn take_frame(&mut self) -> Option<Vec<u8>> {
        let delimiter = self.buffer.iter().position(|&b| b == 0)?;
        Some(self.buffer.drain(..=delimiter).collect())
    }

    /// Discards all buffered bytes, returning how many were discarded.
    pub fn flush(&mut self) -> usize {
        let discarded = self.buffer.len();
        self.buffer.clear();
        discarded
    }
}

/// A [`FrameAssembler`] shared between a transport's byte-arrival callback and the
/// async code awaiting complete frames.
#[derive(Debug, Clone, Default)]
pub struct SharedFrameAssembler(Rc<RefCell<SharedFrameAssemblerInner>>);

#[derive(Debug, Default)]
struct SharedFrameAssemblerInner {
    assembler: FrameAssembler,
    waker: Option<Waker>,
}

impl SharedFrameAssembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends newly received bytes and wakes a pending [`Self::recv_frame`] call, if any.
    pub fn push(&self, bytes: &[u8]) {
        let mut inner = self.0.borrow_mut();
        inner.assembler.push(bytes);
        if let Some(waker) = inner.waker.take() {
            waker.wake();
        }
    }

    /// Discards all buffered bytes, returning how many were discarded.
    pub fn flush(&self) -> usize {
        self.0.borrow_mut().assembler.flush()
    }

    /// Resolves with the next complete frame, waiting for more bytes to arrive via
    /// [`Self::push`] if one isn't already buffered.
    pub async fn recv_frame(&self) -> Vec<u8> {
        std::future::poll_fn(|cx| {
            let mut inner = self.0.borrow_mut();
            match inner.assembler.take_frame() {
                Some(frame) => Poll::Ready(frame),
                None => {
                    inner.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::FutureExt;

    #[test]
    fn take_frame_waits_for_a_full_frame() {
        let mut assembler = FrameAssembler::new();
        assembler.push(&[1, 2, 3]);
        assert_eq!(assembler.take_frame(), None);

        assembler.push(&[4, 0]);
        assert_eq!(assembler.take_frame(), Some(vec![1, 2, 3, 4, 0]));
        assert_eq!(assembler.take_frame(), None);
    }

    #[test]
    fn take_frame_returns_one_frame_at_a_time() {
        let mut assembler = FrameAssembler::new();
        assembler.push(&[1, 0, 2, 3, 0, 4]);

        assert_eq!(assembler.take_frame(), Some(vec![1, 0]));
        assert_eq!(assembler.take_frame(), Some(vec![2, 3, 0]));
        assert_eq!(assembler.take_frame(), None);
    }

    #[test]
    fn flush_discards_buffered_bytes_and_reports_the_count() {
        let mut assembler = FrameAssembler::new();
        assembler.push(&[1, 2, 3]);
        assert_eq!(assembler.flush(), 3);
        assert_eq!(assembler.take_frame(), None);
        assert_eq!(assembler.flush(), 0);
    }

    #[test]
    fn shared_recv_frame_resolves_immediately_if_already_buffered() {
        let shared = SharedFrameAssembler::new();
        shared.push(&[1, 2, 0]);

        let frame = shared.recv_frame().now_or_never();
        assert_eq!(frame, Some(vec![1, 2, 0]));
    }

    #[test]
    fn shared_recv_frame_is_pending_until_a_frame_completes() {
        let shared = SharedFrameAssembler::new();
        shared.push(&[1, 2]);

        // No frame yet: polling resolves to nothing rather than blocking.
        assert_eq!(shared.clone().recv_frame().now_or_never(), None);
    }

    #[test]
    fn shared_push_wakes_a_pending_waiter() {
        let shared = SharedFrameAssembler::new();
        let mut recv = Box::pin(shared.recv_frame());

        assert!(recv.as_mut().now_or_never().is_none());
        shared.push(&[9, 0]);
        assert_eq!(recv.as_mut().now_or_never(), Some(vec![9, 0]));
    }

    #[test]
    fn shared_flush_discards_buffered_bytes() {
        let shared = SharedFrameAssembler::new();
        shared.push(&[1, 2, 3]);
        assert_eq!(shared.flush(), 3);
        assert_eq!(shared.recv_frame().now_or_never(), None);
    }
}
