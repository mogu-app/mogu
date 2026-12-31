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

/// Call synchronously while handling a pixel scroll. GPUI maps both a precision
/// wheel without a gesture phase and trackpad momentum to the same Moved event.
#[cfg(target_os = "macos")]
pub fn is_unphased_wheel() -> bool {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEventType};

    let Some(main) = MainThreadMarker::new() else {
        return false;
    };
    NSApplication::sharedApplication(main)
        .currentEvent()
        .is_some_and(|event| {
            event.r#type() == NSEventType::ScrollWheel
                && event.hasPreciseScrollingDeltas()
                && event.phase().is_empty()
                && event.momentumPhase().is_empty()
        })
}

#[cfg(not(target_os = "macos"))]
pub fn is_unphased_wheel() -> bool {
    false
}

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
