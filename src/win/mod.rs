//! Windows'tan veri toplayan katman. Buradaki hiçbir şey ayar değiştirmez, diske yazmaz.
pub mod app;
pub mod console;
pub mod disk;
pub mod events;
pub mod gpu;
pub mod inventory;
pub mod monitor;
pub mod stress;
pub mod wmiq;

use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::PCWSTR;

/// Ctrl+C ya da Enter: kalan ölçümleri bırak, eldekiyle raporu yaz.
static STOP: AtomicBool = AtomicBool::new(false);

pub fn stopped() -> bool {
    STOP.load(Ordering::Relaxed)
}
pub fn stop() {
    STOP.store(true, Ordering::Relaxed)
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn pcw(v: &[u16]) -> PCWSTR {
    PCWSTR(v.as_ptr())
}
pub fn from_wide(b: &[u16]) -> String {
    String::from_utf16_lossy(b.split(|&c| c == 0).next().unwrap_or(&[])).trim().to_string()
}
