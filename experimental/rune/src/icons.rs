//! Window icons for the background worker. No shell extensions or file lookups.

#[cfg(windows)]
pub use native::rgba;

type Key = (isize, u32);

#[derive(Default)]
struct Queue {
    session: u64,
    visible: Vec<Key>,
    started: std::collections::HashSet<Key>,
}

impl Queue {
    fn reset(&mut self) {
        self.session = self.session.wrapping_add(1);
        self.visible.clear();
        self.started.clear();
    }

    fn next(&mut self) -> Option<(u64, Key)> {
        let key = self.visible.iter().find(|&&key| self.started.insert(key))?;
        Some((self.session, *key))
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
    use super::Queue;
    use std::sync::{Arc, Mutex, mpsc};

    pub struct Loader {
        queue: Arc<Mutex<Queue>>,
        wake: mpsc::SyncSender<()>,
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
                    while rx.recv().is_ok() {
                        loop {
                            // Release the lock before calling another window's procedure.
                            let job = pending.lock().unwrap().next();
                            let Some((session, key)) = job else { break };
                            let Some(bytes) = super::rgba(key.0, key.1) else {
                                continue;
                            };
                            let source = pending.clone();
                            me.update_if(move |state, _| {
                                if !Arc::ptr_eq(&source, &state.desktop.loader.queue)
                                    || !source.lock().unwrap().accept(session, key)
                                {
                                    return false;
                                }
                                state
                                    .icons
                                    .insert(key, rune::Pixels::from_rgba(32, 32, bytes));
                                true
                            });
                        }
                    }
                });
            Self { queue, wake }
        }

        pub fn reset(&mut self) {
            self.queue.lock().unwrap().reset();
        }

        pub fn request<'a>(&mut self, rows: impl Iterator<Item = &'a crate::model::Entry> + Clone) {
            let keys = rows.map(|e| (e.hwnd, e.pid));
            let mut queue = self.queue.lock().unwrap();
            if queue.visible.iter().copied().eq(keys.clone()) {
                return;
            }
            queue.visible.clear();
            queue.visible.extend(keys);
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
    use std::{mem::size_of, ptr::null_mut, slice};
    use windows_sys::Win32::{Foundation::HWND, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

    const EDGE: i32 = 32;
    const BYTES: usize = (EDGE * EDGE * 4) as usize;

    fn belongs_to(hwnd: HWND, pid: u32) -> bool {
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut owner) != 0 && owner == pid }
    }

    /// Returns 32x32 top-down, straight-alpha RGBA for a live window.
    pub fn rgba(hwnd: isize, pid: u32) -> Option<Vec<u8>> {
        let hwnd = hwnd as HWND;
        if hwnd.is_null() || pid == 0 || !belongs_to(hwnd, pid) {
            return None;
        }
        // WM_GETICON and class icons are borrowed. Only destroy our copy.
        unsafe {
            let mut borrowed = 0;
            let sent = SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                ICON_BIG as usize,
                0,
                SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
                30,
                &mut borrowed,
            );
            let mut icon = if sent != 0 && borrowed != 0 {
                CopyIcon(borrowed as HICON)
            } else {
                null_mut()
            };
            for slot in [GCLP_HICON, GCLP_HICONSM] {
                if !icon.is_null() {
                    break;
                }
                #[cfg(target_pointer_width = "64")]
                let class_icon = GetClassLongPtrW(hwnd, slot);
                #[cfg(target_pointer_width = "32")]
                let class_icon = GetClassLongW(hwnd, slot);
                if class_icon != 0 {
                    icon = CopyIcon(class_icon as HICON);
                }
            }
            if icon.is_null() {
                return None;
            }
            let pixels = render(icon);
            DestroyIcon(icon);
            pixels.filter(|_| belongs_to(hwnd, pid))
        }
    }

    pub(crate) fn render(icon: HICON) -> Option<Vec<u8>> {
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
            if !old.is_null() {
                // Each 32-bit scanline is already DWORD aligned. Flush GDI's
                // queued writes before reading the two contiguous pixel planes.
                let data = bits.cast::<u8>();
                data.write_bytes(0, BYTES);
                data.add(BYTES).write_bytes(255, BYTES);
                let draw = |y| DrawIconEx(dc, 0, y, icon, EDGE, EDGE, 0, null_mut(), DI_NORMAL);
                if draw(0) != 0 && draw(EDGE) != 0 && GdiFlush() != 0 {
                    let samples = slice::from_raw_parts(data, 2 * BYTES);
                    pixels = Some(super::straight_rgba(samples));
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
        let (session, key) = queue.next().unwrap();
        queue.visible = vec![c];
        assert!(!queue.accept(session, key));
        assert_eq!(queue.next(), Some((session, c)));
        assert!(queue.accept(session, c));
        queue.visible = vec![c, a];
        assert_eq!(queue.next(), Some((session, a)));
        assert_eq!(queue.next(), None);

        queue.reset();
        queue.visible.push(a);
        let (new_session, _) = queue.next().unwrap();
        assert!(!queue.accept(session, a));
        assert!(queue.accept(new_session, a));
        assert_eq!(queue.next(), None);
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
