//! Sharpening of the upscaled picture (the layer's settings, [`ask`]): FSR
//! sharpens with its own RCAS, given the strength in its dispatch
//! (`crate::fsr`). With the title's own upscaler nothing is sharpened.
//!
//! The title sharpens neither: its FidelityFX dispatch asks for none (the
//! FSR object's sharpness, 0 from its constructor), and its own sharpening
//! pass runs only below upscaler mode 2, so never with TAA2 (6) or
//! FidelityFX (7). Off by default, as on the console.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// The strength asked for (an `f32`'s bits; 0: off).
static ASKED: AtomicU32 = AtomicU32::new(0);

/// Asks for a strength in [0, 1] (0: off); from any thread, at any time.
pub fn ask(strength: f64) {
    let s = if strength.is_finite() { strength.clamp(0.0, 1.0) as f32 } else { 0.0 };
    ASKED.store(s.to_bits(), Relaxed);
}

/// The strength asked for.
pub fn strength() -> f32 {
    f32::from_bits(ASKED.load(Relaxed))
}

/// For the settings menu: which sharpener runs, or why none.
pub fn status() -> String {
    if strength() <= 0.0 {
        return larp_core::i18n::text("status.sharpen_off").to_owned();
    }
    match crate::dlss::upscaler() {
        crate::dlss::FSR => larp_core::i18n::text("status.sharpen_fsr").to_owned(),
        _ => larp_core::i18n::text("status.sharpen_title_unsupported").to_owned(),
    }
}
