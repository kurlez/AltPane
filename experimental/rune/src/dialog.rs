//! Ctrl+G for the modern common item dialog. Only the address band's own
//! editor receives text. Never submit the dialog, write the filename box,
//! post unscoped keystrokes or pass pointers in application-defined messages.
use std::{
    mem::size_of,
    os::windows::ffi::OsStrExt,
    path::{Component, Path, Prefix},
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM},
    UI::{
        Input::KeyboardAndMouse::{IsWindowEnabled, VK_RETURN},
        WindowsAndMessaging::*,
    },
};
use windows_sys::core::{BOOL, w};

const CHANGED: &str = "文件对话框已关闭或焦点已切换";
const NO_EDITOR: &str = "请先在文件对话框按 Ctrl+L 激活地址栏，再按 Ctrl+G";
const BLOCKED: &str = "文件对话框无响应或拒绝访问";
const INVALID: &str = "文件夹不存在或无法访问";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Target {
    dialog: isize,
    band: isize,
    pid: u32,
    tid: u32,
}

fn owner(window: HWND) -> (u32, u32) {
    let mut pid = 0;
    let tid = unsafe { GetWindowThreadProcessId(window, &mut pid) };
    (pid, tid)
}

fn class_is(window: HWND, expected: &str) -> bool {
    let mut buffer = [0u16; 64];
    let len = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    len > 0
        && buffer[..len as usize]
            .iter()
            .copied()
            .eq(expected.encode_utf16())
}

// FindWindowExW with a null title argument never queries another process's text.
// A null parent would start a desktop-wide search, so stop at a missing parent.
macro_rules! child {
    ($parent:expr, $class:literal) => {{
        let parent: HWND = $parent;
        if parent.is_null() {
            null_mut()
        } else {
            unsafe { FindWindowExW(parent, null_mut(), w!($class), std::ptr::null()) }
        }
    }};
}

// A #32770 by itself may just be a message box. Require the address band
// AND a file picker view/name control, independently of the UI language.
#[derive(Default)]
struct Probe {
    band: isize,
    file_picker: bool,
    count: u32,
}

unsafe extern "system" fn inspect(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: EnumChildWindows is synchronous and the caller owns the probe.
    let probe = unsafe { &mut *(data as *mut Probe) };
    probe.count += 1;
    if !probe.file_picker
        && (unsafe { GetDlgCtrlID(window) } == 0x47c || class_is(window, "DUIViewWndClassName"))
    {
        probe.file_picker = true;
    }
    if probe.band == 0 && class_is(window, "Address Band Root") {
        probe.band = window as isize;
    }
    (probe.count < 96 && !(probe.file_picker && probe.band != 0)) as BOOL
}

impl Target {
    pub fn hwnd(&self) -> isize {
        self.dialog
    }

    fn owns(&self, window: HWND) -> bool {
        !window.is_null() && owner(window) == (self.pid, self.tid)
    }

    fn live(&self) -> bool {
        let dialog = self.hwnd() as HWND;
        let band = self.band as HWND;
        self.owns(dialog)
            && self.owns(band)
            && class_is(dialog, "#32770")
            && class_is(band, "Address Band Root")
            && unsafe {
                IsChild(dialog, band) != 0
                    && IsWindowVisible(dialog) != 0
                    && IsWindowEnabled(dialog) != 0
            }
    }

    fn active(&self) -> bool {
        unsafe { GetForegroundWindow() == self.hwnd() as HWND && self.live() }
    }

    // Only a visible, focused Edit under the original Address Band Root is
    // eligible. A file name edit, search box, and newly opened dialog fail.
    fn editor(&self) -> Option<HWND> {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if !self.active()
            || unsafe { GetGUIThreadInfo(self.tid, &mut info) } == 0
            || info.hwndActive != self.dialog as HWND
            || !self.owns(info.hwndFocus)
        {
            return None;
        }
        let edit = info.hwndFocus;
        (class_is(edit, "Edit")
            && unsafe {
                IsChild(self.band as HWND, edit) != 0
                    && IsWindowVisible(edit) != 0
                    && IsWindowEnabled(edit) != 0
            })
        .then_some(edit)
    }

    fn focus_address(&self) -> Result<HWND, &'static str> {
        if let Some(edit) = self.editor() {
            return Ok(edit);
        }
        // The combo may be hidden behind breadcrumbs. Ask the dialog to
        // transfer focus, then verify the actual owner of the keyboard.
        let band = self.band as HWND;
        for step in 0..3 {
            if !self.active() {
                return Err(CHANGED);
            }
            // The combo or edit may only be created by the previous step.
            let control = match step {
                0 => band,
                1 => child!(band, "ComboBoxEx32"),
                _ => child!(child!(child!(band, "ComboBoxEx32"), "ComboBox"), "Edit"),
            };
            if !self.owns(control) || (control != band && unsafe { IsChild(band, control) } == 0) {
                continue;
            }
            send(self.dialog as HWND, WM_NEXTDLGCTL, control as usize, 1)?;
            for _ in 0..6 {
                if let Some(edit) = self.editor() {
                    return Ok(edit);
                }
                sleep(Duration::from_millis(15));
            }
        }
        Err(NO_EDITOR)
    }
}

/// Called from the shortcut handler. Class/ID lookups only, no foreign
/// window messages, filesystem access, allocations or COM on this path.
pub fn capture() -> Option<Target> {
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() || !class_is(window, "#32770") {
        return None;
    }
    let (pid, tid) = owner(window);
    if pid == 0 || tid == 0 || pid == std::process::id() {
        return None;
    }
    let toolbar = child!(child!(window, "WorkerW"), "ReBarWindow32");
    let mut probe = Probe {
        band: child!(toolbar, "Address Band Root") as isize,
        file_picker: !child!(window, "DUIViewWndClassName").is_null()
            || !unsafe { GetDlgItem(window, 0x47c) }.is_null(),
        count: 0,
    };
    // Some dialog versions insert an extra host around the rebar or view.
    if !probe.file_picker || probe.band == 0 {
        unsafe {
            EnumChildWindows(window, Some(inspect), &mut probe as *mut Probe as LPARAM);
        }
    }
    if !probe.file_picker || probe.band == 0 {
        return None;
    }
    let target = Target {
        dialog: window as isize,
        band: probe.band,
        pid,
        tid,
    };
    target.active().then_some(target)
}

/// Return focus only while AltPane actually owns it. In particular, clicking
/// away from the picker must not steal foreground from a third application.
pub fn restore(target: &Target) {
    if target.live() && owner(unsafe { GetForegroundWindow() }).0 == std::process::id() {
        unsafe {
            SetForegroundWindow(target.dialog as HWND);
        }
    }
}

fn address(path: &Path) -> Result<Vec<u16>, &'static str> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err(INVALID);
    };
    if !path.is_absolute() || !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::UNC(_, _)) {
        return Err(INVALID);
    }
    const SEP: u16 = b'\\' as u16;
    let mut text: Vec<_> = path
        .as_os_str()
        .encode_wide()
        .map(|c| if c == b'/' as u16 { SEP } else { c })
        .collect();
    if text.len() > 32765 || text.iter().any(|&c| c < 32) {
        return Err(INVALID);
    }
    // Never leave a bare executable-looking path in the address bar.
    if text.last() != Some(&SEP) {
        text.push(SEP);
    }
    text.push(0);
    Ok(text)
}

fn send(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> Result<usize, &'static str> {
    let mut result = 0;
    let delivered = unsafe {
        SendMessageTimeoutW(
            hwnd,
            msg,
            wp,
            lp,
            SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
            250,
            &mut result,
        )
    };
    if delivered == 0 {
        Err(BLOCKED)
    } else {
        Ok(result)
    }
}

/// Worker only. The caller first dismisses AltPane and restores the dialog.
pub fn navigate(target: &Target, path: &Path, live: &AtomicBool) -> Result<(), &'static str> {
    let text = address(path)?;
    // Activating a window across input queues is asynchronous on Windows.
    for _ in 0..12 {
        if target.active() {
            break;
        }
        sleep(Duration::from_millis(15));
    }
    if !target.active() {
        return Err(CHANGED);
    }
    // Filesystem probes on a disconnected network share can return much
    // later. Never apply an old jump after the user has resumed editing.
    if !directory_exists(path)? {
        return Err(INVALID);
    }
    if !live.load(Ordering::Acquire) || !target.active() {
        return Err(CHANGED);
    }
    let edit = target.focus_address()?;
    if !live.load(Ordering::Acquire) || target.editor() != Some(edit) {
        return Err(CHANGED);
    }
    // WM_SETTEXT/WM_GETTEXT are marshalled by Windows across processes.
    if send(edit, WM_SETTEXT, 0, text.as_ptr() as isize)? == 0 {
        return Err(BLOCKED);
    }
    let mut actual = vec![0u16; text.len() + 1];
    let copied = send(edit, WM_GETTEXT, actual.len(), actual.as_mut_ptr() as isize)?;
    if copied != text.len() - 1
        || actual[..copied] != text[..copied]
        || !live.load(Ordering::Acquire)
        || target.editor() != Some(edit)
    {
        return Err(CHANGED);
    }
    // Address editor only. Never route Return via the dialog's default button.
    send(edit, WM_KEYDOWN, VK_RETURN as usize, 0x001c0001)?;
    if target.editor() == Some(edit) {
        send(
            edit,
            WM_KEYUP,
            VK_RETURN as usize,
            0xc01c0001u32 as i32 as isize,
        )?;
    }
    for _ in 0..30 {
        if !target.active() {
            return Err(CHANGED);
        }
        // An accepted address returns to breadcrumb mode. A simple focus
        // change to another control isn't evidence that anything happened.
        if !target.owns(edit) || unsafe { IsWindowVisible(edit) == 0 } {
            return Ok(());
        }
        sleep(Duration::from_millis(20));
    }
    Err("无法确认已跳转，请检查文件对话框地址栏")
}

// A disconnected share can take minutes to time out. Limit the wait and
// never accumulate blocked probes.
fn directory_exists(path: &Path) -> Result<bool, &'static str> {
    use std::sync::mpsc;
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        return Err("仍在检查上一个文件夹，请稍后再试");
    }
    let directory = path.to_path_buf();
    let (send, receive) = mpsc::channel();
    if std::thread::Builder::new()
        .name("check-folder".into())
        .spawn(move || {
            let found = directory.is_dir();
            BUSY.store(false, Ordering::Release);
            let _ = send.send(found);
        })
        .is_err()
    {
        BUSY.store(false, Ordering::Release);
        return Err(INVALID);
    }
    receive
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "文件夹响应超时，已取消跳转")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_addresses_retain_unc_and_unicode() {
        for (path, expected) in [
            ("C:/", "C:\\"),
            ("C:/资料/Download", "C:\\资料\\Download\\"),
            (r"\\server\share\资料", "\\\\server\\share\\资料\\"),
        ] {
            let text = address(Path::new(path)).unwrap();
            assert_eq!(text.last(), Some(&0));
            assert_eq!(String::from_utf16_lossy(&text[..text.len() - 1]), expected);
        }
    }

    #[test]
    fn rejects_relative_device_and_malformed_addresses() {
        for bad in [
            "",
            "file.txt",
            "C:relative",
            r"\\.\pipe\test",
            r"\\?\C:\temp",
            "C:/x\0y",
            "C:/x\ny",
        ] {
            assert_eq!(address(Path::new(bad)), Err(INVALID));
        }
    }

    #[test]
    fn stale_targets_cannot_receive_messages() {
        let invalid = Target {
            dialog: 0,
            band: 0,
            pid: 0,
            tid: 0,
        };
        assert!(!invalid.live());
        assert_eq!(invalid.focus_address(), Err(CHANGED));
    }
}
