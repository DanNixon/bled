//! Adapts a [`SharedFrameAssembler`] and a transport-specific frame sink into the
//! `teeny_rpc::transport::Transport` trait the RPC client needs.

use super::{frame::SharedFrameAssembler, sleep::sleep};
use futures::FutureExt;
use std::time::Duration;
use teeny_rpc::Error;

/// Sends a single already-framed (COBS-encoded, zero-terminated) byte sequence to the
/// device, chunking it as the underlying transport requires.
#[allow(async_fn_in_trait)]
pub trait FrameSink {
    async fn send_frame(&self, frame: &[u8]) -> Result<(), String>;
}

/// A `teeny_rpc` [`Transport`](teeny_rpc::transport::Transport) built from a shared
/// incoming-frame buffer plus a transport-specific [`FrameSink`] for outgoing frames.
pub struct RpcTransport<S: FrameSink> {
    frames: SharedFrameAssembler,
    sink: S,
    scratch: Vec<u8>,
}

impl<S: FrameSink> RpcTransport<S> {
    pub fn new(frames: SharedFrameAssembler, sink: S) -> Self {
        Self {
            frames,
            sink,
            scratch: Vec::new(),
        }
    }
}

impl<S: FrameSink> teeny_rpc::transport::Transport for RpcTransport<S> {
    async fn flush(&mut self, _timeout: Duration) -> Result<usize, Error> {
        Ok(self.frames.flush())
    }

    async fn receive_frame(&mut self, timeout: Duration) -> Result<&mut [u8], Error> {
        futures::select! {
            frame = self.frames.recv_frame().fuse() => {
                self.scratch = frame;
                Ok(&mut self.scratch[..])
            }
            () = sleep(timeout).fuse() => Err(Error::Timeout),
        }
    }

    async fn transmit_frame(&mut self, frame: &[u8]) -> Result<(), Error> {
        self.sink
            .send_frame(frame)
            .await
            .map_err(|_| Error::TransportError)
    }
}
