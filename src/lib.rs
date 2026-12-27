//! PC Check-up: donanım, driver ve performans teşhisi.
pub mod lang;
pub mod model;
pub mod parse;
pub mod report;
pub mod rules;
pub mod smart;
#[cfg(windows)]
pub mod win;
