//! Browser file download/upload helpers (disk I/O), independent of any device.

use js_sys::{Array, Uint8Array};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, BlobPropertyBag, File, HtmlAnchorElement, Url};

/// Reads a `File` (e.g. from a file `<input>`) into memory.
pub async fn read_file(file: &File) -> Result<Vec<u8>, String> {
    let buffer = JsFuture::from(file.array_buffer())
        .await
        .map_err(|_| "could not read the selected file".to_string())?;
    Ok(Uint8Array::new(&buffer).to_vec())
}

/// Triggers a browser download of `bytes` as a file named `filename`.
pub fn save_file(filename: &str, bytes: &[u8]) -> Result<(), String> {
    let parts = Array::new();
    parts.push(&Uint8Array::from(bytes));

    let options = BlobPropertyBag::new();
    options.set_type("application/octet-stream");
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options)
        .map_err(|_| "could not create a Blob for download".to_string())?;

    let url = Url::create_object_url_with_blob(&blob)
        .map_err(|_| "could not create a download URL".to_string())?;

    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("no document available")?;
    let anchor: HtmlAnchorElement = document
        .create_element("a")
        .map_err(|_| "could not create a download link".to_string())?
        .unchecked_into();
    anchor.set_href(&url);
    anchor.set_download(filename);
    anchor.click();

    let _ = Url::revoke_object_url(&url);
    Ok(())
}
