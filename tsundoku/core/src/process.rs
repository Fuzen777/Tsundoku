//! The one place that starts external programs (yt-dlp, ffmpeg, Deno, gallery-dl). Each starts without a console window
//! and, on Windows, inside a job object, so ending it also ends every process it started (yt-dlp's ffmpeg) and nothing
//! outlives the app. Its output is read line by line as it comes. Every run is counted while it lasts, so a tool's
//! folder is never replaced under a program running from it (`unless_running_from`). While the debug log is on, each
//! run writes a line when it starts and one when it ends, with its last error lines when it failed (`RunLog`).

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::cancel::CancelToken;
use crate::debug_log::{self, Area};
use crate::passwords;
use crate::sync::lock;

/// How often a running program is checked for cancellation, its time limit and its end.
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// The program of every run in progress, from just before it starts until it and everything it started have ended.
/// Windows lets a folder be renamed while a program in it runs, so this, not the rename failing, is what keeps an update
/// from swapping a tool's folder under a running copy.
static RUNNING_PROGRAMS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Bytes the runs that aren't downloads (reading a link, checking a feed) sent and received over the network, added
/// up as they run: what the title bar counts as background traffic (`background_traffic`).
static BACKGROUND_TRAFFIC: AtomicU64 = AtomicU64::new(0);

/// Everything the runs that aren't downloads sent and received so far, in bytes, from the start of the app: a counter
/// that only grows, which `RollingRate` turns into a speed. A download's run shows its own speed instead.
pub fn background_traffic() -> u64 {
    BACKGROUND_TRAFFIC.load(Ordering::Relaxed)
}

/// What a run and everything it started moved so far, as Windows counts it for its job object. Windows counts
/// reading and writing files apart from everything else, where sockets fall: `other` is, in practice, what the
/// programs sent and received over the network (with the odd device request), and unlike `written` it never counts
/// a PyInstaller tool unpacking itself at start, so it's what a speed comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct JobIo {
    pub read: u64,
    pub written: u64,
    pub other: u64,
}

/// Runs `work` unless a program inside `folder` is running, and returns what it returned, or `None` without running it.
/// No program starts while `work` runs, so one started right after runs whatever `work` left in the folder.
pub(crate) fn unless_running_from<T>(folder: &Path, work: impl FnOnce() -> T) -> Option<T> {
    let running = lock(&RUNNING_PROGRAMS);
    if running.iter().any(|program| program.starts_with(folder)) {
        return None;
    }
    let result = work();
    drop(running);
    Some(result)
}

/// Whether a program inside `folder` is running now.
pub(crate) fn is_running_from(folder: &Path) -> bool {
    unless_running_from(folder, || ()).is_none()
}

/// A run counted in `RUNNING_PROGRAMS` until it's dropped.
struct RunningProgram {
    program: PathBuf,
}

impl RunningProgram {
    /// Counts a run of `program`. Waits while `unless_running_from` works, so a program never starts mid-swap.
    fn register(program: &Path) -> Self {
        lock(&RUNNING_PROGRAMS).push(program.to_path_buf());
        Self {
            program: program.to_path_buf(),
        }
    }
}

impl Drop for RunningProgram {
    fn drop(&mut self) {
        let mut running = lock(&RUNNING_PROGRAMS);
        if let Some(index) = running.iter().position(|program| *program == self.program) {
            running.swap_remove(index);
        }
    }
}

/// A program to run, with its arguments and any environment variables it gets besides the app's own.
#[derive(Debug, Clone)]
pub struct ProgramCommand {
    program: PathBuf,
    args: Vec<OsString>,
    variables: Vec<(OsString, OsString)>,
    /// A download's run, whose runner shows its speed: left out of the background traffic.
    download: bool,
}

impl ProgramCommand {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            variables: Vec::new(),
            download: false,
        }
    }

    /// Marks a download's run: its runner shows its speed, so it's left out of the background traffic.
    pub fn download(mut self) -> Self {
        self.download = true;
        self
    }

    /// Sets an environment variable for the program and what it starts, such as `DENO_DIR` for the Deno yt-dlp runs.
    pub fn variable(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.variables.push((name.into(), value.into()));
        self
    }

    pub fn variables(&self) -> &[(OsString, OsString)] {
        &self.variables
    }

    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    pub fn arguments(&self) -> &[OsString] {
        &self.args
    }
}

/// One line a program wrote. A carriage return also ends a line, so progress drawn in place arrives line by line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputLine {
    Stdout(String),
    Stderr(String),
}

impl OutputLine {
    pub fn text(&self) -> &str {
        match self {
            Self::Stdout(text) | Self::Stderr(text) => text,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("couldn't start {program}: {source}")]
    Start { program: PathBuf, source: io::Error },
    #[error("cancelled")]
    Cancelled,
    #[error("didn't finish in time")]
    TimedOut,
    #[error("couldn't wait for the program: {0}")]
    Wait(io::Error),
}

/// A finished program's exit status and everything it wrote.
#[derive(Debug)]
pub struct CollectedOutput {
    pub status: ExitStatus,
    pub lines: Vec<OutputLine>,
}

impl CollectedOutput {
    pub fn stdout(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().filter_map(|line| match line {
            OutputLine::Stdout(text) => Some(text.as_str()),
            OutputLine::Stderr(_) => None,
        })
    }

    /// The last line it wrote to either output, which is usually the error when it failed.
    pub fn last_line(&self) -> Option<&str> {
        self.lines.last().map(OutputLine::text)
    }
}

/// One event emitted while a program runs (`run_events`): a line it wrote, or a periodic poll tick, with what the
/// run moved so far where Windows tells it (`None` elsewhere, or if it can't be read).
pub enum RunEvent {
    Line(OutputLine),
    Tick(Option<JobIo>),
}

/// Runs a program to its end, handing each line it writes to `on_line`. Ends it, and everything it started, when
/// `cancel` is set or after `timeout`.
pub fn run(
    command: &ProgramCommand,
    cancel: &CancelToken,
    timeout: Option<Duration>,
    mut on_line: impl FnMut(OutputLine),
) -> Result<ExitStatus, RunError> {
    run_events(command, cancel, timeout, |event| {
        if let RunEvent::Line(line) = event {
            on_line(line);
        }
    })
}

/// Adds what a run that isn't a download moved since its last poll to the background traffic.
struct BackgroundCount {
    counted: u64,
}

impl BackgroundCount {
    fn add(&mut self, io: Option<JobIo>) {
        let Some(io) = io else { return };
        let grown = io.other.saturating_sub(self.counted);
        if grown > 0 {
            self.counted = io.other;
            BACKGROUND_TRAFFIC.fetch_add(grown, Ordering::Relaxed);
        }
    }
}

/// Runs a program to its end, handing each output line and periodic poll tick to `on_event`. Ends it, and
/// everything it started, when `cancel` is set or after `timeout`.
pub fn run_events(
    command: &ProgramCommand,
    cancel: &CancelToken,
    timeout: Option<Duration>,
    mut on_event: impl FnMut(RunEvent),
) -> Result<ExitStatus, RunError> {
    let mut logged = RunLog::start(command);
    let outcome = run_to_end(command, cancel, timeout, |event| {
        if let (Some(logged), RunEvent::Line(line)) = (&mut logged, &event) {
            logged.saw(line);
        }
        on_event(event);
    });
    if let Some(logged) = logged {
        logged.end(&outcome);
    }
    outcome
}

fn run_to_end(
    command: &ProgramCommand,
    cancel: &CancelToken,
    timeout: Option<Duration>,
    mut on_event: impl FnMut(RunEvent),
) -> Result<ExitStatus, RunError> {
    let started = Instant::now();
    // Dropped last, once the program and everything it started have ended.
    let _running = RunningProgram::register(&command.program);
    let mut process = SpawnedProcess::start(command)?;
    let (sender, lines) = mpsc::channel();
    if let Some(stdout) = process.child.stdout.take() {
        forward_lines(stdout, OutputLine::Stdout, sender.clone());
    }
    if let Some(stderr) = process.child.stderr.take() {
        forward_lines(stderr, OutputLine::Stderr, sender);
    }

    let mut background = (!command.download).then_some(BackgroundCount { counted: 0 });
    let mut poll = |process: &SpawnedProcess| {
        let io = process.tree.io();
        if let Some(background) = &mut background {
            background.add(io);
        }
        io
    };
    let mut stopped_because = None;
    loop {
        // The channel closes once both outputs are closed, which is when the program and everything it started ended.
        match lines.recv_timeout(POLL_INTERVAL) {
            Ok(line) => {
                on_event(RunEvent::Line(line));
                if stopped_because.is_none() {
                    on_event(RunEvent::Tick(poll(&process)));
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                // Something it started may outlive it and hold its output open; end that too, so reading stops.
                if process.has_exited() {
                    poll(&process);
                    process.end_tree();
                } else if stopped_because.is_none() {
                    on_event(RunEvent::Tick(poll(&process)));
                }
            }
        }
        if stopped_because.is_none() {
            if cancel.is_cancelled() {
                stopped_because = Some(RunError::Cancelled);
            } else if timeout.is_some_and(|limit| started.elapsed() >= limit) {
                stopped_because = Some(RunError::TimedOut);
            }
            if stopped_because.is_some() {
                process.end_tree();
            }
        }
    }

    let status = process.child.wait().map_err(RunError::Wait)?;
    match stopped_because {
        Some(reason) => Err(reason),
        None => Ok(status),
    }
}

/// A run as the debug log tells it: its program's name, when it started, and its last lines of errors.
struct RunLog {
    name: String,
    started: Instant,
    errors: VecDeque<String>,
}

impl RunLog {
    /// How many of a run's last error lines the debug log keeps.
    const ERROR_LINES: usize = 12;

    /// Writes that `command` starts, with its arguments (passwords blanked out), while the debug log is on.
    fn start(command: &ProgramCommand) -> Option<Self> {
        if !debug_log::writing() {
            return None;
        }
        let name = command.program.file_stem().map_or_else(
            || command.program.display().to_string(),
            |stem| stem.to_string_lossy().into_owned(),
        );
        let arguments: Vec<String> = command
            .args
            .iter()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        debug_log::write(
            Area::Tool,
            format_args!("{name} started: {}", shown_arguments(&arguments)),
        );
        Some(Self {
            name,
            started: Instant::now(),
            errors: VecDeque::new(),
        })
    }

    fn saw(&mut self, line: &OutputLine) {
        if let OutputLine::Stderr(text) = line {
            if self.errors.len() == Self::ERROR_LINES {
                self.errors.pop_front();
            }
            self.errors.push_back(text.clone());
        }
    }

    /// Writes how the run ended and how long it took. A run that failed adds its last error lines; one that worked,
    /// its warnings and errors among them.
    fn end(self, outcome: &Result<ExitStatus, RunError>) {
        let seconds = self.started.elapsed().as_secs_f64();
        let (how, failed) = match outcome {
            Ok(status) if status.success() => ("ended".to_owned(), false),
            Ok(status) => (
                status.code().map_or_else(
                    || "ended".to_owned(),
                    |code| format!("failed with code {code}"),
                ),
                true,
            ),
            Err(error) => (format!("stopped: {error}"), true),
        };
        let errors: Vec<&str> = self
            .errors
            .iter()
            .map(String::as_str)
            .filter(|line| failed || line.starts_with("WARNING") || line.starts_with("ERROR"))
            .collect();
        let shown = if errors.is_empty() {
            String::new()
        } else {
            format!("\n{}", errors.join("\n"))
        };
        debug_log::write(
            Area::Tool,
            format_args!("{} {how} after {seconds:.1} s{shown}", self.name),
        );
    }
}

/// A run's arguments for the debug log, with any password blanked out: yt-dlp's video password
/// (`passwords::hidden_in_arguments`), and its account's or Adobe Pass's, which a preset's extra arguments could give.
fn shown_arguments(arguments: &[String]) -> String {
    const PASSWORD_OPTIONS: [&str; 4] = ["--password", "-p", "--ap-password", "--twofactor"];
    let mut hidden = Vec::with_capacity(arguments.len());
    let mut hide_next = false;
    for argument in arguments {
        if hide_next {
            hidden.push(passwords::PASSWORD_PLACEHOLDER.to_owned());
            hide_next = false;
        } else if let Some((option, _)) = argument.split_once('=')
            && PASSWORD_OPTIONS.contains(&option)
        {
            hidden.push(format!("{option}={}", passwords::PASSWORD_PLACEHOLDER));
        } else {
            hide_next = PASSWORD_OPTIONS.contains(&argument.as_str());
            hidden.push(argument.clone());
        }
    }
    passwords::hidden_in_arguments(&hidden)
}

/// Runs a program to its end and returns everything it wrote. Ends it after `timeout`.
pub fn run_collecting(
    command: &ProgramCommand,
    timeout: Duration,
) -> Result<CollectedOutput, RunError> {
    run_collecting_with_cancel(command, &CancelToken::new(), timeout)
}

/// Like `run_collecting`, and can be cancelled.
pub fn run_collecting_with_cancel(
    command: &ProgramCommand,
    cancel: &CancelToken,
    timeout: Duration,
) -> Result<CollectedOutput, RunError> {
    let mut lines = Vec::new();
    let status = run(command, cancel, Some(timeout), |line| lines.push(line))?;
    Ok(CollectedOutput { status, lines })
}

/// Reads `source` on its own thread and sends each line, until the output closes or nobody listens anymore.
fn forward_lines(
    source: impl Read + Send + 'static,
    wrap: fn(String) -> OutputLine,
    sender: Sender<OutputLine>,
) {
    thread::spawn(move || {
        let mut reader = BufReader::new(source);
        let mut buffer = Vec::new();
        loop {
            buffer.clear();
            match reader.read_until(b'\n', &mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    for segment in buffer.split(|&byte| byte == b'\n' || byte == b'\r') {
                        if segment.is_empty() {
                            continue;
                        }
                        let line = wrap(String::from_utf8_lossy(segment).into_owned());
                        if sender.send(line).is_err() {
                            return;
                        }
                    }
                }
            }
        }
    });
}

struct SpawnedProcess {
    child: Child,
    /// Dropping it (on Windows, closing the job) ends anything still running in it.
    tree: process_tree::ProcessTree,
}

impl SpawnedProcess {
    fn start(command: &ProgramCommand) -> Result<Self, RunError> {
        let mut std_command = Command::new(&command.program);
        std_command
            .args(&command.args)
            .envs(command.variables.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let (child, tree) =
            process_tree::spawn(&mut std_command).map_err(|source| RunError::Start {
                program: command.program.clone(),
                source,
            })?;
        Ok(Self { child, tree })
    }

    fn has_exited(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    /// Ends the program and everything it started.
    fn end_tree(&mut self) {
        self.tree.end(&mut self.child);
    }
}

#[cfg(windows)]
mod process_tree {
    use std::io;
    use std::mem;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use std::ptr;

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectBasicAndIoAccountingInformation, JobObjectExtendedLimitInformation,
        QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
    };

    use super::JobIo;
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    };

    /// The job object holding a program and everything it starts. Closing it, when this is dropped, ends them all.
    pub struct ProcessTree {
        job: OwnedHandle,
    }

    impl ProcessTree {
        /// Ends every process in the job, `child` included.
        pub fn end(&self, _child: &mut Child) {
            // SAFETY: `job` is a job object handle this struct owns, open until it's dropped.
            unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) };
        }

        /// What every process the job has held so far moved, ended ones included.
        pub fn io(&self) -> Option<JobIo> {
            let mut info = JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION::default();
            // SAFETY: `job` is open; the pointer and size describe `info`, which outlives the call.
            let read = unsafe {
                QueryInformationJobObject(
                    self.job.as_raw_handle(),
                    JobObjectBasicAndIoAccountingInformation,
                    (&raw mut info).cast(),
                    mem::size_of::<JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION>() as u32,
                    ptr::null_mut(),
                )
            };
            (read != 0).then_some(JobIo {
                read: info.IoInfo.ReadTransferCount,
                written: info.IoInfo.WriteTransferCount,
                other: info.IoInfo.OtherTransferCount,
            })
        }
    }

    /// Starts the program without a console window, inside a new job object. It starts suspended so it can't start
    /// anything before it's in the job, and is resumed once it is.
    pub fn spawn(command: &mut Command) -> io::Result<(Child, ProcessTree)> {
        let job = create_job()?;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        let mut child = command.spawn()?;

        // SAFETY: both handles are open: the job is owned above, the process handle by `child`.
        let assigned =
            unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } != 0;
        let started = if assigned {
            resume_threads(child.id())
        } else {
            Err(io::Error::last_os_error())
        };
        if let Err(error) = started {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Ok((child, ProcessTree { job }))
    }

    fn create_job() -> io::Result<OwnedHandle> {
        // SAFETY: null attributes and name are allowed: a default, unnamed job.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `handle` is a new, valid handle that nothing else owns.
        let job = unsafe { OwnedHandle::from_raw_handle(handle) };

        // SAFETY: the struct is plain data, for which all zeros is a valid value.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the pointer and size describe `limits`, which outlives the call.
        let set = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    /// Resumes the threads of a process started suspended (just its main thread, in practice).
    fn resume_threads(process_id: u32) -> io::Result<()> {
        // SAFETY: a plain call; the result is checked below.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `snapshot` is a new, valid handle that nothing else owns.
        let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };

        // SAFETY: the struct is plain data, for which all zeros is a valid value.
        let mut entry: THREADENTRY32 = unsafe { mem::zeroed() };
        entry.dwSize = mem::size_of::<THREADENTRY32>() as u32;
        let mut resumed_any = false;
        // SAFETY: `entry` is a valid THREADENTRY32 with its size set, as the API requires.
        let mut has_entry = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } != 0;
        while has_entry {
            if entry.th32OwnerProcessID == process_id {
                // SAFETY: a plain call; the result is checked below.
                let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if !thread.is_null() {
                    // SAFETY: `thread` is a new, valid handle that nothing else owns.
                    let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
                    // SAFETY: `thread` is open with THREAD_SUSPEND_RESUME access.
                    resumed_any |= unsafe { ResumeThread(thread.as_raw_handle()) } != u32::MAX;
                }
            }
            // SAFETY: as for Thread32First.
            has_entry = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } != 0;
        }

        if resumed_any {
            Ok(())
        } else {
            Err(io::Error::other(
                "couldn't resume the program after starting it",
            ))
        }
    }
}

#[cfg(not(windows))]
mod process_tree {
    use std::io;
    use std::process::{Child, Command};

    /// Without job objects, only the program itself is ended.
    pub struct ProcessTree;

    impl ProcessTree {
        pub fn end(&self, child: &mut Child) {
            let _ = child.kill();
        }

        pub fn io(&self) -> Option<super::JobIo> {
            None
        }
    }

    pub fn spawn(command: &mut Command) -> io::Result<(Child, ProcessTree)> {
        Ok((command.spawn()?, ProcessTree))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn cmd(script: &str) -> ProgramCommand {
        ProgramCommand::new("cmd.exe").args(["/d", "/c", script])
    }

    #[test]
    fn the_debug_log_never_shows_a_password_in_arguments() {
        let arguments: Vec<String> = [
            "--video-password",
            "secret1",
            "--password=secret2",
            "-p",
            "secret3",
            "--ap-password",
            "secret4",
            "--username",
            "someone",
            "https://vimeo.com/1",
        ]
        .map(str::to_owned)
        .to_vec();
        let shown = shown_arguments(&arguments);
        assert_eq!(
            shown,
            "--video-password <password> --password=<password> -p <password> --ap-password <password> \
             --username someone https://vimeo.com/1"
        );
    }

    #[test]
    fn collects_both_outputs_line_by_line() {
        let output = run_collecting(
            &cmd("echo first&& 1>&2 echo second&& echo third"),
            Duration::from_secs(10),
        )
        .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout().collect::<Vec<_>>(), ["first", "third"]);
        assert!(output.lines.contains(&OutputLine::Stderr("second".into())));
    }

    #[test]
    fn reports_the_exit_code() {
        let output = run_collecting(&cmd("exit 3"), Duration::from_secs(10)).unwrap();
        assert_eq!(output.status.code(), Some(3));
    }

    #[test]
    fn a_missing_program_fails_to_start() {
        let error = run_collecting(
            &ProgramCommand::new(r"C:\does\not\exist.exe"),
            Duration::from_secs(10),
        )
        .unwrap_err();
        assert!(
            matches!(error, RunError::Start { source, .. } if source.kind() == io::ErrorKind::NotFound)
        );
    }

    #[test]
    fn a_timeout_ends_the_program() {
        let started = Instant::now();
        let error =
            run_collecting(&cmd("ping -n 30 127.0.0.1"), Duration::from_millis(300)).unwrap_err();
        assert!(matches!(error, RunError::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    /// cmd.exe starts ping, which holds the output open: the run only ends quickly if ping is ended with cmd.exe.
    #[test]
    fn cancelling_ends_everything_the_program_started() {
        let cancel = CancelToken::new();
        let canceller = cancel.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(500));
            canceller.cancel();
        });

        let started = Instant::now();
        let error = run(&cmd("ping -n 30 127.0.0.1"), &cancel, None, |_| {}).unwrap_err();
        assert!(matches!(error, RunError::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_folder_is_held_off_while_a_program_in_it_counts_as_running() {
        let folder = Path::new(r"C:\Test Tools\gallery-dl");
        let running = RunningProgram::register(&folder.join("gallery-dl.exe"));
        assert_eq!(unless_running_from(folder, || "swapped"), None);
        assert!(is_running_from(folder));
        assert_eq!(
            unless_running_from(Path::new(r"C:\Test Tools\yt-dlp"), || "swapped"),
            Some("swapped"),
            "another tool's folder"
        );

        drop(running);
        assert_eq!(unless_running_from(folder, || "swapped"), Some("swapped"));
    }

    #[test]
    fn a_program_counts_as_running_until_its_run_ends() {
        let shell = PathBuf::from(std::env::var_os("ComSpec").expect("Windows sets ComSpec"));
        let folder = shell.parent().unwrap().to_path_buf();
        let cancel = CancelToken::new();
        let run_cancel = cancel.clone();
        let runner = thread::spawn(move || {
            let command = ProgramCommand::new(shell).args(["/d", "/c", "ping -n 30 127.0.0.1"]);
            run(&command, &run_cancel, None, |_| {})
        });

        let deadline = Instant::now() + Duration::from_secs(10);
        while !is_running_from(&folder) {
            assert!(Instant::now() < deadline, "the run never counted");
            thread::sleep(Duration::from_millis(10));
        }
        cancel.cancel();
        assert!(matches!(runner.join().unwrap(), Err(RunError::Cancelled)));
        assert!(!is_running_from(&folder));
    }

    #[test]
    fn emits_periodic_ticks_while_a_program_runs() {
        let cancel = CancelToken::new();
        let mut ticks = 0u32;
        let mut last_io = None;
        let status = run_events(
            &cmd("ping -n 2 127.0.0.1"),
            &cancel,
            Some(Duration::from_secs(10)),
            |event| {
                if let RunEvent::Tick(io) = event {
                    ticks += 1;
                    last_io = io.or(last_io);
                }
            },
        )
        .unwrap();
        assert!(status.success());
        assert!(ticks >= 1, "expected at least one tick during child run");
        // Windows tells what the job moved: cmd.exe at least read its own files.
        let io = last_io.expect("the job's counters");
        assert!(io.read + io.other > 0, "{io:?}");
    }
}
