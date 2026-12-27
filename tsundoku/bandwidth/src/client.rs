//! The app's side of the service: whether it's installed, starting it, and reading what it says.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader};
use std::os::windows::fs::OpenOptionsExt;
use std::thread;
use std::time::Duration;

use windows_service::service::{ServiceAccess, ServiceState};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_sys::Win32::Foundation::ERROR_SERVICE_ALREADY_RUNNING;
use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;

use crate::setup::windows_error;
use crate::{PIPE_NAME, SERVICE_NAME, Totals, read_line};

/// How long the service gets to open its pipe once started.
const CONNECT_TRIES: u32 = 50;
const BETWEEN_TRIES: Duration = Duration::from_millis(200);

fn open(access: ServiceAccess) -> io::Result<windows_service::service::Service> {
    ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .and_then(|manager| manager.open_service(SERVICE_NAME, access))
        .map_err(windows_error)
}

pub fn is_installed() -> bool {
    open(ServiceAccess::QUERY_STATUS).is_ok()
}

/// What the service says, line after line.
pub struct Connection {
    lines: BufReader<File>,
}

impl Connection {
    /// Starts the service unless it runs, and connects to it.
    pub fn open() -> io::Result<Self> {
        let service = open(ServiceAccess::QUERY_STATUS | ServiceAccess::START)?;
        if service.query_status().map_err(windows_error)?.current_state != ServiceState::Running {
            let already = Some(ERROR_SERVICE_ALREADY_RUNNING.cast_signed());
            match service.start::<&str>(&[]).map_err(windows_error) {
                Ok(()) => {}
                Err(error) if error.raw_os_error() == already => {}
                Err(error) => return Err(error),
            }
        }
        let mut tries = 0;
        loop {
            // The other end may only see who this is, never act as them.
            let opened = OpenOptions::new()
                .read(true)
                .security_qos_flags(SECURITY_IDENTIFICATION)
                .open(PIPE_NAME);
            match opened {
                Ok(pipe) => {
                    return Ok(Self {
                        lines: BufReader::new(pipe),
                    });
                }
                Err(error) if tries >= CONNECT_TRIES => return Err(error),
                Err(_) => thread::sleep(BETWEEN_TRIES),
            }
            tries += 1;
        }
    }

    /// Waits for the next totals: `Ok(None)` when the service installed isn't the one this app works with. An error
    /// once it's gone.
    pub fn next_totals(&mut self) -> io::Result<Option<Totals>> {
        let mut line = String::new();
        if self.lines.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(read_line(&line))
    }
}
