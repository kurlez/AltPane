//! Window icons. Reuse recently drawn pixels on the first frame. Read window
//! handles on a worker and defer executable/package lookups until rows are ready.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

type Key = (isize, u32);

// 64 * 32 * 32 * 4 = 256 KiB of image data. Never retain borrowed Win32
// handles. Expire quickly because apps can change icons (or recycle HWNDs).
const CACHE_SIZE: usize = 64;
const REUSE: Duration = Duration::from_secs(5);

struct Recent<T>(VecDeque<(Key, Instant, T)>);

impl<T> Recent<T> {
    fn remember(&mut self, key: Key, time: Instant, image: T) {
        self.0.retain(|&(other, _, _)| other != key);
        if self.0.len() >= CACHE_SIZE {
            self.0.pop_front();
        }
        self.0.push_back((key, time, image));
    }

    fn get(&self, key: Key, now: Instant) -> Option<&T> {
        self.0
            .iter()
            .rev()
            .take_while(|(_, time, _)| now.saturating_duration_since(*time) < REUSE)
            .find(|(other, _, _)| *other == key)
            .map(|(_, _, image)| image)
    }
}

#[derive(Default)]
struct Queue {
    session: u64,
    visible: Vec<Key>,
    started: std::collections::HashSet<Key>,
    deferred: VecDeque<Key>,
}

impl Queue {
    fn reset(&mut self) {
        self.session = self.session.wrapping_add(1);
        self.visible.clear();
        self.started.clear();
        self.deferred.clear();
    }

    fn next(&mut self) -> Option<(u64, Key, bool)> {
        if let Some(key) = self.visible.iter().find(|&&key| self.started.insert(key)) {
            return Some((self.session, *key, false));
        }
        self.deferred
            .pop_front()
            .map(|key| (self.session, key, true))
    }

    fn defer(&mut self, session: u64, key: Key) {
        if self.accept(session, key) && !self.deferred.contains(&key) {
            self.deferred.push_back(key);
        }
    }

    fn accept(&mut self, session: u64, key: Key) -> bool {
        if self.session != session {
            return false;
        }
        if !self.visible.contains(&key) {
            self.started.remove(&key); // Discarded before caching. Retry if visible again.
            return false;
        }
        true
    }
}

#[cfg(windows)]
pub use worker::Loader;

#[cfg(windows)]
mod worker {
    use super::{Key, Queue, Recent, native};
    use rune::Pixels;
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex, mpsc},
        time::Instant,
    };

    pub struct Loader {
        queue: Arc<Mutex<Queue>>,
        wake: mpsc::SyncSender<()>,
        recent: Recent<Pixels>,
    }

    impl Loader {
        pub fn new(me: rune::AppHandle<crate::State>) -> Self {
            let queue = Arc::new(Mutex::new(Queue::default()));
            let pending = queue.clone();
            let (wake, rx) = mpsc::sync_channel(1);
            // A failed spawn disconnects the channel and leaves the fallback icons.
            let _ = std::thread::Builder::new()
                .name("icons".into())
                .spawn(move || {
                    let mut probe = crate::itemicons::Probe::default();
                    while rx.recv().is_ok() {
                        loop {
                            // Release the lock before calling another window's procedure.
                            let job = pending.lock().unwrap().next();
                            let Some((session, key, fallback)) = job else {
                                break;
                            };
                            let bytes = if fallback {
                                native::process_icon(key, &mut probe)
                            } else {
                                native::window_icon(key)
                            };
                            let Some(bytes) = bytes else {
                                if !fallback {
                                    pending.lock().unwrap().defer(session, key);
                                }
                                continue;
                            };
                            let pixels = Pixels::from_rgba(32, 32, bytes);
                            let source = pending.clone();
                            me.update_if(move |state, _| {
                                if !Arc::ptr_eq(&source, &state.desktop.loader.queue)
                                    || !source.lock().unwrap().accept(session, key)
                                {
                                    return false;
                                }
                                state.desktop.loader.recent.remember(
                                    key,
                                    Instant::now(),
                                    pixels.clone(),
                                );
                                state.icons.insert(key, pixels);
                                true
                            });
                        }
                    }
                });
            Self {
                queue,
                wake,
                recent: Recent(Default::default()),
            }
        }

        pub fn reset(&mut self) {
            self.queue.lock().unwrap().reset();
        }

        pub fn request<'a>(
            &mut self,
            rows: impl Iterator<Item = &'a crate::model::Entry> + Clone,
            icons: &mut HashMap<Key, Pixels>,
        ) {
            let keys = rows.map(|e| (e.hwnd, e.pid));
            let mut queue = self.queue.lock().unwrap();
            if queue.visible.iter().copied().eq(keys.clone()) {
                return;
            }
            let queue_state = &mut *queue;
            queue_state.visible.clear();
            queue_state.visible.extend(keys);
            queue_state
                .started
                .retain(|key| queue_state.visible.contains(key));
            queue_state
                .deferred
                .retain(|key| queue_state.visible.contains(key));
            icons.retain(|key, _| queue_state.visible.contains(key));
            let now = Instant::now();
            for &key in &queue_state.visible {
                if !queue_state.started.contains(&key)
                    && let Some(icon) = self.recent.get(key, now)
                {
                    icons.insert(key, icon.clone());
                    queue_state.started.insert(key);
                }
            }
            if queue_state
                .visible
                .iter()
                .all(|key| queue_state.started.contains(key))
            {
                return;
            }
            drop(queue);
            // At most one wake-up is pending. The worker always reads the latest rows.
            let _ = self.wake.try_send(());
        }
    }

    impl Drop for Loader {
        fn drop(&mut self) {
            self.reset(); // Dropping the sender then wakes and exits the worker.
        }
    }
}

#[cfg(windows)]
pub(crate) mod native {
    use super::{Duration, Instant, Key};
    use crate::{
        itemicons::Probe,
        native::{hosted_app, image_name, window_pid},
    };
    use std::{
        mem::{size_of, transmute},
        os::windows::{
            ffi::OsStrExt,
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
        },
        path::Path,
        ptr::null_mut,
        slice,
    };
    use windows_sys::{
        Win32::{
            Foundation::{HANDLE, HWND},
            Graphics::Gdi::*,
            System::{
                LibraryLoader::{GetModuleHandleW, GetProcAddress},
                Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
            },
            UI::WindowsAndMessaging::*,
        },
        core::{s, w},
    };

    const EDGE: i32 = 32;
    const BYTES: usize = (EDGE * EDGE * 4) as usize;

    fn borrowed_icon(icon: HICON) -> Option<Vec<u8>> {
        // WM_GETICON and class icons are borrowed. Do not retain or destroy
        // the owner's handle. A generic default icon shouldn't mask the EXE.
        if icon.is_null() || icon == unsafe { LoadIconW(null_mut(), IDI_APPLICATION) } {
            return None;
        }
        let copy = unsafe { CopyIcon(icon) };
        if copy.is_null() {
            return None;
        }
        let pixels = render(copy);
        unsafe { DestroyIcon(copy) };
        pixels
    }

    fn frame(hwnd: HWND) -> bool {
        let mut class = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
        len > 0
            && class[..len as usize]
                .iter()
                .copied()
                .eq("ApplicationFrameWindow".encode_utf16())
    }

    pub(super) fn window_icon((raw, pid): Key) -> Option<Vec<u8>> {
        let hwnd = raw as HWND;
        if window_pid(hwnd) != Some(pid) {
            return None;
        }
        // A frame may provide an explicit per-window icon, but its class
        // and default icons belong to the shared host, not the hosted app.
        let hosted = frame(hwnd);
        // Share a single time budget across all requested sizes. If a target
        // fails to reply, try only class icons, without sending more messages.
        let started = Instant::now();
        let mut responsive = true;
        for (kind, slot) in [
            (ICON_BIG, Some(GCLP_HICON)),
            (ICON_SMALL, Some(GCLP_HICONSM)),
            (ICON_SMALL2, None),
        ] {
            if hosted && kind == ICON_SMALL2 {
                break;
            }
            let remaining = Duration::from_millis(30)
                .saturating_sub(started.elapsed())
                .as_millis() as u32;
            if responsive && remaining > 0 {
                let mut borrowed = 0;
                responsive = unsafe {
                    SendMessageTimeoutW(
                        hwnd,
                        WM_GETICON,
                        kind as usize,
                        0,
                        SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
                        remaining,
                        &mut borrowed,
                    ) != 0
                };
                if responsive && let Some(icon) = borrowed_icon(borrowed as HICON) {
                    return (window_pid(hwnd) == Some(pid)).then_some(icon);
                }
            }
            if !hosted && let Some(slot) = slot {
                #[cfg(target_pointer_width = "64")]
                let icon = unsafe { GetClassLongPtrW(hwnd, slot) };
                #[cfg(target_pointer_width = "32")]
                let icon = unsafe { GetClassLongW(hwnd, slot) };
                if let Some(icon) = borrowed_icon(icon as HICON) {
                    return (window_pid(hwnd) == Some(pid)).then_some(icon);
                }
            }
        }
        None
    }

    fn app_id(process: HANDLE) -> Option<String> {
        // Some compatible environments lack the package API. A static import
        // would keep the whole switcher from starting on those systems.
        type GetId = unsafe extern "system" fn(HANDLE, *mut u32, *mut u16) -> u32;
        let kernel = unsafe { GetModuleHandleW(w!("kernel32.dll")) };
        if kernel.is_null() {
            return None;
        }
        let entry = unsafe { GetProcAddress(kernel, s!("GetApplicationUserModelId")) }?;
        // SAFETY: GetId matches the documented GetApplicationUserModelId ABI.
        let get_id: GetId = unsafe { transmute(entry) };
        let mut value = [0u16; 257];
        let mut len = value.len() as u32;
        if unsafe { get_id(process, &mut len, value.as_mut_ptr()) } != 0 {
            return None;
        }
        let words = value.get(..len as usize)?.strip_suffix(&[0])?;
        String::from_utf16(words).ok()
    }

    pub(super) fn process_icon((raw, pid): Key, probe: &mut Probe) -> Option<Vec<u8>> {
        let hwnd = raw as HWND;
        if window_pid(hwnd) != Some(pid) {
            return None;
        }
        // All UWP frame windows share the host process. Use the actual hosted
        // application for the package ID and resource lookup.
        let app = if frame(hwnd) {
            hosted_app(hwnd, pid)?
        } else {
            pid
        };
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, app) };
        if handle.is_null() {
            return None;
        }
        // SAFETY: OpenProcess returned a newly owned process handle.
        let process = unsafe { OwnedHandle::from_raw_handle(handle) };
        let pixels = app_id(process.as_raw_handle())
            .and_then(|id| probe.store_icon(&id))
            .or_else(|| {
                let name = image_name(&process, &mut [0; 32_768])?;
                let path = Path::new(&name);
                // The isolated icon reader also rejects network paths,
                // mapped drives, junctions and cloud placeholders.
                if !path.is_absolute() || !path.extension()?.eq_ignore_ascii_case("exe") {
                    return None;
                }
                probe.app_icon(path)
            })?;
        if window_pid(hwnd) != Some(pid) || (app != pid && hosted_app(hwnd, pid) != Some(app)) {
            return None;
        }
        Some(pixels)
    }

    /// Read a single image resource. Callers must validate the source path.
    pub(crate) fn extract(path: &Path, index: i32) -> Option<Vec<u8>> {
        let mut wide: Vec<_> = path.as_os_str().encode_wide().collect();
        if wide.is_empty() || wide.len() > 32_767 || wide.contains(&0) {
            return None;
        }
        wide.push(0);
        let mut icon = null_mut();
        let count = unsafe {
            PrivateExtractIconsW(
                wide.as_ptr(),
                index,
                EDGE,
                EDGE,
                &mut icon,
                null_mut(),
                1,
                0,
            )
        };
        if icon.is_null() {
            return None;
        }
        let pixels = if count == 1 { render(icon) } else { None };
        unsafe { DestroyIcon(icon) };
        pixels
    }

    pub(crate) fn render(icon: HICON) -> Option<Vec<u8>> {
        if icon.is_null() {
            return None;
        }
        // Draw over black and white in a single top-down DIB. This also handles
        // legacy icons with a transparency mask and no meaningful alpha byte.
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: EDGE,
                biHeight: -2 * EDGE,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            let mut pixels = None;
            if !old.is_null() && !bits.is_null() {
                // Each 32-bit scanline is already DWORD aligned. Flush GDI's
                // queued writes before reading the two contiguous pixel planes.
                let data = bits.cast::<u8>();
                data.write_bytes(0, BYTES);
                data.add(BYTES).write_bytes(255, BYTES);
                let draw = |y| DrawIconEx(dc, 0, y, icon, EDGE, EDGE, 0, null_mut(), DI_NORMAL);
                if draw(0) != 0 && draw(EDGE) != 0 && GdiFlush() != 0 {
                    let samples = slice::from_raw_parts(data, 2 * BYTES);
                    let rgba = super::straight_rgba(samples);
                    if rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0) {
                        pixels = Some(rgba);
                    }
                }
                SelectObject(dc, old);
            }
            DeleteDC(dc);
            DeleteObject(bitmap);
            pixels
        }
    }
}

fn straight_rgba(samples: &[u8]) -> Vec<u8> {
    let (black, white) = samples.split_at(samples.len() / 2);
    let mut rgba = Vec::with_capacity(black.len());
    for (b, w) in black
        .as_chunks::<4>()
        .0
        .iter()
        .zip(white.as_chunks::<4>().0)
    {
        // White minus black is the background contribution (1 - alpha).
        let alpha = 255 - w[0].saturating_sub(b[0]);
        let a = u16::from(alpha);
        let straight = |c: u8| ((u16::from(c) * 255 + a / 2) / a.max(1)).min(255) as u8;
        rgba.extend_from_slice(&[straight(b[2]), straight(b[1]), straight(b[0]), alpha]);
    }
    rgba
}

#[cfg(test)]
mod tests {
    #[test]
    fn replaces_pending_rows_and_rejects_late_icons_after_reset() {
        let a = (1, 100);
        let b = (2, 100);
        let c = (3, 200);
        let mut queue = super::Queue {
            visible: vec![a, b],
            ..Default::default()
        };
        let (session, key, _) = queue.next().unwrap();
        queue.visible = vec![c];
        assert!(!queue.accept(session, key));
        assert_eq!(queue.next(), Some((session, c, false)));
        assert!(queue.accept(session, c));
        queue.visible = vec![c, a];
        assert_eq!(queue.next(), Some((session, a, false)));
        assert_eq!(queue.next(), None);

        queue.reset();
        queue.visible.push(a);
        let (new_session, _, _) = queue.next().unwrap();
        assert!(!queue.accept(session, a));
        assert!(queue.accept(new_session, a));
        assert_eq!(queue.next(), None);
    }

    #[test]
    fn visible_pairs_and_sidebar_take_priority_over_resource_fallback() {
        let mut queue = super::Queue::default();
        // Six visible pairs, eight sidebar slots, plus one repeated entry.
        queue.visible.extend((1..=20).map(|h| (h, 42)));
        queue.visible.push((1, 42));
        for h in 1..=20 {
            let key = (h, 42);
            assert_eq!(queue.next(), Some((0, key, false)));
            queue.defer(0, key);
        }
        assert_eq!(queue.next(), Some((0, (1, 42), true)));
        queue.reset();
        queue.defer(0, (1, 42));
        assert_eq!(queue.next(), None);
    }

    #[test]
    fn cached_pixels_are_bounded_by_process_identity_time_and_count() {
        use super::{CACHE_SIZE, Instant, REUSE, Recent};
        let mut cache = Recent(Default::default());
        let time = Instant::now();
        cache.remember((1, 10), time, "a");
        assert_eq!(cache.get((1, 10), time), Some(&"a"));
        assert_eq!(cache.get((1, 20), time), None);
        assert_eq!(cache.get((1, 10), time + REUSE), None);
        cache.remember((1, 10), time, "b");
        assert_eq!(cache.get((1, 10), time), Some(&"b"));
        for h in 2..=(CACHE_SIZE as isize + 1) {
            cache.remember((h, 10), time, "c");
        }
        assert_eq!(cache.0.len(), CACHE_SIZE);
        assert_eq!(cache.get((1, 10), time), None);
    }

    #[cfg(windows)]
    #[test]
    fn invalid_handles_and_embedded_nuls_do_not_produce_images() {
        use super::native;
        assert!(native::window_icon((0, 0)).is_none());
        assert!(native::render(std::ptr::null_mut()).is_none());
        assert!(native::extract(std::path::Path::new("C:\\app.exe\0junk"), 0).is_none());
    }

    #[test]
    fn converts_masked_and_translucent_bgra_to_straight_rgba() {
        let samples = [
            0, 0, 0, 0, 30, 20, 10, 0, 0, 64, 128, 128, // black background
            255, 255, 255, 255, 30, 20, 10, 0, 127, 191, 255, 255, // white
        ];
        assert_eq!(
            super::straight_rgba(&samples),
            [0, 0, 0, 0, 10, 20, 30, 255, 255, 128, 0, 128]
        );
    }
}
