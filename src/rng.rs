//! Game-eigener Zufallszahlen-Generator.
//!
//! Nutzt ein deterministisches `SmallRng` statt des plattformabhängigen
//! `ThreadRng` (getrandom/wasm-bindgen), damit das Spiel ohne externe
//! JS-Glue auf dem Web-Target lauffähig ist. Der Seed kann pro Session
//! variieren (siehe `init`).

use rand::distr::uniform::{SampleRange, SampleUniform};
use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

/// Fester Default-Seed, falls das Spiel ohne `run()` initialisiert wird
/// (z. B. in Tests): deterministische Spielstände.
const DEFAULT_SEED: u64 = 0x4D4F4F32_4D4F4F32;

static INITIALIZED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static RNG: RefCell<SmallRng> = RefCell::new(SmallRng::seed_from_u64(DEFAULT_SEED));
}

/// Initialisiert den RNG mit einem Seed.
pub fn init(seed: u64) {
    RNG.with(|r| *r.borrow_mut() = SmallRng::seed_from_u64(seed));
    INITIALIZED.store(true, Ordering::SeqCst);
}

/// Stellt sicher, dass der RNG initialisiert ist (Default-Seed, falls nicht).
pub fn ensure_init() {
    if !INITIALIZED.load(Ordering::SeqCst) {
        INITIALIZED.store(true, Ordering::SeqCst);
    }
}

/// Zieht eine Zufallszahl aus `range` (z. B. `random_range(0..100)`).
pub fn random_range<T, R>(range: R) -> T
where
    T: SampleUniform,
    R: SampleRange<T>,
{
    ensure_init();
    RNG.with(|r| r.borrow_mut().random_range(range))
}
