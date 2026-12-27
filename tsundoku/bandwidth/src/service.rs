//! The service: a live trace of Windows' network and process events, and a pipe on which it tells each connected copy of
//! Tsundoku its own totals twice a second. It never says anything of another program, and takes nothing from the app: the
//! process that asks is the one Windows says is at the other end. It ends by itself once no copy is connected.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::mem;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::ptr;
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, ERROR_SUCCESS, GetLastError, HLOCAL, INVALID_HANDLE_VALUE,
    LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_OUTBOUND,
};
use windows_sys::Win32::System::Diagnostics::Etw::{
    CONTROLTRACE_HANDLE, ControlTraceW, EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_RECORD,
    EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES,
    EVENT_TRACE_REAL_TIME_MODE, EnableTraceEx2, OpenTraceW, PROCESS_TRACE_MODE_EVENT_RECORD,
    PROCESS_TRACE_MODE_REAL_TIME, ProcessTrace, StartTraceW, WNODE_FLAG_TRACED_GUID,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::core::GUID;

use crate::meter::{Meter, Running};
use crate::{PIPE_NAME, SERVICE_NAME, events, line_of};

const NETWORK_PROVIDER: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
const PROCESS_PROVIDER: GUID = GUID::from_u128(0x22fb2cd6_0e7a_422b_a0c7_2fad1fd0e716);
/// IPv4 and IPv6.
const NETWORK_KEYWORDS: u64 = 0x30;
/// Processes starting and ending.
const PROCESS_KEYWORDS: u64 = 0x10;
const INFORMATION: u8 = 4;
/// Makes `FlushTimer` milliseconds rather than seconds: evntrace.h's, which windows-sys leaves out.
const EVENT_TRACE_USE_MS_FLUSH_TIMER: u32 = 0x10;

/// How often each copy is told its totals.
const TELL_EVERY: Duration = Duration::from_millis(500);
/// How long it stays with no copy connected, such as while Tsundoku restarts.
const LEAVE_AFTER: Duration = Duration::from_secs(15);
/// The most copies answered at once: a portable and an installed one, a few more to spare.
const MOST_COPIES: usize = 8;

static METER: Mutex<Option<Meter>> = Mutex::new(None);

fn meter() -> MutexGuard<'static, Option<Meter>> {
    METER.lock().unwrap_or_else(PoisonError::into_inner)
}

define_windows_service!(service_entry, service_main);

/// Hands this process to Windows as the service. Fails when Windows didn't start it as one.
pub fn run() -> io::Result<()> {
    service_dispatcher::start(SERVICE_NAME, service_entry).map_err(io::Error::other)
}

fn service_main(_arguments: Vec<OsString>) {
    let (stop, stopped) = mpsc::channel();
    let Ok(status) =
        service_control_handler::register(SERVICE_NAME, move |control| match control {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                let _ = stop.send(());
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        })
    else {
        return;
    };
    let tell = |state: ServiceState, code: u32| {
        let accepted = if state == ServiceState::Running {
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
        } else {
            ServiceControlAccept::empty()
        };
        let _ = status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: accepted,
            exit_code: ServiceExitCode::Win32(code),
            checkpoint: 0,
            wait_hint: Duration::ZERO,
            process_id: None,
        });
    };
    let code = match serve(&stopped, || tell(ServiceState::Running, 0)) {
        Ok(()) => 0,
        Err(error) => error.raw_os_error().map_or(1, i32::cast_unsigned),
    };
    tell(ServiceState::Stopped, code);
}

fn serve(stopped: &mpsc::Receiver<()>, ready: impl FnOnce()) -> io::Result<()> {
    *meter() = Some(Meter::default());
    let _trace = Trace::start()?;
    let first = pipe_instance(true)?;
    thread::spawn(move || answer(first));
    ready();
    let mut last_connected = Instant::now();
    loop {
        if stopped.recv_timeout(Duration::from_secs(1)) != Err(mpsc::RecvTimeoutError::Timeout) {
            return Ok(());
        }
        if meter().as_ref().is_some_and(|meter| meter.connected() > 0) {
            last_connected = Instant::now();
        } else if last_connected.elapsed() >= LEAVE_AFTER {
            return Ok(());
        }
    }
}

/// Answers each copy that connects, on a thread of its own.
fn answer(mut pipe: File) {
    loop {
        // SAFETY: the pipe is open; without an OVERLAPPED, the call returns once a client is there.
        let connected = unsafe { ConnectNamedPipe(pipe.as_raw_handle(), ptr::null_mut()) } != 0
            // SAFETY: reads this thread's last error, set by the call above.
            || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
        let Ok(next) = pipe_instance(false) else {
            return;
        };
        let client = mem::replace(&mut pipe, next);
        if connected {
            thread::spawn(move || tell_totals(client));
        }
    }
}

fn tell_totals(mut client: File) {
    let mut process = 0u32;
    // SAFETY: the pipe is open and `process` outlives the call.
    if unsafe { GetNamedPipeClientProcessId(client.as_raw_handle(), &mut process) } == 0 {
        return;
    }
    let id = {
        let mut meter = meter();
        match meter.as_mut() {
            // Looked at while events wait, so a tool started meanwhile is seen here or in its event.
            Some(meter) if meter.connected() < MOST_COPIES => {
                meter.connect(process, &running_processes())
            }
            _ => return,
        }
    };
    loop {
        let totals = meter()
            .as_ref()
            .map(|meter| meter.totals(id))
            .unwrap_or_default();
        // It left.
        if client.write_all(line_of(totals).as_bytes()).is_err() {
            break;
        }
        thread::sleep(TELL_EVERY);
    }
    if let Some(meter) = meter().as_mut() {
        meter.disconnect(id);
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// An instance of the pipe, which the person signed in may only read, from this PC only.
fn pipe_instance(first: bool) -> io::Result<File> {
    let sddl = wide("D:P(A;;GA;;;SY)(A;;GA;;;LS)(A;;GR;;;IU)");
    let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: the SDDL is NUL-terminated; the descriptor made is freed below.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let name = wide(PIPE_NAME);
    let first = if first {
        FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        0
    };
    // SAFETY: the name is NUL-terminated and the attributes and their descriptor outlive the call.
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_OUTBOUND | first,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            MOST_COPIES as u32 + 1,
            4096,
            0,
            0,
            &raw const attributes,
        )
    };
    let error = io::Error::last_os_error();
    // SAFETY: allocated by the conversion above, and freed once.
    unsafe { LocalFree(descriptor as HLOCAL) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(error);
    }
    // SAFETY: a new handle nothing else owns.
    Ok(unsafe { File::from_raw_handle(handle) })
}

fn running_processes() -> Vec<Running> {
    let mut running = Vec::new();
    // SAFETY: a snapshot closed below; the entry is sized as the calls require.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return running;
        }
        let mut entry: PROCESSENTRY32W = mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut found = Process32FirstW(snapshot, &mut entry) != 0;
        while found {
            let name = entry.szExeFile.split(|&unit| unit == 0).next();
            running.push(Running {
                process: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                name: String::from_utf16_lossy(name.unwrap_or_default()),
            });
            found = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    running
}

/// A trace session's settings, with room after them for its name.
#[repr(C)]
struct Session {
    properties: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}

impl Session {
    fn new() -> Self {
        // SAFETY: plain data, for which all zeros is a valid value.
        let mut session: Self = unsafe { mem::zeroed() };
        session.properties.Wnode.BufferSize = size_of::<Self>() as u32;
        session.properties.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        // The performance counter as its clock.
        session.properties.Wnode.ClientContext = 1;
        session.properties.LogFileMode =
            EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_USE_MS_FLUSH_TIMER;
        // Events reach the service this often, in milliseconds: well under `TELL_EVERY`, or the speeds the app works out
        // would jump up and down between two flushes.
        session.properties.FlushTimer = 100;
        session.properties.BufferSize = 64;
        session.properties.MinimumBuffers = 8;
        session.properties.MaximumBuffers = 64;
        session.properties.LoggerNameOffset = mem::offset_of!(Self, name) as u32;
        session
    }
}

/// Ends the trace session, by its name: one left by a service that was killed too, since Windows keeps it.
pub(crate) fn stop_trace() {
    let mut session = Session::new();
    let name = wide(SERVICE_NAME);
    // SAFETY: the name and the session outlive the call.
    unsafe {
        ControlTraceW(
            CONTROLTRACE_HANDLE { Value: 0 },
            name.as_ptr(),
            (&raw mut session).cast(),
            EVENT_TRACE_CONTROL_STOP,
        )
    };
}

/// The live trace, ended when dropped.
struct Trace;

impl Drop for Trace {
    fn drop(&mut self) {
        stop_trace();
    }
}

impl Trace {
    fn start() -> io::Result<Self> {
        let check = |code: u32| {
            if code == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(io::Error::from_raw_os_error(code.cast_signed()))
            }
        };
        stop_trace();
        let mut session = Session::new();
        let mut name = wide(SERVICE_NAME);
        let mut handle = CONTROLTRACE_HANDLE { Value: 0 };
        // SAFETY: the name and the session, with the room its settings say, outlive the call.
        check(unsafe { StartTraceW(&mut handle, name.as_ptr(), (&raw mut session).cast()) })?;
        let trace = Self;
        for (provider, keywords) in [
            (PROCESS_PROVIDER, PROCESS_KEYWORDS),
            (NETWORK_PROVIDER, NETWORK_KEYWORDS),
        ] {
            // SAFETY: the session was just started, and the provider's ID outlives the call.
            check(unsafe {
                EnableTraceEx2(
                    handle,
                    &raw const provider,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    INFORMATION,
                    keywords,
                    0,
                    0,
                    ptr::null(),
                )
            })?;
        }
        // SAFETY: plain data, for which all zeros is a valid value.
        let mut source: EVENT_TRACE_LOGFILEW = unsafe { mem::zeroed() };
        source.LoggerName = name.as_mut_ptr();
        source.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        source.Anonymous2.EventRecordCallback = Some(on_event);
        // SAFETY: the name and the source outlive the call, which copies them.
        let opened = unsafe { OpenTraceW(&mut source) };
        if opened.Value == u64::MAX {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the trace was just opened; the call returns once its session ends.
        thread::spawn(move || unsafe {
            ProcessTrace(&raw const opened, 1, ptr::null(), ptr::null())
        });
        Ok(trace)
    }
}

/// Each event, on the trace's thread.
unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    // SAFETY: Windows gives a record valid for the call.
    let record = unsafe { &*record };
    if record.UserData.is_null() {
        return;
    }
    // SAFETY: the record's data is this long, and valid for the call.
    let data = unsafe {
        std::slice::from_raw_parts(record.UserData.cast::<u8>(), record.UserDataLength.into())
    };
    let descriptor = &record.EventHeader.EventDescriptor;
    let same = |provider: &GUID| {
        let of = &record.EventHeader.ProviderId;
        (of.data1, of.data2, of.data3, of.data4)
            == (
                provider.data1,
                provider.data2,
                provider.data3,
                provider.data4,
            )
    };
    let event = if same(&NETWORK_PROVIDER) {
        events::network(descriptor.Id, data)
    } else if same(&PROCESS_PROVIDER) && descriptor.Id == 1 {
        events::process_started(descriptor.Version, data)
    } else {
        None
    };
    if let Some(event) = event
        && let Some(meter) = meter().as_mut()
    {
        meter.note(&event);
    }
}
