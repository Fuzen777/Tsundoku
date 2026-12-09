//! Data kept encrypted so only this Windows account on this PC can read it back (DPAPI): Tsundoku's Pixiv sign-in, a
//! torrent proxy's password. Elsewhere, where only the tests build, nothing is kept.

/// `data` encrypted so only this Windows account on this PC can read it back (DPAPI).
#[cfg(windows)]
pub(crate) fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).map_err(|error| error.to_string())?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: `input` points at `data`, which outlives the call and isn't written; `output` is filled by the call and
    // freed by `take_blob`.
    let done = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if done == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(take_blob(output))
}

/// What `protect` encrypted, read back.
#[cfg(windows)]
pub(crate) fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).map_err(|error| error.to_string())?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: as in `protect`.
    let done = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if done == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(take_blob(output))
}

/// A blob Windows allocated, copied out and freed.
#[cfg(windows)]
fn take_blob(blob: windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if blob.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: Windows gave `cbData` bytes at `pbData`, which stay until `LocalFree`.
    let copied = unsafe { std::slice::from_raw_parts(blob.pbData, blob.cbData as usize) }.to_vec();
    // SAFETY: `pbData` came from Windows' LocalAlloc and is freed once.
    unsafe { windows_sys::Win32::Foundation::LocalFree(blob.pbData.cast()) };
    copied
}

/// Tsundoku only runs on Windows; elsewhere, where only its tests build, nothing is kept.
#[cfg(not(windows))]
pub(crate) fn protect(_data: &[u8]) -> Result<Vec<u8>, String> {
    Err("only on Windows".to_owned())
}

#[cfg(not(windows))]
pub(crate) fn unprotect(_data: &[u8]) -> Result<Vec<u8>, String> {
    Err("only on Windows".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn keeps_data_encrypted_for_this_windows_account() {
        let sealed = protect(b"secret token").unwrap();
        assert!(!sealed.windows(6).any(|part| part == b"secret"));
        assert_eq!(unprotect(&sealed).unwrap(), b"secret token");
    }
}
