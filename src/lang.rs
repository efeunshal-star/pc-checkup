//! İki dil: her metin yazıldığı yerde Türkçe ve İngilizce yan yana durur.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ENGLISH: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
thread_local! {
    // Testler paralel çalışır; dil her test için ayrı tutulur
    static TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set_english(on: bool) {
    #[cfg(test)]
    TEST.set(on);
    #[cfg(not(test))]
    ENGLISH.store(on, Relaxed);
}

pub fn english() -> bool {
    #[cfg(test)]
    if TEST.get() {
        return true;
    }
    ENGLISH.load(Relaxed)
}

/// Sabit metin: `s!("Türkçe", "English")`
#[macro_export]
macro_rules! s {
    ($tr:expr, $en:expr) => {
        if $crate::lang::english() { $en } else { $tr }
    };
}

/// Biçimli metin: `t!("{} aygıt", "{} devices", n)`
#[macro_export]
macro_rules! t {
    ($tr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::lang::english() { format!($en $(, $arg)*) } else { format!($tr $(, $arg)*) }
    };
}
