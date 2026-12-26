//! The bits of Windows that have no crate here.

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, GetLastError, HANDLE, LocalFree};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, MB_ICONERROR, MB_OK, MessageBoxW};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Whether a window with exactly this title is open. Asks for the title only: the game's process is
/// never opened (the anti-cheat rules in CLAUDE.md).
pub fn window_open(title: &str) -> bool {
    !unsafe { FindWindowW(std::ptr::null(), wide(title).as_ptr()) }.is_null()
}

/// False if another copy of the app is running, also after a moment: one that has just moved to its
/// folder starts while the download is still ending.
pub fn only_copy(name: &str) -> Option<OnlyCopy> {
    let name = wide(&format!("Local\\{name}"));
    for _ in 0..15 {
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        let taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if !handle.is_null() && !taken {
            return Some(OnlyCopy(handle));
        }
        // Or this one would keep it taken.
        unsafe { CloseHandle(handle) };
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    None
}

/// No other copy starts while this exists.
pub struct OnlyCopy(HANDLE);

impl Drop for OnlyCopy {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub fn message_box(title: &str, text: &str) {
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide(title).as_ptr(), MB_OK | MB_ICONERROR) };
}

/// In the default browser.
pub fn open(address: &str) -> Result<(), String> {
    let opened = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", address]).spawn();
    opened.map(drop).map_err(|err| format!("couldn't open the browser: {err}"))
}

/// Has Windows run `command` when this user logs in, or no longer (None). Needs no admin rights.
pub fn start_with_windows(name: &str, command: Option<&str>) -> Result<(), String> {
    let (run, name) = (wide(RUN), wide(name));
    let result = match command {
        Some(command) => write(&run, &name, command),
        None => match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, run.as_ptr(), name.as_ptr()) } {
            ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
            result => result,
        },
    };
    if result == ERROR_SUCCESS { Ok(()) } else { Err(std::io::Error::from_raw_os_error(result as i32).to_string()) }
}

pub fn starts_with_windows(name: &str) -> bool {
    exists(&wide(RUN), &wide(name))
}

/// What Windows' list of installed apps says, if the installer put the app there (AppId in
/// ../installer.iss).
pub fn installed_version(name: &str, version: &str) {
    let key = wide(&format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{name}_is1"));
    let value = wide("DisplayVersion");
    if exists(&key, &value) {
        write(&key, &value, version);
    }
}

fn write(key: &[u16], value: &[u16], text: &str) -> u32 {
    let text = wide(text);
    let bytes = (text.len() * 2) as u32;
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, text.as_ptr().cast(), bytes) }
}

fn exists(key: &[u16], value: &[u16]) -> bool {
    let (nothing, no_type, no_size) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, no_type, nothing, no_size) };
    result == ERROR_SUCCESS
}

/// Encrypts for this Windows user on this PC.
pub fn lock(plain: &[u8]) -> Option<Vec<u8>> {
    crypt(plain, |from, to| unsafe {
        CryptProtectData(from, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, to)
    })
}

pub fn unlock(locked: &[u8]) -> Option<Vec<u8>> {
    crypt(locked, |from, to| unsafe {
        CryptUnprotectData(from, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, to)
    })
}

fn crypt(from: &[u8], how: impl Fn(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> i32) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: from.len() as u32, pbData: from.as_ptr().cast_mut() };
    let mut to = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    if how(&from, &mut to) == 0 {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(to.pbData, to.cbData as usize) }.to_vec();
    unsafe { LocalFree(to.pbData.cast()) };
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks_and_unlocks() {
        let locked = lock(b"refresh1").unwrap();
        assert!(!locked.windows(8).any(|part| part == b"refresh1"));
        assert_eq!(unlock(&locked).unwrap(), b"refresh1");
        assert_eq!(unlock(b"something else"), None);
    }

    #[test]
    fn starts_with_windows_until_told_not_to() {
        let name = format!("deadlock-tooltips-test-{}", std::process::id());
        let entry = || {
            let asked = std::process::Command::new("reg").args(["query", &format!(r"HKCU\{RUN}"), "/v", &name]).output();
            String::from_utf8_lossy(&asked.unwrap().stdout).into_owned()
        };
        start_with_windows(&name, Some(r#""C:\nowhere\app.exe""#)).unwrap();
        let there = entry();
        assert!(starts_with_windows(&name));
        start_with_windows(&name, None).unwrap();
        assert!(there.contains(r#""C:\nowhere\app.exe""#), "{there}");
        assert!(!entry().contains("nowhere") && !starts_with_windows(&name));
        start_with_windows(&name, None).unwrap(); // already gone
    }

    #[test]
    fn finds_windows_by_their_whole_title() {
        assert!(!window_open("no window has this title 7391"));
    }
}
