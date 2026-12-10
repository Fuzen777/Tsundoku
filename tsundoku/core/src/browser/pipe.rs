//! The named pipe between the helper and the running app: nothing listens on the network. The pipe is named after the
//! app's identifier, so copies with their own (a test copy) never meet, and only this Windows account can open it;
//! clients on other computers are refused. Both ends are opened for overlapped I/O, so one thread can wait for the
//! next message while another writes.

use std::io::{self, Read, Write};
use std::ptr;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND, ERROR_IO_PENDING, ERROR_NO_DATA,
    ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE,
    HLOCAL, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentProcess, OpenProcessToken};

/// Each pipe buffer's size.
const BUFFER: u32 = 64 * 1024;
/// How long a client waits for a busy pipe's next instance, in milliseconds.
const BUSY_WAIT_MS: u32 = 2000;

/// The pipe's full name for an app identifier, as "\\.\pipe\io.github.fuzen777.tsundoku.browser".
pub fn pipe_name(identifier: &str) -> String {
    format!(r"\\.\pipe\{identifier}.browser")
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A handle closed when dropped.
struct Handle(HANDLE);

// SAFETY: a kernel handle may be used and closed from any thread.
unsafe impl Send for Handle {}
// SAFETY: as above; overlapped reads and writes on one pipe handle may run on two threads at once.
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is open and closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

/// One end of a connected pipe. `&Pipe` reads and writes, so a reader and a writer can share it.
pub struct Pipe {
    handle: Handle,
    /// Writes one at a time: two messages never interleave.
    writing: Mutex<()>,
}

/// Why a client couldn't open the pipe.
#[derive(Debug)]
pub enum ConnectError {
    /// No app is listening: it isn't running.
    NoApp,
    Other(io::Error),
}

impl Pipe {
    /// Opens the app's pipe, waiting a moment when it's busy. Answers `NoApp` when nothing listens.
    pub fn connect(name: &str) -> Result<Self, ConnectError> {
        let name = wide(name);
        for _ in 0..3 {
            // SAFETY: the name is NUL-terminated and outlives the call. The handle isn't inherited, and the pipe's
            // server may only identify this client, never act as it.
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    ptr::null_mut(),
                )
            };
            if handle != INVALID_HANDLE_VALUE {
                return Ok(Self::of(handle));
            }
            // SAFETY: reads this thread's last error, set by the call above.
            match unsafe { GetLastError() } {
                ERROR_FILE_NOT_FOUND => return Err(ConnectError::NoApp),
                ERROR_PIPE_BUSY => {
                    // SAFETY: the name is NUL-terminated and outlives the call.
                    unsafe { WaitNamedPipeW(name.as_ptr(), BUSY_WAIT_MS) };
                }
                error => {
                    return Err(ConnectError::Other(io::Error::from_raw_os_error(
                        error as i32,
                    )));
                }
            }
        }
        Err(ConnectError::Other(io::Error::other(
            "the pipe stayed busy",
        )))
    }

    fn of(handle: HANDLE) -> Self {
        Self {
            handle: Handle(handle),
            writing: Mutex::new(()),
        }
    }

    /// Runs one overlapped operation to its end and answers the bytes it moved.
    fn finish(&self, started: impl FnOnce(*mut OVERLAPPED) -> i32) -> io::Result<u32> {
        // SAFETY: a manual-reset event, unnamed, closed by `Handle` when this returns.
        let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        let event = Handle(event);
        // SAFETY: an all-zero OVERLAPPED is its documented starting state.
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event.0;
        if started(&raw mut overlapped) == 0 {
            // SAFETY: reads this thread's last error, set by the operation just started.
            let error = unsafe { GetLastError() };
            if error != ERROR_IO_PENDING {
                return Err(io::Error::from_raw_os_error(error as i32));
            }
        }
        let mut moved = 0u32;
        // SAFETY: `overlapped` and the buffer the operation was given live until it has ended, which this waits for.
        if unsafe { GetOverlappedResult(self.handle.0, &raw const overlapped, &mut moved, 1) } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(moved)
    }
}

impl Read for &Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let pointer = buffer.as_mut_ptr();
        let handle = self.handle.0;
        // SAFETY: the buffer holds `length` bytes and outlives the operation, which `finish` waits for.
        let read = self.finish(|overlapped| unsafe {
            ReadFile(handle, pointer, length, ptr::null_mut(), overlapped)
        });
        match read {
            Ok(read) => Ok(read as usize),
            // The other end closed: the end of what it sends.
            Err(error) if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) => Ok(0),
            Err(error) => Err(error),
        }
    }
}

impl Read for Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        (&*self).read(buffer)
    }
}

impl Write for &Pipe {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let pointer = buffer.as_ptr();
        let handle = self.handle.0;
        let _one_at_a_time = self
            .writing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: the buffer holds `length` bytes and outlives the operation, which `finish` waits for.
        let written = self.finish(|overlapped| unsafe {
            WriteFile(handle, pointer, length, ptr::null_mut(), overlapped)
        });
        match written {
            Ok(written) => Ok(written as usize),
            Err(error)
                if matches!(
                    error.raw_os_error(),
                    Some(code) if code == ERROR_BROKEN_PIPE as i32 || code == ERROR_NO_DATA as i32
                ) =>
            {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            Err(error) => Err(error),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Write for Pipe {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        (&*self).write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A security descriptor made from SDDL, freed when dropped.
struct Descriptor(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is only read once made, from whichever thread accepts.
unsafe impl Send for Descriptor {}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: made by ConvertStringSecurityDescriptorToSecurityDescriptorW, which LocalAlloc'd it; freed once.
        unsafe { LocalFree(self.0 as HLOCAL) };
    }
}

/// The app's end: it accepts the helpers' connections, one instance of the pipe each.
pub struct PipeServer {
    name: Vec<u16>,
    descriptor: Descriptor,
    /// The next instance, made before the last one is handed over, so a helper never finds no pipe while the app
    /// runs.
    waiting: Option<Pipe>,
}

impl PipeServer {
    /// Makes the pipe's first instance. Fails if another program already made a pipe of this name.
    pub fn create(name: &str) -> io::Result<Self> {
        let descriptor = this_account_only()?;
        let mut server = Self {
            name: wide(name),
            descriptor,
            waiting: None,
        };
        server.waiting = Some(server.instance(true)?);
        Ok(server)
    }

    fn instance(&self, first: bool) -> io::Result<Pipe> {
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.descriptor.0,
            bInheritHandle: 0,
        };
        let first = if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
        // SAFETY: the name is NUL-terminated and the attributes and their descriptor outlive the call.
        let handle = unsafe {
            CreateNamedPipeW(
                self.name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER,
                BUFFER,
                0,
                &raw const attributes,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Pipe::of(handle))
    }

    /// Waits for the next helper and answers its end.
    pub fn accept(&mut self) -> io::Result<Pipe> {
        let pipe = match self.waiting.take() {
            Some(pipe) => pipe,
            None => self.instance(false)?,
        };
        let handle = pipe.handle.0;
        // SAFETY: the operation ends before `finish` returns.
        let connected = pipe.finish(|overlapped| unsafe { ConnectNamedPipe(handle, overlapped) });
        match connected {
            Ok(_) => {}
            // It connected between the instance's making and the wait.
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) => {}
            Err(error) => return Err(error),
        }
        self.waiting = self.instance(false).ok();
        Ok(pipe)
    }
}

/// A descriptor that lets only the account this process runs as open the pipe (SDDL: protected, full access for the
/// user's SID, nobody else).
fn this_account_only() -> io::Result<Descriptor> {
    let sid = current_user_sid()?;
    let sddl = wide(&format!("D:P(A;;GA;;;{sid})"));
    let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: the SDDL is NUL-terminated; the descriptor made is freed by `Descriptor`.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Descriptor(descriptor))
}

/// The SID of the account this process runs as, as text ("S-1-5-21-…").
fn current_user_sid() -> io::Result<String> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: the current process's pseudo-handle needs no closing; the token is closed by `Handle`.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = Handle(token);
    let mut needed = 0u32;
    // SAFETY: the first call only reads the size needed.
    unsafe { GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &mut needed) };
    // u64s, so the buffer is aligned for TOKEN_USER.
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: the buffer holds at least `needed` bytes.
    if unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call filled the buffer with a TOKEN_USER, whose SID points inside the buffer.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut text: *mut u16 = ptr::null_mut();
    // SAFETY: the SID is valid while the buffer lives; the text made is freed below.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the text is NUL-terminated, read up to its end, then freed once.
    let sid = unsafe {
        let length = (0..).take_while(|&index| *text.add(index) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        sid
    };
    Ok(sid)
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;
    use crate::browser::frames::{read_frame, write_frame};

    fn test_name(what: &str) -> String {
        pipe_name(&format!("tsundoku.test.{what}.{}", std::process::id()))
    }

    #[test]
    fn carries_messages_both_ways_at_once() {
        let name = test_name("both-ways");
        let mut server = PipeServer::create(&name).unwrap();
        let client_name = name.clone();
        let client = thread::spawn(move || {
            let pipe = Pipe::connect(&client_name).unwrap();
            // A read waits on one thread while the other writes.
            let reading = thread::scope(|scope| {
                let reader = scope.spawn(|| read_frame(&mut &pipe).unwrap());
                write_frame(&mut &pipe, b"from the helper").unwrap();
                reader.join().unwrap()
            });
            assert_eq!(reading.as_deref(), Some(&b"from the app"[..]));
        });
        let pipe = server.accept().unwrap();
        write_frame(&mut &pipe, b"from the app").unwrap();
        assert_eq!(
            read_frame(&mut &pipe).unwrap().as_deref(),
            Some(&b"from the helper"[..])
        );
        client.join().unwrap();
        // The helper left: the app reads the end.
        assert_eq!(read_frame(&mut &pipe).unwrap(), None);
    }

    #[test]
    fn takes_several_helpers_and_says_when_no_app_listens() {
        assert!(matches!(
            Pipe::connect(&test_name("nobody")),
            Err(ConnectError::NoApp)
        ));
        let name = test_name("several");
        let mut server = PipeServer::create(&name).unwrap();
        assert!(
            PipeServer::create(&name).is_err(),
            "a second server of the same name"
        );
        let first = Pipe::connect(&name).unwrap();
        let accepted_first = server.accept().unwrap();
        // The next instance is there before the first is handed over.
        let second = Pipe::connect(&name).unwrap();
        let accepted_second = server.accept().unwrap();
        write_frame(&mut &first, b"one").unwrap();
        write_frame(&mut &second, b"two").unwrap();
        assert_eq!(
            read_frame(&mut &accepted_first).unwrap().as_deref(),
            Some(&b"one"[..])
        );
        assert_eq!(
            read_frame(&mut &accepted_second).unwrap().as_deref(),
            Some(&b"two"[..])
        );
        drop(accepted_first);
        assert!(
            write_frame(&mut &first, b"gone").is_err()
                || read_frame(&mut &first).unwrap().is_none()
        );
        assert!(current_user_sid().unwrap().starts_with("S-1-"));
    }
}
