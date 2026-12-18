//! Platform services for the desktop application.
#![forbid(unsafe_code)]

/// Read the device's civil date. Linear due dates never pass through this clock.
pub fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}
