//! Byte-stream framing shared by every transport.
//!
//! The wire protocol (`teeny_rpc`) delimits COBS-encoded frames with a trailing zero byte.
//! Transports hand raw, arbitrarily-chunked bytes to [`FrameAssembler`] as they arrive (BLE notifications, Serial reads, ...)
//! and pull complete frames back out.

use bled_core::api::RPC_FRAME_BUF_LEN;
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
    ///
    /// The protocol caps frames at [`RPC_FRAME_BUF_LEN`] bytes (the firmware rejects longer ones),
    /// so a run of bytes with no delimiter inside that window can never form a valid frame:
    /// it is discarded wholesale, which also resyncs the stream after corruption
    /// and keeps a misbehaving device from growing the buffer without bound.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend(bytes);
        if self.buffer.len() > RPC_FRAME_BUF_LEN
            && self
                .buffer
                .iter()
                .take(RPC_FRAME_BUF_LEN)
                .position(|&byte| byte == 0)
                .is_none()
        {
            self.buffer.clear();
        }
    }

    /// Removes and returns the next complete frame (including its trailing zero byte), if one is fully buffered.
    pub fn take_frame(&mut self) -> Option<Vec<u8>> {
        loop {
            let delimiter = self.buffer.iter().position(|&byte| byte == 0)?;
            if delimiter < RPC_FRAME_BUF_LEN {
                return Some(self.buffer.drain(..=delimiter).collect());
            }
            // Defensive: `push` discards runs longer than the protocol maximum,
            // so this only triggers if that invariant is ever broken.
            // A frame too long to decode can never become valid,
            // so drop it (up to and including its delimiter) and resync on the next frame.
            self.buffer.drain(..=delimiter);
        }
    }

    /// Discards all buffered bytes, returning how many were discarded.
    pub fn flush(&mut self) -> usize {
        let discarded = self.buffer.len();
        self.buffer.clear();
        discarded
    }
}

/// A [`FrameAssembler`] shared between a transport's byte-arrival callback and the async code awaiting complete frames.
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

    /// Resolves with the next complete frame, waiting for more bytes to arrive via [`Self::push`] if one isn't already buffered.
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
    fn push_discards_a_run_longer_than_the_maximum_frame() {
        let mut assembler = FrameAssembler::new();
        assembler.push(&[0xFF; RPC_FRAME_BUF_LEN + 1]);
        assert_eq!(assembler.take_frame(), None);

        // The stream resyncs on the next complete frame.
        assembler.push(&[1, 2, 0]);
        assert_eq!(assembler.take_frame(), Some(vec![1, 2, 0]));
    }

    #[test]
    fn push_keeps_a_frame_at_the_maximum_length() {
        let mut assembler = FrameAssembler::new();
        let mut frame = vec![0xAA; RPC_FRAME_BUF_LEN - 1];
        frame.push(0);
        assembler.push(&frame);
        assert_eq!(assembler.take_frame(), Some(frame));
    }

    #[test]
    fn push_keeps_buffering_while_a_complete_frame_is_within_the_maximum() {
        let mut assembler = FrameAssembler::new();
        let mut first = vec![0xAA; 100];
        first.push(0);
        assembler.push(&first);
        // Pushing past the buffer's capacity,
        // but the first frame's delimiter is still within the maximum-frame-length window,
        // so the complete frame must survive.
        assembler.push(&[0xFF; RPC_FRAME_BUF_LEN]);
        assert_eq!(assembler.take_frame(), Some(first));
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
