//! Web Bluetooth transport for BLED's emulated serial GATT service.

use super::{frame::SharedFrameAssembler, rpc::FrameSink};
use js_sys::{Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    BluetoothDevice, BluetoothLeScanFilterInit, BluetoothRemoteGattCharacteristic,
    BluetoothRemoteGattServer, BluetoothRemoteGattService, Event, RequestDeviceOptions,
};

/// Maximum bytes written to a GATT characteristic in a single call.
const WRITE_CHUNK_SIZE: usize = 244;

/// Whether the Web Bluetooth API is available in this browser.
pub fn is_supported() -> bool {
    web_sys::window()
        .and_then(|window| window.navigator().bluetooth())
        .is_some()
}

fn describe_js_error(error: JsValue) -> String {
    error
        .as_string()
        .or_else(|| Reflect::get(&error, &"message".into()).ok()?.as_string())
        .unwrap_or_else(|| "unknown Web Bluetooth error".to_string())
}

/// Asks the user to pick a Bluetooth device advertising `service_uuid`.
pub async fn request_device(service_uuid: &str) -> Result<BluetoothDevice, String> {
    let bluetooth = web_sys::window()
        .and_then(|window| window.navigator().bluetooth())
        .ok_or("Web Bluetooth is not supported in this browser")?;

    let filter = BluetoothLeScanFilterInit::new();
    filter.set_services(&[js_sys::JsString::from(service_uuid)]);
    let options = RequestDeviceOptions::new();
    options.set_filters(&[filter]);

    JsFuture::from(bluetooth.request_device(&options))
        .await
        .map(|device| device.unchecked_into())
        .map_err(describe_js_error)
}

/// Sends frames to the device by writing to its RX characteristic,
/// chunked to the maximum size a single GATT write can carry.
#[derive(Clone)]
pub struct BleFrameSink {
    rx: BluetoothRemoteGattCharacteristic,
}

impl FrameSink for BleFrameSink {
    async fn send_frame(&self, frame: &[u8]) -> Result<(), String> {
        for chunk in frame.chunks(WRITE_CHUNK_SIZE) {
            let promise = self
                .rx
                .write_value_with_response_with_u8_slice(chunk)
                .map_err(describe_js_error)?;
            JsFuture::from(promise).await.map_err(describe_js_error)?;
        }
        Ok(())
    }
}

/// An open connection to BLED's emulated serial GATT service:
/// owns the GATT server and pumps notified bytes into a shared frame buffer for as long as it stays connected.
pub struct BleConnection {
    server: BluetoothRemoteGattServer,
    rx: BluetoothRemoteGattCharacteristic,
    tx: BluetoothRemoteGattCharacteristic,
    frames: SharedFrameAssembler,
    // Keeps the notification listener's closure alive for the connection's lifetime;
    // dropping it would detach the JS callback.
    _on_notify: Closure<dyn FnMut(Event)>,
    // Same for the disconnect listener, once `on_disconnected` has registered one.
    _on_disconnected: Option<Closure<dyn FnMut(Event)>>,
}

impl BleConnection {
    /// Connects to `device`'s GATT server, discovers the emulated serial service and its RX/TX characteristics,
    /// and starts pumping notified bytes in the background.
    pub async fn connect(
        device: &BluetoothDevice,
        service_uuid: &str,
        rx_uuid: &str,
        tx_uuid: &str,
    ) -> Result<Self, String> {
        let gatt = device.gatt().ok_or("Bluetooth device has no GATT server")?;
        let server: BluetoothRemoteGattServer = JsFuture::from(gatt.connect())
            .await
            .map_err(describe_js_error)?
            .unchecked_into();

        let discovered = async {
            let service: BluetoothRemoteGattService =
                JsFuture::from(server.get_primary_service_with_str(service_uuid))
                    .await
                    .map_err(describe_js_error)?
                    .unchecked_into();

            let rx: BluetoothRemoteGattCharacteristic =
                JsFuture::from(service.get_characteristic_with_str(rx_uuid))
                    .await
                    .map_err(describe_js_error)?
                    .unchecked_into();
            let tx: BluetoothRemoteGattCharacteristic =
                JsFuture::from(service.get_characteristic_with_str(tx_uuid))
                    .await
                    .map_err(describe_js_error)?
                    .unchecked_into();

            let frames = SharedFrameAssembler::new();
            let on_notify = {
                let frames = frames.clone();
                let tx = tx.clone();
                Closure::<dyn FnMut(Event)>::new(move |_event: Event| {
                    if let Some(view) = tx.value() {
                        let bytes = Uint8Array::new_with_byte_offset_and_length(
                            &view.buffer(),
                            view.byte_offset() as u32,
                            view.byte_length() as u32,
                        )
                        .to_vec();
                        frames.push(&bytes);
                    }
                })
            };
            tx.add_event_listener_with_callback(
                "characteristicvaluechanged",
                on_notify.as_ref().unchecked_ref(),
            )
            .map_err(describe_js_error)?;

            JsFuture::from(tx.start_notifications())
                .await
                .map_err(describe_js_error)?;

            Ok((rx, tx, frames, on_notify))
        }
        .await;

        match discovered {
            Ok((rx, tx, frames, on_notify)) => Ok(Self {
                server,
                rx,
                tx,
                frames,
                _on_notify: on_notify,
                _on_disconnected: None,
            }),
            Err(error) => {
                // Don't leave the GATT connection open after a failed setup:
                // browsers limit how many GATT connections a page can hold, so a leaked one could block future connects.
                server.disconnect();
                Err(error)
            }
        }
    }

    /// The shared buffer that the background notification pump feeds;
    /// hand this to [`DeviceRpc`](super::super::rpc::DeviceRpc).
    pub fn frames(&self) -> SharedFrameAssembler {
        self.frames.clone()
    }

    /// A [`FrameSink`] for writing frames to the device.
    pub fn sink(&self) -> BleFrameSink {
        BleFrameSink {
            rx: self.rx.clone(),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.server.connected()
    }

    /// Registers `callback` to run when the device's GATT server disconnects,
    /// whether requested via [`Self::disconnect`] or not (e.g. moving out of range).
    /// The connection keeps the listener's closure alive for as long as it lives.
    pub fn on_disconnected(&mut self, callback: impl FnMut() + 'static) {
        let mut callback = callback;
        let closure = Closure::<dyn FnMut(Event)>::new(move |_event: Event| callback());
        let _ = self.server.device().add_event_listener_with_callback(
            "gattserverdisconnected",
            closure.as_ref().unchecked_ref(),
        );
        self._on_disconnected = Some(closure);
    }

    /// Stops notifications and disconnects from the device's GATT server.
    pub async fn disconnect(&self) {
        let _ = JsFuture::from(self.tx.stop_notifications()).await;
        self.server.disconnect();
    }
}
