#[cfg(feature = "_bq25895")]
pub(crate) mod bq25895;

use bled_core::power_management::BatteryStatusResponse;

#[cfg(feature = "_bq25895")]
use bled_core::power_management::BatteryStatus;
#[cfg(feature = "_bq25895")]
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, mutex::Mutex};

/// The most recent battery status reported by the BQ25895, if a reading
/// has succeeded.
#[cfg(feature = "_bq25895")]
static BATTERY_STATUS: Mutex<CriticalSectionRawMutex, Option<BatteryStatus>> = Mutex::new(None);

/// Returns the battery status for the API.
///
/// Reports [`BatteryStatusResponse::NotSupported`] on devices without a
/// battery monitor, and [`BatteryStatusResponse::Unknown`] on devices with
/// one until its first successful reading.
#[cfg(feature = "_bq25895")]
pub(crate) async fn battery_status() -> BatteryStatusResponse {
    match BATTERY_STATUS.lock().await.clone() {
        Some(status) => BatteryStatusResponse::Ok(status),
        None => BatteryStatusResponse::Unknown,
    }
}

#[cfg(not(feature = "_bq25895"))]
pub(crate) async fn battery_status() -> BatteryStatusResponse {
    BatteryStatusResponse::NotSupported
}
