#![no_std]
#![no_main]
#![cfg_attr(not(feature = "_wireless"), allow(dead_code))]

extern crate alloc;

mod api;
mod boards;
mod button_handlers;
mod buttons;
mod config;
mod effect;
mod leds;
mod playlist;
mod power_management;
mod sdcard;
mod status;
mod status_led;
mod usb;
#[cfg(feature = "_wireless")]
mod wireless;

use crate::boards::*;
use crate::sdcard::{SdBlockDevice, SdCardStorage};
use bled_core::api::{BootReason, DeviceInfo};
use defmt::{error, info, unwrap};
use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_rp::{
    executor::Executor,
    multicore::{Stack, spawn_core1},
};
use embassy_time::{Duration, Instant};
use embedded_alloc::LlffHeap as Heap;
use panic_probe as _;
use portable_atomic as _;
use static_cell::StaticCell;

const HEAP_SIZE: usize = 256 * 1024;
const CORE1_STACK_SIZE: usize = 64 * 1024;

#[global_allocator]
static HEAP: Heap = Heap::empty();

static mut CORE1_STACK: Stack<CORE1_STACK_SIZE> = Stack::new();
static EXECUTOR1: StaticCell<Executor> = StaticCell::new();

#[embassy_executor::main(
    executor = "embassy_rp::executor::Executor",
    entry = "cortex_m_rt::entry"
)]
async fn main(spawner: Spawner) {
    unsafe {
        embedded_alloc::init!(HEAP, HEAP_SIZE);
    }

    let p = embassy_rp::init(Default::default());
    let r = split_resources!(p);

    #[cfg(feature = "_wireless")]
    let (control, bt, bt_address) = {
        let (mut control, bt) = wireless::init(r.wireless, spawner).await;
        let bt_address = wireless::ble::derive_address(&mut control).await;
        (control, bt, bt_address)
    };

    #[cfg(feature = "_status_light_cyw43_gpio0")]
    let mut status_led = status_led::StatusLed::new(control);
    #[cfg(feature = "_status_light_gpio25")]
    let mut status_led = status_led::StatusLed::new(p.PIN_25);
    #[cfg(all(feature = "_wireless", not(feature = "_status_light_cyw43_gpio0")))]
    let _ = control;

    let mut button_events = buttons::button_events_subscriber();
    buttons::init(r.buttons, spawner);

    let mut sd = SdBlockDevice::new(r.sdcard);

    if buttons::is_held_at_boot(
        &mut button_events,
        buttons::Button::A,
        Duration::from_secs(1),
    )
    .await
    {
        // Status LED on while formatting
        status_led.set(true).await;

        if let Err(e) = sd.format().await {
            error!("Failed to format SD card: {}", e);
        }

        // Status LED off after formatting
        status_led.set(false).await;
    }

    let mut usb_builder = usb::init(p.USB);

    // Present SD card as USB MSC if button B is held at boot, otherwise run normally
    if buttons::is_held_at_boot(
        &mut button_events,
        buttons::Button::B,
        Duration::from_millis(100),
    )
    .await
    {
        // Status LED on when in MSC mode
        status_led.set(true).await;

        let msc = usb::msc::init(&mut usb_builder);
        spawner.spawn(unwrap!(usb::msc::task(msc, sd)));

        spawner.spawn(unwrap!(usb::task(usb_builder)));
    } else {
        #[cfg(feature = "_bq25895")]
        spawner.spawn(unwrap!(power_management::bq25895::task(r.bq25895)));

        let sd = SdCardStorage::new(sd);

        config::init(&sd).await;
        config::reload_fixtures(&sd).await;
        let button_handlers_config = config::load_button_handlers(&sd).await;

        info!("{}", device_info());

        let (sender, receiver, control) = usb::cdc_acm::init(&mut usb_builder);
        spawner.spawn(unwrap!(usb::cdc_acm::task(
            sender,
            receiver,
            control,
            sd.clone()
        )));

        spawner.spawn(unwrap!(usb::task(usb_builder)));

        #[cfg(feature = "_wireless")]
        spawner.spawn(unwrap!(wireless::ble::task(bt, bt_address, sd.clone())));

        spawner.spawn(unwrap!(leds::task(r.led)));
        leds::draw().await;

        let sd_core1 = sd.clone();
        spawn_core1(
            p.CORE1,
            unsafe { &mut *core::ptr::addr_of_mut!(CORE1_STACK) },
            move || {
                let executor1 = EXECUTOR1.init(Executor::new());
                executor1.run(|spawner| spawner.spawn(unwrap!(effect::runtime_task(sd_core1))));
            },
        );

        spawner.spawn(unwrap!(effect::task(sd.clone())));
        spawner.spawn(unwrap!(playlist::task(sd)));

        spawner.spawn(unwrap!(button_handlers::task(
            button_handlers_config,
            buttons::button_events_subscriber(),
        )));

        spawner.spawn(unwrap!(status::task(status_led, p.WATCHDOG)));
    }
}

fn device_info() -> DeviceInfo {
    DeviceInfo::new(
        config::device_name().clone(),
        git_version::git_version!().try_into().unwrap(),
        boot_reason(),
        Instant::now().as_millis(),
        leds::LED_MEMORY.try_into().unwrap(),
        leds::CHANNEL_COUNT.try_into().unwrap(),
    )
}

fn boot_reason() -> BootReason {
    let reason = embassy_rp::pac::WATCHDOG.reason().read();

    if reason.force() {
        BootReason::WatchdogForced
    } else if reason.timer() {
        BootReason::WatchdogTimeout
    } else {
        BootReason::Normal
    }
}
