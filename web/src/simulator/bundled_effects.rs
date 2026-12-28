//! Fetches the pre-built effects bundle into the simulator's virtual filesystem,
//! so the simulator can run the same bundled effects as a real device without any uploads.
//!
//! The bundle is built alongside the web UI by `just -f effects/Justfile dist`,
//! which copies `effects/dist` into `web/effects` (picked up by Trunk's `copy-dir` asset)
//! and writes `manifest.json` listing every file's path relative to it,
//! since static hosts like GitHub Pages don't expose directory listings.

use super::{effect_host::SharedFiles, path};
use futures::future::try_join_all;
use gloo_net::http::Request;

const MANIFEST_PATH: &str = "effects/manifest.json";

/// Downloads every file listed in `effects/manifest.json` (resolved relative to the page, so this keeps working when served from a subpath)
/// and inserts it into `files` under `/effects/<relative path>`.
///
/// Returns the number of files loaded.
/// Any failure (most commonly: the bundle was never built) is reported as an `Err` but is never fatal to the caller:
/// the simulator works fine with uploaded effects alone.
pub async fn preload(files: &SharedFiles) -> Result<usize, String> {
    let manifest = get(MANIFEST_PATH).await?;
    let relative_paths: Vec<String> = manifest
        .json()
        .await
        .map_err(|error| format!("failed to parse \"{MANIFEST_PATH}\": {error}"))?;

    let downloads = relative_paths
        .iter()
        .map(|relative_path| async move {
            let bytes = get(&format!("effects/{relative_path}"))
                .await?
                .binary()
                .await
                .map_err(|error| format!("failed to read \"{relative_path}\": {error}"))?;
            Ok::<_, String>((path::normalize(&format!("/effects/{relative_path}")), bytes))
        })
        .collect::<Vec<_>>();

    let downloaded = try_join_all(downloads).await?;
    let count = downloaded.len();
    let mut files = files.borrow_mut();
    for (path, bytes) in downloaded {
        files.insert(path, bytes);
    }
    Ok(count)
}

async fn get(url: &str) -> Result<gloo_net::http::Response, String> {
    let response = Request::get(url)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.ok() {
        return Err(format!("HTTP {} fetching \"{url}\"", response.status()));
    }
    Ok(response)
}
