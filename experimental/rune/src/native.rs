//! Top-level windows in desktop Z order. No shell automation or calls into
//! another application's window procedure are needed to read its caption.

use std::collections::HashMap;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW,
    GetForegroundWindow, GetShellWindow, GetWindow, GetWindowLongW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow,
    ShowWindowAsync, WS_CHILD, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows_sys::core::BOOL;

use crate::model::Entry;

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

pub fn snapshot() -> Vec<Entry> {
    let mut handles = Vec::<HWND>::with_capacity(128);
    // EnumWindows calls collect synchronously. Keep all decoding and process
    // queries outside the callback and preserve the order of handles returned.
    let data = &mut handles as *mut Vec<HWND> as LPARAM;
    if unsafe { EnumWindows(Some(collect), data) } == 0 {
        return Vec::new();
    }

    let shell = unsafe { GetShellWindow() };
    // Explorer can own many folder windows. Query each PID once per snapshot
    // and discard the names afterwards because PIDs can be recycled.
    let mut names = HashMap::new();
    let mut path = vec![0u16; 32_768];
    let mut entries = Vec::new();
    for hwnd in handles {
        let Some((pid, folder)) = switchable_window(hwnd, shell) else {
            continue;
        };
        let mut caption = [0u16; 1024];
        // For a foreign HWND, GetWindowTextW reads Windows' stored caption
        // even if the application is hung. Own windows were excluded above.
        let len = unsafe { GetWindowTextW(hwnd, caption.as_mut_ptr(), caption.len() as i32) };
        if len <= 0 {
            continue;
        }
        let text = String::from_utf16_lossy(&caption[..len as usize]);
        let title = text.trim();
        if title.is_empty() {
            continue;
        }
        let mut process = names
            .entry(pid)
            .or_insert_with(|| process_name(pid, &mut path).unwrap_or_else(|| format!("PID {pid}")))
            .clone();
        // Keep the frame PID for HWND validation. Its name is shared by many
        // different UWP apps, so use the hosted process for display/search.
        if process.eq_ignore_ascii_case("ApplicationFrameHost")
            && let Some(child) = hosted_app(hwnd, pid)
        {
            process = names
                .entry(child)
                .or_insert_with(|| {
                    process_name(child, &mut path).unwrap_or_else(|| format!("PID {child}"))
                })
                .clone();
        }
        let minimized = unsafe { IsIconic(hwnd) != 0 };
        if window_pid(hwnd) == Some(pid) {
            entries.push(Entry {
                hwnd: hwnd as isize,
                pid,
                title: title.replace(['\r', '\n', '\t'], " "),
                process,
                minimized,
                folder,
            });
        }
    }
    entries
}

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: snapshot lends its vector exclusively for this enumeration.
    let handles = unsafe { &mut *(data as *mut Vec<HWND>) };
    if handles.try_reserve(1).is_err() {
        return 0;
    }
    handles.push(hwnd);
    1
}

pub(super) fn window_pid(hwnd: HWND) -> Option<u32> {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    (thread != 0 && pid != 0).then_some(pid)
}

pub(super) fn hosted_app(frame: HWND, pid: u32) -> Option<u32> {
    unsafe extern "system" fn find(child: HWND, data: LPARAM) -> BOOL {
        let mut class = [0u16; 64];
        let len = unsafe { GetClassNameW(child, class.as_mut_ptr(), class.len() as i32) };
        if len > 0
            && class[..len as usize]
                .iter()
                .copied()
                .eq("Windows.UI.Core.CoreWindow".encode_utf16())
        {
            // EnumChildWindows calls us synchronously with a pointer to the
            // local below. Do not send messages to the hosted application.
            unsafe { *(data as *mut HWND) = child };
            return 0;
        }
        1
    }
    let mut child: HWND = std::ptr::null_mut();
    unsafe { EnumChildWindows(frame, Some(find), &mut child as *mut HWND as LPARAM) };
    if child.is_null() {
        return None;
    }
    window_pid(child).filter(|&n| n != pid)
}

pub(super) fn switchable_window(hwnd: HWND, shell: HWND) -> Option<(u32, bool)> {
    if hwnd.is_null() || hwnd == shell || unsafe { IsWindowVisible(hwnd) } == 0 {
        return None;
    }
    let pid = window_pid(hwnd)?;
    if pid == std::process::id()
        || unsafe { GetWindowLongW(hwnd, GWL_STYLE) as u32 } & WS_CHILD != 0
    {
        return None;
    }
    let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 };
    if ex & WS_EX_APPWINDOW == 0
        && (ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0
            || !unsafe { GetWindow(hwnd, GW_OWNER) }.is_null())
    {
        return None;
    }
    let mut class = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    if len <= 0 {
        return None;
    }
    let class = String::from_utf16_lossy(&class[..len as usize]);
    if shell_class(&class) {
        return None;
    }
    let mut cloaked = 0u32;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    if hr == 0 && cloaked != 0 {
        return None;
    }
    Some((pid, folder_class(&class)))
}

fn folder_class(class: &str) -> bool {
    class.eq_ignore_ascii_case("CabinetWClass") || class.eq_ignore_ascii_case("ExploreWClass")
}

fn shell_class(class: &str) -> bool {
    // Explorer folder windows (CabinetWClass) are ordinary switch targets.
    [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "DV2ControlHost",
        "MsgrIMEWindowClass",
        "SysShadow",
        "DummyDWMListenerWindow",
        "Windows.Internal.Shell.TabProxyWindow",
        "MultitaskingViewFrame",
        "ForegroundStaging",
        "Windows.UI.Core.CoreWindow",
        "Shell_InputSwitchTopLevelWindow",
        "ApplicationManager_DesktopShellWindow",
    ]
    .iter()
    .any(|name| class.eq_ignore_ascii_case(name))
}

pub(super) fn process_name(pid: u32, path: &mut [u16]) -> Option<String> {
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return None;
    }
    // SAFETY: OpenProcess just returned a new, exclusively owned handle.
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let image = image_name(&process, path)?;
    Some(
        Path::new(&image)
            .file_stem()?
            .to_string_lossy()
            .into_owned(),
    )
}

pub(super) fn image_name(process: &OwnedHandle, path: &mut [u16]) -> Option<String> {
    let mut len = path.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut len)
    } == 0
    {
        return None;
    }
    String::from_utf16(&path[..len as usize]).ok()
}

pub(super) fn is_current(entry: &Entry) -> bool {
    switchable_window(entry.hwnd as HWND, unsafe { GetShellWindow() })
        == Some((entry.pid, entry.folder))
}

/// Returns whether Windows accepted foreground activation. Windows may deny
/// it under foreground-lock or integrity rules. Never attach input queues.
pub fn activate(entry: &Entry) -> bool {
    let hwnd = entry.hwnd as HWND;
    if !is_current(entry) {
        return false;
    }
    // Only restore a currently minimized target. Showing a visible one again
    // can change its maximized or snapped bounds.
    let minimized = unsafe { IsIconic(hwnd) != 0 };
    if window_pid(hwnd) != Some(entry.pid) {
        return false;
    }
    if minimized
        && (unsafe { ShowWindowAsync(hwnd, SW_RESTORE) } == 0
            || window_pid(hwnd) != Some(entry.pid))
    {
        return false;
    }
    unsafe { SetForegroundWindow(hwnd) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_folders_survive_shell_filtering() {
        assert!(folder_class("CabinetWClass"));
        assert!(folder_class("ExploreWClass"));
        assert!(!folder_class("Shell_TrayWnd"));
        assert!(!shell_class("CabinetWClass"));
        assert!(!shell_class("ExploreWClass"));
        assert!(shell_class("shell_traywnd"));
        assert!(shell_class("WorkerW"));
        assert!(shell_class("Windows.Internal.Shell.TabProxyWindow"));
    }

    #[test]
    fn reads_executable_stem_for_the_test_process() {
        let image = std::env::current_exe().unwrap();
        let expected = image.file_stem().unwrap().to_string_lossy();
        let actual = process_name(std::process::id(), &mut [0; 32_768]).unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn activation_rejects_a_missing_window() {
        assert!(!activate(&Entry {
            hwnd: 0,
            pid: 123,
            title: "Closed window".into(),
            process: "explorer".into(),
            minimized: true,
            folder: true,
        }));
    }
}
