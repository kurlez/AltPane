//! Opt-in sign-in startup for this user's Rune build. Keep the WPF app's
//! separate "AltPane" value intact, including when the experiment is removed.
use std::{os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
            RegSetKeyValueW,
        },
    },
    core::{PCWSTR, w},
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("AltPaneRune");

/// Read the actual registration, so the user can still remove an entry
/// pointing at an older copy of the executable after a manual upgrade.
pub fn enabled() -> bool {
    let mut bytes = 0;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut bytes,
        )
    };
    status == ERROR_SUCCESS && bytes > size_of::<u16>() as u32
}

fn command(exe: &Path) -> Option<Vec<u16>> {
    if !exe.is_absolute() {
        return None;
    }
    let mut value = vec![u16::from(b'"')];
    for unit in exe.as_os_str().encode_wide() {
        if unit == 0 || unit == u16::from(b'"') {
            return None;
        }
        value.push(unit);
    }
    value.extend("\" --background".encode_utf16());
    // Run values have a documented 260-character command-line limit.
    if value.len() > 260 {
        return None;
    }
    value.push(0);
    Some(value)
}

/// Called only in response to an explicit settings change.
pub fn set(enabled: bool) -> bool {
    if !enabled {
        let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) };
        return matches!(result, ERROR_SUCCESS | ERROR_FILE_NOT_FOUND);
    }
    let Some(value) = std::env::current_exe().ok().and_then(|exe| command(&exe)) else {
        return false;
    };
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            REG_SZ,
            value.as_ptr().cast(),
            size_of_val(value.as_slice()) as u32,
        ) == ERROR_SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_quotes_the_full_path_separately_from_the_flag() {
        let value = command(Path::new(r"C:\应用 程序\AltPane-Rune.exe")).unwrap();
        assert_eq!(
            String::from_utf16(&value).unwrap(),
            "\"C:\\应用 程序\\AltPane-Rune.exe\" --background\0"
        );
    }

    #[test]
    fn rejects_unusable_commands_instead_of_truncating_them() {
        for path in ["relative.exe", "C:\\bad\"argument.exe", "C:\\bad\0name.exe"] {
            assert!(command(Path::new(path)).is_none());
        }
        let path = format!("C:\\{}.exe", "文".repeat(250));
        assert!(command(Path::new(&path)).is_none());
    }
}
