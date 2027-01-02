use crate::status_led::StatusLed;
use defmt::Format;
use embassy_futures::select::{Either, select};
use embassy_rp::{Peri, peripherals::WATCHDOG, watchdog::Watchdog};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, watch::Watch};
use embassy_time::{Duration, Timer};

static RESET: Channel<CriticalSectionRawMutex, (), 1> = Channel::new();
static STATUS_LED_PATTERN: Watch<CriticalSectionRawMutex, StatusLedPattern, 1> = Watch::new();

/// Trigger a reset.
pub(crate) fn reset() {
    let _ = RESET.try_send(());
}

/// Set the status LED pattern.
#[allow(dead_code)]
pub(crate) fn set_status_led_pattern(pattern: StatusLedPattern) {
    STATUS_LED_PATTERN.sender().send(pattern);
}

/// Patterns for the status LED.
#[derive(Debug, Format, Default, Clone, Copy)]
pub(crate) enum StatusLedPattern {
    /// The LED is on.
    #[default]
    On,

    /// A 50ms pulse on every second.
    QuickOneHertz,

    /// Continually pulses on for 500ms then off for 500ms.
    SteadyOneHertz,

    /// Continually pulses on for 100ms then off for 100ms.
    #[allow(dead_code)]
    SteadyFiveHertz,
}

impl StatusLedPattern {
    fn to_durations(self) -> (Duration, Duration) {
        match self {
            StatusLedPattern::On => (Duration::from_millis(0), Duration::from_secs(1)),
            StatusLedPattern::QuickOneHertz => {
                (Duration::from_millis(50), Duration::from_millis(950))
            }
            StatusLedPattern::SteadyOneHertz => {
                (Duration::from_millis(100), Duration::from_millis(900))
            }
            StatusLedPattern::SteadyFiveHertz => {
                (Duration::from_millis(100), Duration::from_millis(900))
            }
        }
    }
}

#[embassy_executor::task]
pub(super) async fn task(mut led: StatusLed, wdt: Peri<'static, WATCHDOG>) -> ! {
    let mut wdt = Watchdog::new(wdt);
    wdt.start(Duration::from_secs(3));

    loop {
        wdt.feed(Duration::from_secs(2));

        let (on_duration, off_duration) = STATUS_LED_PATTERN
            .try_get()
            .unwrap_or_default()
            .to_durations();

        led.set(true).await;
        wait_or_reset(on_duration, &mut wdt).await;

        led.set(false).await;
        wait_or_reset(off_duration, &mut wdt).await;
    }
}

async fn wait_or_reset(duration: Duration, wdt: &mut Watchdog<'_>) {
    match select(RESET.receive(), Timer::after(duration)).await {
        Either::First(_) => {
            Timer::after_millis(500).await;
            wdt.trigger_reset();
        }
        Either::Second(_) => {}
    }
}
