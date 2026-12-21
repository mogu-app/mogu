//! Platform services for the desktop application.
#![forbid(unsafe_code)]

mod issue;
mod oauth;
mod preferences;

pub use issue::open_issue;
pub use oauth::{open_authorization, open_oauth, open_oauth_slot, remove_oauth, remove_oauth_slot};
pub use preferences::{DisconnectMarker, Preferences, parse_accent_hex};

// A concurrent process launch can temporarily retain another test's file
// descriptors before exec. Keep that window out of immediate lock-reopen tests.
#[cfg(test)]
static LOCK_REOPEN_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Read the device's civil date. Linear due dates never pass through this clock.
pub fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// Only synchronization timestamps represent instants.
pub fn local_time(time: std::time::SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(time)
        .format("%H:%M")
        .to_string()
}
