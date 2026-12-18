//! Requests are sent to the window owner asynchronously. Never join another
//! process's input queue or wait for its window procedure on the switcher thread.
use crate::{Action, model::Entry, native};
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::{
        Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
            MONITORINFOEXW, MonitorFromPoint, MonitorFromWindow,
        },
    },
    System::{
        RemoteDesktop::ProcessIdToSessionId,
        SystemInformation::GetWindowsDirectoryW,
        Threading::{
            IsProcessCritical, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
            TerminateProcess,
        },
    },
    UI::WindowsAndMessaging::*,
};
use windows_sys::core::BOOL;

pub fn live(entry: &Entry) -> bool {
    let hwnd = entry.hwnd as HWND;
    !hwnd.is_null()
        && native::window_pid(hwnd) == Some(entry.pid)
        && unsafe { IsWindowVisible(hwnd) != 0 }
}

pub fn return_to_previous(hwnd: isize, pid: u32) {
    let target = hwnd as HWND;
    if target.is_null()
        || pid == 0
        || pid == std::process::id()
        || native::window_pid(target) != Some(pid)
        || unsafe { IsWindowVisible(target) == 0 || IsIconic(target) != 0 }
    {
        return;
    }
    // An outside click must never be undone by a late dismissal.
    if native::window_pid(unsafe { GetForegroundWindow() }) == Some(std::process::id()) {
        unsafe { SetForegroundWindow(target) };
    }
}

pub fn perform(entry: &Entry, action: Action) -> bool {
    if !native::is_current(entry) {
        return false;
    }
    let hwnd = entry.hwnd as HWND;
    match action {
        Action::Close => unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0 },
        Action::Minimize => unsafe { ShowWindowAsync(hwnd, SW_SHOWMINNOACTIVE) != 0 },
        Action::Maximize => unsafe { ShowWindowAsync(hwnd, SW_SHOWMAXIMIZED) != 0 },
        Action::Restore => unsafe { ShowWindowAsync(hwnd, SW_RESTORE) != 0 },
        Action::EndTask => end_task(entry),
        Action::Move => {
            let all = displays();
            let source = monitor(hwnd);
            let from = all.iter().find(|d| d.handle == source);
            let target = all.iter().find(|d| d.under_pointer);
            from.zip(target)
                .is_some_and(|(from, to)| move_to(entry, from, to))
        }
    }
}

fn protected(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "" | "altpane"
            | "altpane-rune"
            | "explorer"
            | "applicationframehost"
            | "system"
            | "secure system"
            | "idle"
            | "registry"
            | "memory compression"
            | "smss"
            | "csrss"
            | "wininit"
            | "winlogon"
            | "services"
            | "lsass"
            | "lsaiso"
            | "svchost"
            | "dwm"
            | "fontdrvhost"
            | "sihost"
            | "securityhealthservice"
            | "msmpeng"
            | "runtimebroker"
            | "shellexperiencehost"
            | "startmenuexperiencehost"
    )
}

fn session(pid: u32) -> Option<u32> {
    let mut session = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut session) } != 0 && session != 0).then_some(session)
}

fn end_task(entry: &Entry) -> bool {
    if entry.pid <= 4
        || entry.pid == std::process::id()
        || entry.folder
        || protected(&entry.process)
    {
        return false;
    }
    // After confirmation, open exactly one process. Validate the image and
    // critical flag on this very handle, never reopen by a potentially reused PID.
    let raw = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
            0,
            entry.pid,
        )
    };
    if raw.is_null() {
        return false;
    }
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut critical = 1;
    if unsafe { IsProcessCritical(process.as_raw_handle(), &mut critical) } == 0
        || critical != 0
        || !session(entry.pid).is_some_and(|s| Some(s) == session(std::process::id()))
    {
        return false;
    }
    let mut path = vec![0u16; 32_768];
    let Some(image) = native::image_name(&process, &mut path) else {
        return false;
    };
    let len = unsafe { GetWindowsDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
    if len == 0 || len >= path.len() {
        return false;
    }
    let Ok(windows) = String::from_utf16(&path[..len]) else {
        return false;
    };
    if !allowed_image(&image, &windows, &entry.process) || !native::is_current(entry) {
        return false;
    }
    unsafe { TerminateProcess(process.as_raw_handle(), 1) != 0 }
}

fn allowed_image(image: &str, windows: &str, expected: &str) -> bool {
    let image = image.to_lowercase();
    let exe = Path::new(&image);
    let Some(stem) = exe.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    !windows.is_empty()
        && exe.is_absolute()
        && !exe.starts_with(windows.to_lowercase())
        && !protected(stem)
        && stem == expected.to_lowercase()
}

#[derive(Clone, Copy)]
pub struct Display {
    pub id: usize,
    pub under_pointer: bool,
    handle: isize,
    bounds: RECT,
    work: RECT,
}

impl Display {
    pub fn origin(&self) -> (i32, i32) {
        (self.bounds.left, self.bounds.top)
    }
}

pub fn displays() -> Vec<Display> {
    unsafe extern "system" fn visit(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // EnumDisplayMonitors borrows handles exclusively until it returns.
        let handles = unsafe { &mut *(data as *mut Vec<HMONITOR>) };
        if handles.try_reserve(1).is_err() {
            return 0;
        }
        handles.push(monitor);
        1
    }

    let mut handles = Vec::<HMONITOR>::new();
    let data = &mut handles as *mut Vec<HMONITOR> as LPARAM;
    if unsafe { EnumDisplayMonitors(null_mut(), null(), Some(visit), data) } == 0 {
        return Vec::new();
    }
    let mut point = POINT::default();
    let cursor = if unsafe { GetCursorPos(&mut point) } != 0 {
        unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) }
    } else {
        null_mut()
    };
    let mut all = Vec::new();
    for handle in handles {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(handle, &mut info.monitorInfo) } == 0 {
            continue;
        }
        let device = String::from_utf16_lossy(&info.szDevice).to_ascii_uppercase();
        let id = device
            .trim_end_matches('\0')
            .strip_prefix(r"\\.\DISPLAY")
            .and_then(|suffix| suffix.parse().ok())
            .unwrap_or(0);
        all.push(Display {
            id,
            under_pointer: handle == cursor,
            handle: handle as isize,
            bounds: info.monitorInfo.rcMonitor,
            work: info.monitorInfo.rcWork,
        });
    }
    all.sort_by_key(Display::origin);
    if all
        .iter()
        .enumerate()
        .any(|(i, d)| d.id == 0 || all[..i].iter().any(|other| other.id == d.id))
    {
        for (i, d) in all.iter_mut().enumerate() {
            d.id = i + 1;
        }
    }
    all
}

fn monitor(hwnd: HWND) -> isize {
    // Windows uses the largest overlap, or the pre-minimize rectangle.
    unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) as isize }
}

pub fn screen(entry: &Entry, displays: &[Display]) -> usize {
    let handle = monitor(entry.hwnd as HWND);
    displays
        .iter()
        .find(|d| d.handle == handle)
        .map_or(0, |d| d.id)
}

// Scale fractions of the source work area. Applying DPI ratios here as well
// would double-scale. Snap nearly aligned halves and quarters to exact edges.
fn map_axis(
    (start, end): (i32, i32),
    (from, to): (i32, i32),
    (dest, limit): (i32, i32),
) -> Option<(i32, i32)> {
    let span = to.checked_sub(from)?;
    let available = limit.checked_sub(dest)?;
    let length = end.checked_sub(start)?;
    if span <= 0 || available < 32 || length <= 0 {
        return None;
    }
    let left = start.abs_diff(from) <= 12;
    let right = end.abs_diff(to) <= 12;
    if left && right {
        return Some((dest, limit));
    }
    if (left || right) && length.abs_diff(span / 2) <= 16 {
        let mid = dest + available / 2;
        return Some(if left { (dest, mid) } else { (mid, limit) });
    }
    let scale = |d: i32| (f64::from(d) * f64::from(available) / f64::from(span)).round() as i32;
    let size = scale(length).min(available);
    if size < 32 {
        return None;
    }
    let mapped = dest
        .saturating_add(scale(start.checked_sub(from)?))
        .clamp(dest, limit - size);
    Some((mapped, mapped + size))
}

fn mapped_rect(rect: RECT, from: RECT, to: RECT) -> Option<RECT> {
    let (left, right) = map_axis(
        (rect.left, rect.right),
        (from.left, from.right),
        (to.left, to.right),
    )?;
    let (top, bottom) = map_axis(
        (rect.top, rect.bottom),
        (from.top, from.bottom),
        (to.top, to.bottom),
    )?;
    Some(RECT {
        left,
        top,
        right,
        bottom,
    })
}

fn workspace(d: &Display) -> RECT {
    // WINDOWPLACEMENT stores workspace coordinates for non-tool windows.
    // Remove top/left taskbar offsets while retaining virtual-screen origins.
    let mut r = d.work;
    r.right -= r.left - d.bounds.left;
    r.bottom -= r.top - d.bounds.top;
    r.left = d.bounds.left;
    r.top = d.bounds.top;
    r
}

fn move_to(entry: &Entry, from: &Display, target: &Display) -> bool {
    let hwnd = entry.hwnd as HWND;
    if target.handle == from.handle {
        return true;
    }
    if unsafe { IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 } {
        let mut p = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(hwnd, &mut p) } == 0 {
            return false;
        }
        let Some(rect) = mapped_rect(p.rcNormalPosition, workspace(from), workspace(target)) else {
            return false;
        };
        p.rcNormalPosition = rect;
        p.ptMaxPosition = POINT { x: -1, y: -1 };
        p.flags = (p.flags & WPF_RESTORETOMAXIMIZED) | WPF_ASYNCWINDOWPLACEMENT;
        // Keep showCmd, including the restore-to-maximized bit on a minimized window.
        return native::is_current(entry) && unsafe { SetWindowPlacement(hwnd, &p) != 0 };
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return false;
    }
    let Some(r) = mapped_rect(rect, from.work, target.work) else {
        return false;
    };
    native::is_current(entry)
        && unsafe {
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
            ) != 0
        }
}

// Use visible frame bounds for adjacency. GetWindowRect includes invisible
// resize margins, which would otherwise appear to overlap on a snapped edge.
fn tile(entry: &Entry, work: RECT) -> Option<RECT> {
    let hwnd = entry.hwnd as HWND;
    if entry.minimized || unsafe { IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 } {
        return None;
    }
    let mut frame = RECT::default();
    if unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut frame as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    } != 0
        && unsafe { GetWindowRect(hwnd, &mut frame) } == 0
    {
        return None;
    }
    let inside = intersection(frame, work);
    let (w, h) = dimensions(work);
    let (width, height) = dimensions(inside);
    let fraction = area(inside) / area(work);
    (area(inside) >= area(frame) * 0.85
        && (0.18..=0.88).contains(&fraction)
        && width >= w * 0.18
        && height >= h * 0.18)
        .then_some(inside)
}

fn dimensions(r: RECT) -> (f64, f64) {
    (
        (f64::from(r.right) - f64::from(r.left)).max(0.),
        (f64::from(r.bottom) - f64::from(r.top)).max(0.),
    )
}

fn area(r: RECT) -> f64 {
    let (w, h) = dimensions(r);
    w * h
}

fn intersection(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.max(b.left),
        right: a.right.min(b.right),
        top: a.top.max(b.top),
        bottom: a.bottom.min(b.bottom),
    }
}

fn adjacent(a: RECT, b: RECT, slack: f64) -> bool {
    let (aw, ah) = dimensions(a);
    let (bw, bh) = dimensions(b);
    let (w, h) = dimensions(intersection(a, b));
    let dx = a.right.abs_diff(b.left).min(b.right.abs_diff(a.left));
    let dy = a.bottom.abs_diff(b.top).min(b.bottom.abs_diff(a.top));
    (f64::from(dx) <= slack && h >= ah.min(bh) * 0.72)
        || (f64::from(dy) <= slack && w >= aw.min(bw) * 0.72)
}

fn tiled_pairs(work: RECT, tiles: &[(isize, RECT)], output: &mut Vec<(isize, isize)>) {
    let (w, h) = dimensions(work);
    let slack = (w.min(h) / 50.).max(8.);
    // Ignore floating windows with no common edge. In a stack at identical
    // coordinates, keep the first representative (frontmost in the snapshot).
    let mut kept = Vec::new();
    for &(id, r) in tiles {
        if !tiles
            .iter()
            .any(|&(other, f)| id != other && adjacent(r, f, slack))
        {
            continue;
        }
        if kept.iter().any(|&(_, f)| {
            let overlap = intersection(r, f);
            let (width, height) = dimensions(overlap);
            width > slack && height > slack && area(overlap) > area(r).min(area(f)) * 0.08
        }) {
            continue;
        }
        kept.push((id, r));
    }
    // Halves, three columns and 2×2 layouts must cover most of the work area.
    // Two adjacent small windows floating in the centre are not a snap group.
    let mut covered = 0.;
    for (i, &(_, r)) in kept.iter().enumerate() {
        covered += area(r);
        for &(_, other) in &kept[..i] {
            covered -= area(intersection(r, other));
        }
    }
    if covered < area(work) * 0.8 {
        return;
    }
    for (i, &(a, r)) in kept.iter().enumerate() {
        for &(b, f) in &kept[i + 1..] {
            if adjacent(r, f, slack) {
                output.push((a, b));
            }
        }
    }
}

pub fn pairs(rows: &[Entry], displays: &[Display]) -> Vec<(isize, isize)> {
    let mut groups = vec![Vec::new(); displays.len()];
    for entry in rows {
        if entry.minimized {
            continue;
        }
        let handle = monitor(entry.hwnd as HWND);
        if let Some(i) = displays.iter().position(|d| d.handle == handle)
            && let Some(r) = tile(entry, displays[i].work)
        {
            groups[i].push((entry.hwnd, r));
        }
    }
    let mut output = Vec::new();
    for (group, display) in groups.iter().zip(displays) {
        tiled_pairs(display.work, group, &mut output);
    }
    output
}

/// Focus the first member and put its partner immediately behind it. Never
/// change topmost bands, attach input queues, move or resize either window.
pub fn activate_pair(focus: &Entry, partner: &Entry) -> bool {
    if focus.hwnd == partner.hwnd || !native::is_current(focus) || !native::is_current(partner) {
        return false;
    }
    let a = focus.hwnd as HWND;
    let b = partner.hwnd as HWND;
    if unsafe {
        (GetWindowLongW(a, GWL_EXSTYLE) ^ GetWindowLongW(b, GWL_EXSTYLE)) as u32 & WS_EX_TOPMOST
            != 0
    } {
        return false;
    }
    if unsafe { IsIconic(b) != 0 && ShowWindowAsync(b, SW_SHOWNOACTIVATE) == 0 } {
        return false;
    }
    if !native::activate(focus) || !live(focus) || !live(partner) {
        return false;
    }
    unsafe {
        SetWindowPos(
            b,
            a,
            0,
            0,
            0,
            0,
            SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
        ) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn task_guard_requires_original_app_and_excludes_shell_and_system() {
        let allowed = |path, expected| allowed_image(path, r"C:\Windows", expected);
        assert!(allowed(r"D:\Editors\Editor.exe", "editor"));
        assert!(!allowed(r"D:\Editors\Other.exe", "editor"));
        assert!(!allowed(r"D:\explorer.exe", "EXPLORER"));
        assert!(!allowed(r"D:\AltPane-Rune.exe", "AltPane-Rune"));
        assert!(!allowed(r"D:\ApplicationFrameHost.exe", "Photos"));
        assert!(!allowed(r"c:\WINDOWS\System32\Unknown.exe", "unknown"));
        assert!(!allowed("editor.exe", "editor"));
    }

    #[test]
    fn absent_window_cannot_receive_commands() {
        let entry = Entry {
            hwnd: 0,
            pid: 0,
            process: "editor".into(),
            folder: false,
            title: "test".into(),
            minimized: false,
        };
        for action in [
            Action::Minimize,
            Action::Maximize,
            Action::Restore,
            Action::Move,
            Action::Close,
            Action::EndTask,
        ] {
            assert!(!perform(&entry, action));
        }
        assert!(!live(&entry));
        assert!(!activate_pair(&entry, &entry));
    }

    #[test]
    fn preserves_snap_edges_at_negative_coordinates_and_odd_widths() {
        let from = rect(0, 0, 1920, 1040);
        let to = rect(-1365, 30, 0, 768);
        let window = mapped_rect(rect(952, 516, 1928, 1048), from, to).unwrap();
        assert_eq!(
            (window.left, window.top, window.right, window.bottom),
            (-683, 399, 0, 768)
        );
        assert_eq!(
            map_axis((-800, -400), (-1000, 0), (200, 2200)),
            Some((600, 1400))
        );
        assert_eq!(
            map_axis((-1300, -400), (-1000, 0), (0, 500)),
            Some((0, 450))
        );
        assert_eq!(map_axis((100, 100), (0, 1000), (0, 500)), None);
    }

    #[test]
    fn placement_retains_workspace_origin_for_taskbars_on_top_or_left() {
        let display = Display {
            id: 1,
            under_pointer: true,
            handle: 1,
            bounds: rect(-1280, 0, 0, 1024),
            work: rect(-1240, 20, 0, 1024),
        };
        let r = workspace(&display);
        assert_eq!((r.left, r.top, r.right, r.bottom), (-1280, 0, -40, 1004));
        assert_eq!(display.origin(), (-1280, 0));
    }

    #[test]
    fn tile_groups_keep_mru_and_skip_diagonal_and_overlapping_windows() {
        let mut pairs = Vec::new();
        let work = rect(0, 0, 1920, 1040);
        let left = rect(0, 0, 960, 1040);
        let right = rect(965, 0, 1920, 1040);
        tiled_pairs(
            work,
            &[
                (8, rect(320, 50, 1520, 890)),
                (7, right),
                (5, left),
                (3, left),
            ],
            &mut pairs,
        );
        assert_eq!(pairs, [(7, 5)]);
        pairs.clear();
        tiled_pairs(
            work,
            &[
                (1, rect(0, 0, 960, 520)),
                (2, rect(960, 0, 1920, 520)),
                (3, rect(0, 520, 960, 1040)),
                (4, rect(960, 520, 1920, 1040)),
            ],
            &mut pairs,
        );
        assert_eq!(pairs, [(1, 2), (1, 3), (2, 4), (3, 4)]);
        pairs.clear();
        tiled_pairs(
            work,
            &[
                (1, rect(300, 100, 960, 600)),
                (2, rect(960, 100, 1700, 600)),
            ],
            &mut pairs,
        );
        assert!(pairs.is_empty());
    }
}
