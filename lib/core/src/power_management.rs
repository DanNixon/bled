use getset::Getters;
use nutype::nutype;
use serde::{Deserialize, Serialize};

/// Complete battery status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Getters)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[getset(get = "pub")]
pub struct BatteryStatus {
    state: BatteryState,
    state_of_charge: BatteryStateOfCharge,
    voltage: BatteryVoltage,
}

impl BatteryStatus {
    /// Creates a new battery status.
    pub fn new(
        state: BatteryState,
        state_of_charge: BatteryStateOfCharge,
        voltage: BatteryVoltage,
    ) -> Self {
        Self {
            state,
            state_of_charge,
            voltage,
        }
    }
}

/// [BatteryStatus] wrapped in a fallible response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BatteryStatusResponse {
    Ok(BatteryStatus),
    Unknown,
    NotSupported,
}

/// Simplified battery state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BatteryState {
    /// No battery is connected
    NotPresent,

    /// Battery is connected and charging from a connected external power source
    Charging,

    /// Battery is connected and fully charged with an external power source still connected
    Full,

    /// Battery is connected and discharging
    Discharging,
}

/// Battery state of charge, expressed as a fraction of full charge.
/// 0.0 is fully depleted and 1.0 is fully charged.
#[nutype(
    validate(greater_or_equal = 0.0, less_or_equal = 1.0),
    derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize, AsRef),
    cfg_attr(feature = "defmt", derive_unchecked(defmt::Format))
)]
pub struct BatteryStateOfCharge(f32);

/// Battery voltage, expressed in volts.
#[nutype(
    validate(greater_or_equal = 0.0),
    derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize, AsRef),
    cfg_attr(feature = "defmt", derive_unchecked(defmt::Format))
)]
pub struct BatteryVoltage(f32);
