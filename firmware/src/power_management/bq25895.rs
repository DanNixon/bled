//! Support for the BQ25895 BMS and boost converter on the BLED Stamp board.

use super::BATTERY_STATUS;
use crate::{Bq25895Resources, Irqs};
use bled_core::power_management::{
    BatteryState, BatteryStateOfCharge, BatteryStatus, BatteryVoltage,
};
use bq25895::{AdcConversionRate, Bq25895, ChargingStatus, Interface};
use defmt::{error, info};
use embassy_rp::{
    gpio::{Input, Level, Output, Pull},
    i2c::{Config, I2c},
};
use embassy_time::{Duration, Ticker};

#[embassy_executor::task]
pub(crate) async fn task(r: Bq25895Resources) -> ! {
    let i2c = I2c::new(r.i2c, r.scl, r.sda, Irqs, Config::default());
    let _interrupt = Input::new(r.int, Pull::Up);

    // Enable OTG/boost converter to supply the LEDs with 5V when on battery power.
    let _otg_enable = Output::new(r.otg, Level::High);

    let mut bms = Bq25895::new(Interface::new(i2c));

    if let Err(e) = bms
        .reg_02()
        .modify_async(|r| r.set_conv_rate(AdcConversionRate::Continuous))
        .await
    {
        error!("Failed to configure readout: {}", e);
    }

    let mut ticker = Ticker::every(Duration::from_secs(1));
    loop {
        ticker.next().await;

        let registers: Result<_, embassy_rp::i2c::Error> = async {
            let charge_status = bms.reg_0_b().read_async().await?;
            let battery_voltage = bms.reg_0_e().read_async().await?;
            let system_voltage = bms.reg_0_f().read_async().await?;
            let charge_current = bms.reg_12().read_async().await?;
            Ok((
                charge_status,
                battery_voltage,
                system_voltage,
                charge_current,
            ))
        }
        .await;

        match registers {
            Ok((charge_status, battery_voltage, system_voltage, charge_current)) => {
                let chrg_stat = charge_status.chrg_stat().ok();
                let batv = battery_voltage.batv().ok();
                let sysv = system_voltage.sysv().ok();
                let ichg = charge_current.ichgr().ok();

                info!(
                    "BMS: state={}, bat={}mV, sys={}mV, ichg={}mA",
                    chrg_stat, batv, sysv, ichg
                );

                if let (Some(chrg_stat), Some(batv)) = (chrg_stat, batv) {
                    *BATTERY_STATUS.lock().await =
                        Some(battery_status(chrg_stat, batv.into_inner()));
                }
            }
            Err(e) => error!("Failed to read BMS registers: {}", e),
        }
    }
}

/// Maps the BQ25895 charge status and measured battery voltage (in mV) to a
/// [`BatteryStatus`].
fn battery_status(chrg_stat: ChargingStatus, battery_voltage_mv: u32) -> BatteryStatus {
    let state = match chrg_stat {
        ChargingStatus::ChargeTerminationDone => BatteryState::Full,
        ChargingStatus::PreCharging | ChargingStatus::FastCharging => BatteryState::Charging,
        ChargingStatus::NotCharging => BatteryState::Discharging,
    };

    BatteryStatus::new(
        state,
        estimate_state_of_charge(battery_voltage_mv),
        BatteryVoltage::try_new(battery_voltage_mv as f32 / 1000.0).unwrap(),
    )
}

/// Approximate open-circuit voltage (in mV) to state of charge pairs for a
/// single-cell lithium polymer battery.
///
/// The BQ25895 has no fuel gauge, so the state of charge is estimated by
/// interpolating the measured battery voltage against this curve.
const STATE_OF_CHARGE_CURVE_MV: [(u32, f32); 21] = [
    (3300, 0.0),
    (3450, 0.05),
    (3480, 0.10),
    (3550, 0.15),
    (3610, 0.20),
    (3680, 0.25),
    (3740, 0.30),
    (3770, 0.35),
    (3790, 0.40),
    (3800, 0.45),
    (3810, 0.50),
    (3820, 0.55),
    (3840, 0.60),
    (3850, 0.65),
    (3870, 0.70),
    (3910, 0.75),
    (3950, 0.80),
    (3980, 0.85),
    (4030, 0.90),
    (4110, 0.95),
    (4200, 1.0),
];

/// Estimates the state of charge of a single-cell lithium polymer battery from
/// its voltage (in mV) by interpolating [`STATE_OF_CHARGE_CURVE_MV`].
fn estimate_state_of_charge(voltage_mv: u32) -> BatteryStateOfCharge {
    let curve = &STATE_OF_CHARGE_CURVE_MV;

    let Some(upper) = curve.iter().position(|&(mv, _)| voltage_mv <= mv) else {
        return BatteryStateOfCharge::try_new(1.0).unwrap();
    };
    if upper == 0 {
        return BatteryStateOfCharge::try_new(0.0).unwrap();
    }

    let &(lower_mv, lower) = &curve[upper - 1];
    let &(upper_mv, upper) = &curve[upper];
    let position = (voltage_mv - lower_mv) as f32 / (upper_mv - lower_mv) as f32;

    BatteryStateOfCharge::try_new(lower + (upper - lower) * position).unwrap()
}
