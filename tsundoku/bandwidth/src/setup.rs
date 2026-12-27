//! Installing and removing the service, run once as admin from the app's copy of this program. The service runs from
//! its own copy under Program Files, which only an administrator can change: from the app's folder, any program could
//! swap it.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use std::{env, fs, io, ptr, thread};

use windows_service::service::{
    Service, ServiceAccess, ServiceErrorControl, ServiceInfo, ServiceStartType, ServiceState,
    ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_sys::Win32::Foundation::{ERROR_SERVICE_DOES_NOT_EXIST, HLOCAL, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Services::{
    ChangeServiceConfig2W, SERVICE_CONFIG_REQUIRED_PRIVILEGES_INFO,
    SERVICE_REQUIRED_PRIVILEGES_INFOW, SetServiceObjectSecurity,
};
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath};

use crate::{FOLDER_NAME, SERVICE_NAME, service};

const EXE_NAME: &str = "tsundoku-bandwidth-service.exe";
const DISPLAY_NAME: &str = "Tsundoku Bandwidth Service";
const DESCRIPTION: &str = "Measures what Tsundoku sends and receives, for its bandwidth meter. Runs only while Tsundoku \
    does. Turn it off in Tsundoku's settings to remove it.";
/// A Windows account with few rights, enough to read the trace.
const ACCOUNT: &str = r"NT AUTHORITY\LocalService";
/// Windows' usual rights over a service, plus one: the person signed in may start it (RP). It ends by itself.
const RIGHTS: &str = "D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPLOCRRC;;;IU)(A;;CCLCSWLOCRRC;;;SU)";
const STOP_WITHIN: Duration = Duration::from_secs(20);

/// A service error as Windows' own.
pub(crate) fn windows_error(error: windows_service::Error) -> io::Error {
    match error {
        windows_service::Error::Winapi(error) => error,
        other => io::Error::other(other),
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Program Files, as Windows says rather than the environment, which any program can set.
fn folder() -> io::Result<PathBuf> {
    let mut path = ptr::null_mut();
    // SAFETY: the text Windows gives is NUL-terminated and freed once, whatever the answer.
    unsafe {
        let code = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, ptr::null_mut(), &mut path);
        let found = if code == 0 {
            let length = (0..).take_while(|&index| *path.add(index) != 0).count();
            Ok(String::from_utf16_lossy(std::slice::from_raw_parts(
                path, length,
            )))
        } else {
            Err(io::Error::from_raw_os_error(code))
        };
        CoTaskMemFree(path.cast());
        Ok(PathBuf::from(found?).join(FOLDER_NAME))
    }
}

/// Installs the service, in place of one already there.
pub fn install() -> io::Result<()> {
    uninstall()?;
    let folder = folder()?;
    fs::create_dir_all(&folder)?;
    let exe = folder.join(EXE_NAME);
    fs::copy(env::current_exe()?, &exe)?;
    let installed = register(exe);
    if installed.is_err() {
        let _ = uninstall();
    }
    installed
}

fn register(exe: PathBuf) -> io::Result<()> {
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .map_err(windows_error)?;
    let service = manager
        .create_service(
            &ServiceInfo {
                name: SERVICE_NAME.into(),
                display_name: DISPLAY_NAME.into(),
                service_type: ServiceType::OWN_PROCESS,
                start_type: ServiceStartType::OnDemand,
                error_control: ServiceErrorControl::Normal,
                executable_path: exe,
                launch_arguments: vec![OsString::from("run")],
                dependencies: Vec::new(),
                account_name: Some(ACCOUNT.into()),
                account_password: None,
            },
            ServiceAccess::CHANGE_CONFIG | ServiceAccess::WRITE_DAC,
        )
        .map_err(windows_error)?;
    service
        .set_description(DESCRIPTION)
        .map_err(windows_error)?;
    keep_one_privilege(&service)?;
    let rights = wide(RIGHTS);
    let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: the text is NUL-terminated, the service is open with WRITE_DAC, and the descriptor made is freed once.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            rights.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let set =
            SetServiceObjectSecurity(service.raw_handle(), DACL_SECURITY_INFORMATION, descriptor);
        let error = io::Error::last_os_error();
        LocalFree(descriptor as HLOCAL);
        if set == 0 {
            return Err(error);
        }
    }
    Ok(())
}

/// Leaves the service only the privilege every program has.
fn keep_one_privilege(service: &Service) -> io::Result<()> {
    // A list of texts, ended by an empty one.
    let mut privileges = wide("SeChangeNotifyPrivilege\0");
    let info = SERVICE_REQUIRED_PRIVILEGES_INFOW {
        pmszRequiredPrivileges: privileges.as_mut_ptr(),
    };
    // SAFETY: the service is open to change, and the list outlives the call.
    if unsafe {
        ChangeServiceConfig2W(
            service.raw_handle(),
            SERVICE_CONFIG_REQUIRED_PRIVILEGES_INFO,
            (&raw const info).cast(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Removes the service, its folder and its trace. Nothing to remove isn't an error.
pub fn uninstall() -> io::Result<()> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .map_err(windows_error)?;
    let access = ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE;
    match manager
        .open_service(SERVICE_NAME, access)
        .map_err(windows_error)
    {
        Ok(service) => {
            // Refused when it isn't running, which is what's wanted.
            let _ = service.stop();
            let asked = Instant::now();
            while service.query_status().map_err(windows_error)?.current_state
                != ServiceState::Stopped
                && asked.elapsed() < STOP_WITHIN
            {
                thread::sleep(Duration::from_millis(100));
            }
            service.delete().map_err(windows_error)?;
        }
        Err(error) if error.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST.cast_signed()) => {}
        Err(error) => return Err(error),
    }
    service::stop_trace();
    let folder = folder()?;
    // Windows holds the program a moment after its service says it stopped.
    let asked = Instant::now();
    loop {
        match fs::remove_dir_all(&folder) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) if asked.elapsed() >= Duration::from_secs(5) => return Err(error),
            Err(_) => thread::sleep(Duration::from_millis(200)),
        }
    }
}
