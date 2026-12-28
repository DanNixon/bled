//! USB CDC transport using the Web Serial API.

use super::{frame::SharedFrameAssembler, rpc::FrameSink};
use js_sys::{Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    Event, ReadableStreamDefaultReader, SerialOptions, SerialOutputSignals, SerialPort,
    SerialPortFilter, SerialPortRequestOptions, WritableStreamDefaultWriter,
};

const BAUD_RATE: u32 = 115_200;

/// Whether the Web Serial API is available in this browser, in this secure context.
///
/// Web Serial requires both a supporting browser and a secure context (HTTPS or localhost).
pub fn is_supported() -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    window.is_secure_context()
        && Reflect::get(&window.navigator(), &"serial".into())
            .map(|value| !value.is_undefined())
            .unwrap_or(false)
}

fn describe_js_error(error: JsValue) -> String {
    error
        .as_string()
        .or_else(|| Reflect::get(&error, &"message".into()).ok()?.as_string())
        .unwrap_or_else(|| "unknown Web Serial error".to_string())
}

/// Asks the user to pick a serial port matching BLED's USB vendor/product ID.
pub async fn request_port(usb_vid: u16, usb_pid: u16) -> Result<SerialPort, String> {
    let window = web_sys::window().ok_or("Web Serial requires a browser window")?;
    let serial = window.navigator().serial();

    let filter = SerialPortFilter::new();
    filter.set_usb_vendor_id(usb_vid);
    filter.set_usb_product_id(usb_pid);
    let options = SerialPortRequestOptions::new();
    options.set_filters(&[filter]);

    JsFuture::from(serial.request_port_with_options(&options))
        .await
        .map(|port| port.unchecked_into())
        .map_err(describe_js_error)
}

/// Sends frames to the device over a Web Serial writable stream.
/// Serial, unlike BLE GATT characteristics, has no per-write size limit, so frames are sent whole.
#[derive(Clone)]
pub struct SerialFrameSink {
    writer: WritableStreamDefaultWriter,
}

impl FrameSink for SerialFrameSink {
    async fn send_frame(&self, frame: &[u8]) -> Result<(), String> {
        let chunk = Uint8Array::from(frame);
        JsFuture::from(self.writer.write_with_chunk(&chunk))
            .await
            .map(|_| ())
            .map_err(describe_js_error)
    }
}

/// An open USB CDC connection:
/// owns the port and pumps incoming bytes into a shared frame buffer for as long as the port stays open.
pub struct SerialConnection {
    port: SerialPort,
    reader: ReadableStreamDefaultReader,
    writer: WritableStreamDefaultWriter,
    frames: SharedFrameAssembler,
    // Keeps the disconnect listener's closure alive for the connection's lifetime;
    // dropping it would detach the JS callback.
    _on_disconnect: Option<Closure<dyn FnMut(Event)>>,
}

impl SerialConnection {
    /// Opens `port`, asserts DTR, and starts pumping incoming bytes in the background.
    pub async fn open(port: SerialPort) -> Result<Self, String> {
        let options = SerialOptions::new(BAUD_RATE);
        JsFuture::from(port.open(&options))
            .await
            .map_err(describe_js_error)?;

        let setup = async {
            let signals = SerialOutputSignals::new();
            signals.set_data_terminal_ready(true);
            JsFuture::from(port.set_signals_with_signals(&signals))
                .await
                .map_err(describe_js_error)?;

            let reader: ReadableStreamDefaultReader = port.readable().get_reader().unchecked_into();
            let writer = port.writable().get_writer().map_err(describe_js_error)?;

            let frames = SharedFrameAssembler::new();
            spawn_read_pump(reader.clone(), frames.clone());

            Ok((reader, writer, frames))
        }
        .await;

        match setup {
            Ok((reader, writer, frames)) => Ok(Self {
                port,
                reader,
                writer,
                frames,
                _on_disconnect: None,
            }),
            Err(error) => {
                // Don't leave the port open after a failed setup:
                // an open port keeps the browser's port-in-use state and blocks reconnects.
                let _ = JsFuture::from(port.close()).await;
                Err(error)
            }
        }
    }

    /// The shared buffer that the background read pump feeds;
    /// hand this to [`DeviceRpc`](super::super::rpc::DeviceRpc).
    pub fn frames(&self) -> SharedFrameAssembler {
        self.frames.clone()
    }

    /// A [`FrameSink`] for writing frames to the device.
    pub fn sink(&self) -> SerialFrameSink {
        SerialFrameSink {
            writer: self.writer.clone(),
        }
    }

    /// Registers `callback` to run when the port disconnects on its own (e.g. the USB cable being unplugged).
    /// The connection keeps the listener's closure alive for as long as it lives.
    pub fn on_disconnect(&mut self, callback: impl FnMut() + 'static) {
        let mut callback = callback;
        let closure = Closure::<dyn FnMut(Event)>::new(move |_event: Event| callback());
        let _ = self
            .port
            .add_event_listener_with_callback("disconnect", closure.as_ref().unchecked_ref());
        self._on_disconnect = Some(closure);
    }

    /// Deasserts DTR, stops the read pump, and closes the port.
    pub async fn disconnect(&self) {
        let signals = SerialOutputSignals::new();
        signals.set_data_terminal_ready(false);
        let _ = JsFuture::from(self.port.set_signals_with_signals(&signals)).await;

        let _ = JsFuture::from(self.reader.cancel()).await;
        self.reader.release_lock();

        let _ = JsFuture::from(self.writer.close()).await;
        self.writer.release_lock();

        let _ = JsFuture::from(self.port.close()).await;
    }
}

/// Reads from `reader` until the stream ends or errors, pushing every chunk into `frames`.
fn spawn_read_pump(reader: ReadableStreamDefaultReader, frames: SharedFrameAssembler) {
    wasm_bindgen_futures::spawn_local(async move {
        loop {
            let result = match JsFuture::from(reader.read()).await {
                Ok(result) => result,
                Err(_) => break,
            };

            let done = Reflect::get(&result, &"done".into())
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if done {
                break;
            }

            if let Ok(value) = Reflect::get(&result, &"value".into())
                && let Ok(bytes) = value.dyn_into::<Uint8Array>()
            {
                frames.push(&bytes.to_vec());
            }
        }
    });
}
