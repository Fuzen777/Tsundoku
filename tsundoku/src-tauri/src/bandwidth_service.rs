//! Exact Bandwidth (`TSUN-198`): installs and removes the optional service that measures everything Tsundoku sends and
//! receives (the `bandwidth` crate), as admin through Windows' prompt, and tells the UI its speeds while it runs. The
//! service starts with Tsundoku and ends by itself after it. Without it, the title bar keeps its own figures.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, State};
use tsundoku_bandwidth::client::{self, Connection};
use tsundoku_core::rolling_rate::RollingRate;
use tsundoku_core::settings::SettingsStore;
use tsundoku_core::system::{
    ELEVATION_CANCELLED, Elevated, ExactBandwidthOutcome, ExactBandwidthSpeeds,
    ExactBandwidthStatus, run_elevated,
};

use crate::DataFolder;

/// What the uninstaller starts this exe with.
pub const REMOVE_ARG: &str = "--remove-bandwidth-service";
/// The event with the speeds (`ExactBandwidthSpeeds`), or null once they're unknown.
const SPEEDS_EVENT: &str = "exact-bandwidth";
/// The event when it's turned on or off, or stops working.
const CHANGED_EVENT: &str = "exact-bandwidth-changed";

/// The service's own program, built by build.rs.
const PROGRAM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tsundoku-bandwidth-service.exe"));
/// How long it gets to install or remove, once Windows' prompt is accepted.
const SETUP_WITHIN_MS: u32 = 60_000;
/// How long before trying again a service that's installed but doesn't answer.
const TRY_AGAIN_AFTER: Duration = Duration::from_secs(30);

pub struct BandwidthService {
    /// Wakes the thread that reads the service, when it's turned on.
    wake: mpsc::Sender<()>,
    /// The one installed isn't the one this version works with: it counts as off until it's turned on again.
    outdated: AtomicBool,
    problem: Mutex<Option<String>>,
}

impl BandwidthService {
    pub fn start(app: AppHandle) -> Arc<Self> {
        let (wake, woken) = mpsc::channel();
        let service = Arc::new(Self {
            wake,
            outdated: AtomicBool::new(false),
            problem: Mutex::new(None),
        });
        let read = Arc::clone(&service);
        thread::spawn(move || read.read(&app, &woken));
        service
    }

    fn status(&self, settings: &SettingsStore) -> ExactBandwidthStatus {
        let enabled = client::is_installed() && !self.outdated.load(Ordering::Relaxed);
        ExactBandwidthStatus {
            enabled,
            offer_dismissed: settings.get().dismissed_exact_bandwidth_offer,
            problem: enabled.then(|| self.problem().clone()).flatten(),
        }
    }

    fn problem(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.problem.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the service for as long as the app runs, whenever it's installed.
    fn read(&self, app: &AppHandle, woken: &mpsc::Receiver<()>) {
        loop {
            if client::is_installed() {
                let ended = self.follow(app);
                let _ = app.emit(SPEEDS_EVENT, None::<ExactBandwidthSpeeds>);
                // Turned off meanwhile: nothing went wrong.
                let problem = ended.err().filter(|_| client::is_installed());
                *self.problem() = problem.map(|error| error.to_string());
                let _ = app.emit(CHANGED_EVENT, ());
                let _ = woken.recv_timeout(TRY_AGAIN_AFTER);
            } else if woken.recv().is_err() {
                return;
            }
        }
    }

    /// Tells the UI the service's speeds until it's gone (an error), or found to be another version's.
    fn follow(&self, app: &AppHandle) -> io::Result<()> {
        let mut connection = Connection::open()?;
        let (mut down, mut up) = (RollingRate::new(), RollingRate::new());
        let mut told = None;
        while let Some(totals) = connection.next_totals()? {
            if told.is_none() {
                self.outdated.store(false, Ordering::Relaxed);
                *self.problem() = None;
                let _ = app.emit(CHANGED_EVENT, ());
            }
            let now = Instant::now();
            down.sample(now, totals.received);
            up.sample(now, totals.sent);
            let speeds = ExactBandwidthSpeeds {
                down: down.speed().unwrap_or(0.0).round(),
                up: up.speed().unwrap_or(0.0).round(),
            };
            if told != Some(speeds) {
                told = Some(speeds);
                let _ = app.emit(SPEEDS_EVENT, Some(speeds));
            }
        }
        self.outdated.store(true, Ordering::Relaxed);
        Ok(())
    }
}

/// Runs the service's program as admin, from a copy in `folder` that nothing can change until it's done.
fn set_up(folder: &Path, action: &str) -> io::Result<ExactBandwidthOutcome> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

    fs::create_dir_all(folder)?;
    let program = folder.join("tsundoku-bandwidth-service.exe");
    fs::write(&program, PROGRAM)?;
    let held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(&program)?;
    // Read back once it can't change anymore: another program could have changed it just before.
    if fs::read(&program)? != PROGRAM {
        return Err(io::Error::other("its program was changed by another one"));
    }
    let ended = run_elevated(program.as_os_str(), action, SETUP_WITHIN_MS);
    drop(held);
    let _ = fs::remove_file(&program);
    let _ = fs::remove_dir(folder);
    Ok(match ended {
        Elevated::NotStarted(ELEVATION_CANCELLED) => ExactBandwidthOutcome::Cancelled,
        Elevated::NotStarted(code) => failed(code),
        Elevated::Ended(Some(0)) => ExactBandwidthOutcome::Done,
        Elevated::Ended(Some(code)) => failed(code),
        Elevated::Ended(None) => ExactBandwidthOutcome::Failed {
            detail: "It didn't finish in time.".to_owned(),
        },
    })
}

fn failed(code: u32) -> ExactBandwidthOutcome {
    ExactBandwidthOutcome::Failed {
        detail: io::Error::from_raw_os_error(code.cast_signed()).to_string(),
    }
}

/// The uninstaller's: removes the service if there's one.
pub fn remove() {
    if client::is_installed() {
        let folder = std::env::temp_dir().join(format!("tsundoku-{}", std::process::id()));
        let _ = set_up(&folder, "uninstall");
    }
}

#[tauri::command]
pub fn exact_bandwidth_status(
    service: State<'_, Arc<BandwidthService>>,
    settings: State<'_, Arc<SettingsStore>>,
) -> ExactBandwidthStatus {
    service.status(&settings)
}

/// Installs the service (`on`) or removes it, through Windows' prompt. Turned off, it's in Settings from then on rather
/// than offered again.
#[tauri::command]
pub async fn set_exact_bandwidth(
    on: bool,
    service: State<'_, Arc<BandwidthService>>,
    settings: State<'_, Arc<SettingsStore>>,
    data_folder: State<'_, DataFolder>,
) -> Result<ExactBandwidthOutcome, String> {
    if tsundoku_core::data_folder::IS_DEV_BUILD {
        // One service serves the PC, and it belongs to the daily app.
        return Err("Tsundoku Dev uses the daily app's bandwidth service.".to_owned());
    }
    let folder = data_folder.path.join("bandwidth-service");
    let action = if on { "install" } else { "uninstall" };
    let outcome = tauri::async_runtime::spawn_blocking(move || set_up(&folder, action))
        .await
        .map_err(|error| error.to_string())?
        .unwrap_or_else(|error| ExactBandwidthOutcome::Failed {
            detail: error.to_string(),
        });
    if outcome == ExactBandwidthOutcome::Done {
        if on {
            service.outdated.store(false, Ordering::Relaxed);
            *service.problem() = None;
            let _ = service.wake.send(());
        } else {
            settings
                .update(|settings| settings.dismissed_exact_bandwidth_offer = true)
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(outcome)
}

#[tauri::command]
pub fn dismiss_exact_bandwidth_offer(
    service: State<'_, Arc<BandwidthService>>,
    settings: State<'_, Arc<SettingsStore>>,
) -> Result<ExactBandwidthStatus, String> {
    settings
        .update(|settings| settings.dismissed_exact_bandwidth_offer = true)
        .map_err(|error| error.to_string())?;
    Ok(service.status(&settings))
}
