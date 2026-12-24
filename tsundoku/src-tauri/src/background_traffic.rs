//! The title bar's background traffic: what the tools Tsundoku runs for something other than a download (reading a
//! link for Pending or a preview, checking a feed) send and receive over the network, measured as they run
//! (`process::background_traffic`), as a speed sent to the UI whenever it changes.

use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};
use tsundoku_core::process;
use tsundoku_core::rolling_rate::RollingRate;

/// The event the UI listens to: the speed, in bytes a second.
const BACKGROUND_TRAFFIC_EVENT: &str = "background-traffic";
/// How often the speed is measured.
const SAMPLE_EVERY: Duration = Duration::from_millis(500);

/// Measures the background traffic for as long as the app runs.
pub fn start(app: AppHandle) {
    thread::spawn(move || {
        let mut rate = RollingRate::new();
        let mut sent = 0.0;
        loop {
            rate.sample(Instant::now(), process::background_traffic());
            let speed = rate.speed().unwrap_or(0.0).round();
            if speed != sent {
                sent = speed;
                let _ = app.emit(BACKGROUND_TRAFFIC_EVENT, speed);
            }
            thread::sleep(SAMPLE_EVERY);
        }
    });
}
