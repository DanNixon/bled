//! A `setTimeout`-based delay future, used for short bounded waits:
//! the RPC client's timeout for a frame to arrive, and the registry retrying a momentarily busy device borrow.

use std::time::Duration;

/// Resolves after `duration` has elapsed, using the browser's `setTimeout`.
pub async fn sleep(duration: Duration) {
    let ms = duration.as_millis().min(u128::from(i32::MAX as u32)) as i32;
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let window = web_sys::window().expect("sleep() requires a browser window");
        window
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms)
            .expect("setTimeout failed");
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}
