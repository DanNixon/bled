//! Typed RPC operations against a connected device, built on [`transport::rpc`](super::transport::rpc).

use super::transport::{
    frame::SharedFrameAssembler,
    rpc::{FrameSink, RpcTransport},
};
use bled_core::{
    PathString,
    api::{
        ActivePlaylistInfo, ApiError, Chunk, DeviceInfo, DirEntry, EffectStatus,
        LedBufferInformation, MAX_CHUNK_SIZE, RPC_ACK_TIMEOUT, RPC_CHANNEL_ID, RPC_FRAME_BUF_LEN,
        RPC_LOAD_TIMEOUT, RPC_RESPONSE_TIMEOUT, Request, Response,
    },
};
use std::time::Duration;

type Client<S> =
    teeny_rpc::Client<RpcTransport<S>, Request, Response, RPC_CHANNEL_ID, RPC_FRAME_BUF_LEN>;

/// Error from a device RPC call.
#[derive(Debug, PartialEq, Eq)]
pub enum RpcError {
    /// The transport or wire protocol failed (timeout, corrupt frame, disconnection, ...).
    Transport(teeny_rpc::Error),
    /// The device rejected the request with a well-formed API error.
    Api(ApiError),
    /// The device returned a response of an unexpected type for the request sent.
    UnexpectedResponse,
    /// An argument could not be encoded for the wire protocol (e.g. a path or chunk too long).
    InvalidArgument(&'static str),
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(error) => write!(f, "RPC failed: {error}"),
            Self::Api(error) => write!(f, "device API error: {error:?}"),
            Self::UnexpectedResponse => write!(f, "unexpected RPC response"),
            Self::InvalidArgument(message) => write!(f, "{message}"),
        }
    }
}

fn path(path: &str) -> Result<PathString, RpcError> {
    if path.is_empty() {
        return Err(RpcError::InvalidArgument("remote path cannot be empty"));
    }
    path.try_into()
        .map_err(|_| RpcError::InvalidArgument("remote path exceeds the maximum length"))
}

fn chunk(bytes: &[u8]) -> Result<Chunk, RpcError> {
    if bytes.len() > MAX_CHUNK_SIZE {
        return Err(RpcError::InvalidArgument(
            "data chunk exceeds the maximum RPC chunk size",
        ));
    }
    bytes
        .try_into()
        .map_err(|_| RpcError::InvalidArgument("data chunk exceeds the maximum RPC chunk size"))
}

/// Typed RPC client for one connected device.
pub struct DeviceRpc<S: FrameSink> {
    client: Client<S>,
}

impl<S: FrameSink> DeviceRpc<S> {
    pub fn new(frames: SharedFrameAssembler, sink: S) -> Self {
        Self {
            client: Client::new(RpcTransport::new(frames, sink), RPC_ACK_TIMEOUT),
        }
    }

    async fn call(&mut self, request: Request, timeout: Duration) -> Result<Response, RpcError> {
        match self
            .client
            .call(request, timeout)
            .await
            .map_err(RpcError::Transport)?
        {
            Response::Error(error) => Err(RpcError::Api(error)),
            response => Ok(response),
        }
    }

    async fn expect_ok(&mut self, request: Request, timeout: Duration) -> Result<(), RpcError> {
        match self.call(request, timeout).await? {
            Response::Ok => Ok(()),
            _ => Err(RpcError::UnexpectedResponse),
        }
    }

    async fn expect_size(&mut self, request: Request, timeout: Duration) -> Result<u64, RpcError> {
        match self.call(request, timeout).await? {
            Response::Size(size) => Ok(size),
            _ => Err(RpcError::UnexpectedResponse),
        }
    }

    async fn expect_data(
        &mut self,
        request: Request,
        timeout: Duration,
    ) -> Result<Vec<u8>, RpcError> {
        match self.call(request, timeout).await? {
            Response::Data(bytes) => Ok(bytes.to_vec()),
            _ => Err(RpcError::UnexpectedResponse),
        }
    }

    pub async fn read_device_info(&mut self) -> Result<DeviceInfo, RpcError> {
        match self
            .call(Request::GetDeviceInfo, RPC_RESPONSE_TIMEOUT)
            .await?
        {
            Response::DeviceInfo(info) => Ok(info),
            _ => Err(RpcError::UnexpectedResponse),
        }
    }

    pub async fn reboot(&mut self) -> Result<(), RpcError> {
        self.expect_ok(Request::Reboot, RPC_RESPONSE_TIMEOUT).await
    }

    pub async fn fixtures_stat(&mut self) -> Result<u64, RpcError> {
        self.expect_size(Request::FixturesStat, RPC_RESPONSE_TIMEOUT)
            .await
    }

    pub async fn fixtures_read(&mut self, offset: u32, length: u32) -> Result<Vec<u8>, RpcError> {
        self.expect_data(
            Request::FixturesRead { offset, length },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn fixtures_reload(&mut self) -> Result<(), RpcError> {
        self.expect_ok(Request::FixturesReload, RPC_LOAD_TIMEOUT)
            .await
    }

    pub async fn commit(&mut self) -> Result<(), RpcError> {
        self.expect_ok(Request::Commit, RPC_RESPONSE_TIMEOUT).await
    }

    pub async fn file_stat(&mut self, file_path: &str) -> Result<u64, RpcError> {
        self.expect_size(
            Request::FileStat {
                path: path(file_path)?,
            },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn file_read(
        &mut self,
        file_path: &str,
        offset: u32,
        length: u32,
    ) -> Result<Vec<u8>, RpcError> {
        self.expect_data(
            Request::FileRead {
                path: path(file_path)?,
                offset,
                length,
            },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn file_write(
        &mut self,
        file_path: &str,
        offset: u32,
        bytes: &[u8],
    ) -> Result<(), RpcError> {
        self.expect_ok(
            Request::FileWrite {
                path: path(file_path)?,
                offset,
                data: chunk(bytes)?,
            },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn file_create(&mut self, file_path: &str, size: u32) -> Result<(), RpcError> {
        self.expect_ok(
            Request::FileCreate {
                path: path(file_path)?,
                size,
            },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn file_delete(&mut self, file_path: &str) -> Result<(), RpcError> {
        self.expect_ok(
            Request::FileDelete {
                path: path(file_path)?,
            },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn read_dir_entry(
        &mut self,
        dir_path: &str,
        index: u32,
    ) -> Result<Option<DirEntry>, RpcError> {
        match self
            .call(
                Request::ReadDirEntry {
                    path: path(dir_path)?,
                    index,
                },
                RPC_RESPONSE_TIMEOUT,
            )
            .await?
        {
            Response::DirEntry(entry) => Ok(entry),
            _ => Err(RpcError::UnexpectedResponse),
        }
    }

    pub async fn led_buffer_info(&mut self) -> Result<LedBufferInformation, RpcError> {
        match self
            .call(Request::LedBufferInfo, RPC_RESPONSE_TIMEOUT)
            .await?
        {
            Response::LedBufferInfo(info) => Ok(info),
            _ => Err(RpcError::UnexpectedResponse),
        }
    }

    pub async fn led_buffer_read(&mut self, offset: u32, length: u32) -> Result<Vec<u8>, RpcError> {
        self.expect_data(
            Request::LedBufferRead { offset, length },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn led_buffer_write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), RpcError> {
        self.expect_ok(
            Request::LedBufferWrite {
                offset,
                data: chunk(bytes)?,
            },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn get_active_effect(&mut self) -> Result<Option<PathString>, RpcError> {
        match self
            .call(Request::GetActiveEffect, RPC_RESPONSE_TIMEOUT)
            .await?
        {
            Response::ActiveEffect(path) => Ok(path),
            _ => Err(RpcError::UnexpectedResponse),
        }
    }

    pub async fn get_effect_status(&mut self) -> Result<EffectStatus, RpcError> {
        match self
            .call(Request::GetEffectStatus, RPC_RESPONSE_TIMEOUT)
            .await?
        {
            Response::EffectStatus(status) => Ok(status),
            _ => Err(RpcError::UnexpectedResponse),
        }
    }

    pub async fn set_active_effect(&mut self, effect_path: Option<&str>) -> Result<(), RpcError> {
        let effect_path = effect_path.map(path).transpose()?;
        self.expect_ok(
            Request::SetActiveEffect { path: effect_path },
            RPC_LOAD_TIMEOUT,
        )
        .await
    }

    pub async fn effect_manifest_stat(&mut self) -> Result<u64, RpcError> {
        self.expect_size(Request::EffectManifestStat, RPC_RESPONSE_TIMEOUT)
            .await
    }

    pub async fn effect_manifest_read(
        &mut self,
        offset: u32,
        length: u32,
    ) -> Result<Vec<u8>, RpcError> {
        self.expect_data(
            Request::EffectManifestRead { offset, length },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn effect_command_stat(&mut self) -> Result<u64, RpcError> {
        self.expect_size(Request::EffectCommandStat, RPC_RESPONSE_TIMEOUT)
            .await
    }

    pub async fn effect_command_read(&mut self) -> Result<Vec<u8>, RpcError> {
        self.expect_data(Request::EffectCommandRead, RPC_RESPONSE_TIMEOUT)
            .await
    }

    pub async fn effect_command_write(&mut self, bytes: &[u8]) -> Result<(), RpcError> {
        self.expect_ok(
            Request::EffectCommandWrite {
                data: chunk(bytes)?,
            },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn effect_parameter_stat(&mut self) -> Result<u64, RpcError> {
        self.expect_size(Request::EffectParameterStat, RPC_RESPONSE_TIMEOUT)
            .await
    }

    pub async fn effect_parameter_read(&mut self) -> Result<Vec<u8>, RpcError> {
        self.expect_data(Request::EffectParameterRead, RPC_RESPONSE_TIMEOUT)
            .await
    }

    pub async fn effect_parameter_write(&mut self, bytes: &[u8]) -> Result<(), RpcError> {
        self.expect_ok(
            Request::EffectParameterWrite {
                data: chunk(bytes)?,
            },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }

    pub async fn get_active_playlist(&mut self) -> Result<Option<ActivePlaylistInfo>, RpcError> {
        match self
            .call(Request::GetActivePlaylist, RPC_RESPONSE_TIMEOUT)
            .await?
        {
            Response::ActivePlaylist(info) => Ok(info),
            _ => Err(RpcError::UnexpectedResponse),
        }
    }

    pub async fn set_active_playlist(
        &mut self,
        playlist_path: Option<&str>,
    ) -> Result<(), RpcError> {
        let playlist_path = playlist_path.map(path).transpose()?;
        self.expect_ok(
            Request::SetActivePlaylist {
                path: playlist_path,
            },
            RPC_LOAD_TIMEOUT,
        )
        .await
    }

    pub async fn playlist_stat(&mut self) -> Result<u64, RpcError> {
        self.expect_size(Request::PlaylistStat, RPC_RESPONSE_TIMEOUT)
            .await
    }

    pub async fn playlist_read(&mut self, offset: u32, length: u32) -> Result<Vec<u8>, RpcError> {
        self.expect_data(
            Request::PlaylistRead { offset, length },
            RPC_RESPONSE_TIMEOUT,
        )
        .await
    }
}

/// Reads `size` bytes by repeatedly calling `read_chunk(offset, length)`, each call
/// returning up to [`MAX_CHUNK_SIZE`] bytes, until `size` bytes have been collected or a
/// short read signals the end of the data.
pub async fn read_in_chunks<F>(size: u64, mut read_chunk: F) -> Result<Vec<u8>, RpcError>
where
    F: AsyncFnMut(u32, u32) -> Result<Vec<u8>, RpcError>,
{
    let total = u32::try_from(size)
        .map_err(|_| RpcError::InvalidArgument("response is too large for the RPC protocol"))?;
    let max_chunk = u32::try_from(MAX_CHUNK_SIZE).expect("MAX_CHUNK_SIZE fits in a u32");

    let mut bytes = Vec::with_capacity(total as usize);
    let mut offset = 0u32;
    while offset < total {
        let wanted = max_chunk.min(total - offset);
        let chunk = read_chunk(offset, wanted).await?;
        if chunk.is_empty() {
            break;
        }
        let take = chunk.len().min((total - offset) as usize);
        bytes.extend_from_slice(&chunk[..take]);
        offset += take as u32;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_rejects_an_empty_string() {
        assert_eq!(
            path(""),
            Err(RpcError::InvalidArgument("remote path cannot be empty"))
        );
    }

    #[test]
    fn path_accepts_a_valid_path() {
        assert_eq!(
            path("/effects/demo.wasm").unwrap().as_str(),
            "/effects/demo.wasm"
        );
    }

    #[test]
    fn path_rejects_an_overlong_path() {
        let too_long = format!("/{}", "a".repeat(bled_core::api::MAX_PATH_LEN));
        assert!(path(&too_long).is_err());
    }

    #[test]
    fn chunk_accepts_data_up_to_the_limit() {
        let bytes = vec![1u8; MAX_CHUNK_SIZE];
        assert_eq!(chunk(&bytes).unwrap().as_slice(), bytes.as_slice());
    }

    #[test]
    fn chunk_rejects_data_over_the_limit() {
        let bytes = vec![0u8; MAX_CHUNK_SIZE + 1];
        assert!(chunk(&bytes).is_err());
    }

    #[test]
    fn read_in_chunks_reassembles_data_spanning_multiple_chunks() {
        let data: Vec<u8> = (0..(MAX_CHUNK_SIZE * 2 + 10) as u32)
            .map(|n| (n % 256) as u8)
            .collect();
        let source = data.clone();

        let result = futures::executor::block_on(read_in_chunks(
            data.len() as u64,
            async move |offset, length| {
                let start = offset as usize;
                let end = (start + length as usize).min(source.len());
                Ok(source[start..end].to_vec())
            },
        ))
        .unwrap();

        assert_eq!(result, data);
    }

    #[test]
    fn read_in_chunks_stops_early_on_a_short_read() {
        // The device reports a larger size than it actually delivers.
        let result = futures::executor::block_on(read_in_chunks(1000, async |offset, _length| {
            if offset == 0 {
                Ok(vec![1, 2, 3])
            } else {
                Ok(Vec::new())
            }
        }))
        .unwrap();

        assert_eq!(result, vec![1, 2, 3]);
    }

    #[test]
    fn read_in_chunks_propagates_errors() {
        let result = futures::executor::block_on(read_in_chunks(10, async |_offset, _length| {
            Err(RpcError::UnexpectedResponse)
        }));

        assert_eq!(result, Err(RpcError::UnexpectedResponse));
    }
}
