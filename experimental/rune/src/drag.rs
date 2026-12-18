//! A drag keeps mouse capture in the source app. Sample the pointer only
//! during a user-initiated drag session, without taking focus or a drop target.
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::ScreenToClient,
    UI::{
        HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
            SetThreadDpiAwarenessContext,
        },
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
        WindowsAndMessaging::{
            FindWindowExW, GetClientRect, GetCursorPos, GetSystemMetrics, IsWindowVisible,
            SM_SWAPBUTTON,
        },
    },
};

/// This indicates a held primary button, not proof that an OLE drag contains files.
pub fn dragging() -> bool {
    // GetAsyncKeyState reports physical buttons even for a left-handed mouse.
    let key = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        VK_RBUTTON
    } else {
        VK_LBUTTON
    };
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn logical(point: POINT, bounds: RECT, dpi: u32) -> Option<(f32, f32)> {
    if dpi == 0
        || point.x < bounds.left
        || point.y < bounds.top
        || point.x >= bounds.right
        || point.y >= bounds.bottom
    {
        return None;
    }
    let scale = 96.0 / dpi as f32;
    Some((point.x as f32 * scale, point.y as f32 * scale))
}

fn position(title: &[u16]) -> Option<(f32, f32)> {
    let mut screen = POINT::default();
    if unsafe { GetCursorPos(&mut screen) } == 0 {
        return None;
    }
    let mut hwnd = null_mut();
    // A window can be hidden or recreated between samples. Also allow the
    // same title on multiple displays and never trust another process's HWND.
    for _ in 0..64 {
        hwnd = unsafe { FindWindowExW(null_mut(), hwnd, null(), title.as_ptr()) };
        if hwnd.is_null() {
            break;
        }
        if crate::native::window_pid(hwnd) != Some(std::process::id())
            || unsafe { IsWindowVisible(hwnd) } == 0
        {
            continue;
        }
        let mut client = screen;
        let mut bounds = RECT::default();
        if unsafe {
            ScreenToClient(hwnd, &mut client) != 0 && GetClientRect(hwnd, &mut bounds) != 0
        } && let Some(pt) = logical(client, bounds, unsafe { GetDpiForWindow(hwnd) })
        {
            return Some(pt);
        }
    }
    None
}

/// The callback returns false when its panel has been dismissed. None ends
/// the session on button release. A point outside the panel cancels dwell.
pub fn track(title: &'static str, f: impl Fn(Option<(f32, f32)>) -> bool + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("drag-hover".into())
        .spawn(move || {
            let title: Vec<_> = title.encode_utf16().chain([0]).collect();
            // This dedicated thread exits at the end of the drag.
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            while dragging() {
                let point = position(&title).unwrap_or((-1., -1.));
                if !dragging() {
                    break;
                }
                if !f(Some(point)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(35));
            }
            f(None);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hover_bounds_are_half_open_and_scaled_once() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 900,
            bottom: 600,
        };
        let at = |x, y, dpi| logical(POINT { x, y }, client, dpi);
        assert_eq!(at(0, 0, 96), Some((0., 0.)));
        assert_eq!(at(150, 300, 144), Some((100., 200.)));
        assert_eq!(at(0, 0, 0), None);
        assert_eq!(at(900, 0, 96), None);
        assert_eq!(at(1, 600, 192), None);
        assert_eq!(at(-1, 0, 96), None);
    }
}
