//! Hardware RNG registered as the `embassy-crypto` RNG driver.

use embassy_crypto::driver::Rng;
use embassy_rp::clocks::RoscRng;

use embassy_crypto_rustcrypto as _;

struct Driver;

impl Rng for Driver {
    fn fill_bytes(buf: &mut [u8]) {
        RoscRng.fill_bytes(buf);
    }
}

embassy_crypto::rng_impl!(Driver);
