//! Delayed paste in Explorer. Copy and Cut only publish a file list and a
//! preferred drop effect. The eventual paste target performs the transfer.
use std::{
    mem::{forget, offset_of, size_of},
    os::windows::ffi::OsStrExt,
    path::{Component, Path, Prefix},
    ptr::{copy_nonoverlapping, null, null_mut},
    thread,
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::{GlobalFree, HGLOBAL, HWND},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW,
                SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::{CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY, DROPEFFECT_MOVE},
        },
        UI::{
            Shell::{CFSTR_PREFERREDDROPEFFECT, DROPFILES},
            WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
        },
    },
    core::w,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Copy,
    Cut,
    Path,
}

const INVALID: &str = "文件路径无效或过长";
const FAILED: &str = "无法写入剪贴板，请重试";

fn payload(path: &Path, mode: Mode) -> Result<Vec<u8>, &'static str> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err(INVALID);
    };
    if !path.is_absolute()
        || path.file_name().is_none()
        || !matches!(
            prefix.kind(),
            Prefix::Disk(_)
                | Prefix::UNC(_, _)
                | Prefix::VerbatimDisk(_)
                | Prefix::VerbatimUNC(_, _)
        )
    {
        return Err(INVALID);
    }

    let mut buf = Vec::new();
    if mode != Mode::Path {
        // DROPFILES is packed. Set the byte offset and fWide, leaving pt/fNC zeroed.
        let size = size_of::<DROPFILES>();
        buf.resize(size, 0);
        buf[..4].copy_from_slice(&(size as u32).to_le_bytes());
        buf[offset_of!(DROPFILES, fWide)..].copy_from_slice(&1i32.to_le_bytes());
    }
    for (i, unit) in path.as_os_str().encode_wide().enumerate() {
        // A NUL inside a path would inject a second file into the list.
        if unit == 0 || i >= 32_766 {
            return Err(INVALID);
        }
        buf.extend_from_slice(&unit.to_le_bytes());
    }
    buf.extend_from_slice(&[0, 0]);
    if mode != Mode::Path {
        buf.extend_from_slice(&[0, 0]); // list terminator after the file terminator
    }
    Ok(buf)
}

struct Block(HGLOBAL);
impl Block {
    fn new(bytes: &[u8]) -> Result<Self, &'static str> {
        // SAFETY: Win32 requires movable shared data. A successful GlobalLock
        // makes the entire allocation writable until the paired GlobalUnlock.
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len());
            if h.is_null() {
                return Err(FAILED);
            }
            let block = Self(h);
            let dst = GlobalLock(h);
            if dst.is_null() {
                return Err(FAILED);
            }
            copy_nonoverlapping(bytes.as_ptr(), dst.cast(), bytes.len());
            GlobalUnlock(h);
            Ok(block)
        }
    }

    fn publish(self, format: u32) -> Result<(), &'static str> {
        if unsafe { SetClipboardData(format, self.0) }.is_null() {
            return Err(FAILED);
        }
        forget(self); // Successful SetClipboardData transfers ownership to Windows.
        Ok(())
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        unsafe { GlobalFree(self.0) };
    }
}

struct Clipboard(HWND);

impl Clipboard {
    fn open() -> Result<Self, &'static str> {
        // EmptyClipboard after OpenClipboard(NULL) leaves no owner and can
        // break SetClipboardData. Use a message-only window on this worker.
        let window = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null(),
            )
        };
        if window.is_null() {
            return Err(FAILED);
        }
        for delay in [0, 10, 20, 40, 80, 120] {
            if delay > 0 {
                thread::sleep(Duration::from_millis(delay));
            }
            if unsafe { OpenClipboard(window) } != 0 {
                return Ok(Self(window));
            }
        }
        unsafe { DestroyWindow(window) };
        Err("剪贴板被占用，请稍后重试")
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // All formats are rendered immediately. Windows retains their data
        // when the worker's temporary owner window goes away.
        unsafe {
            CloseClipboard();
            DestroyWindow(self.0);
        }
    }
}

/// Call only on the clipboard worker. Prepare every block before replacing
/// clipboard contents, and release the clipboard before reporting success.
pub fn put(path: &Path, mode: Mode) -> Result<(), &'static str> {
    let data = Block::new(&payload(path, mode)?)?;
    let effect = match mode {
        Mode::Copy => Some(DROPEFFECT_COPY),
        Mode::Cut => Some(DROPEFFECT_MOVE),
        Mode::Path => None,
    };
    let extra = if let Some(effect) = effect {
        let format = unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) };
        if format == 0 {
            return Err(FAILED);
        }
        Some((format, Block::new(&effect.to_le_bytes())?))
    } else {
        None
    };

    let _clipboard = Clipboard::open()?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err(FAILED);
    }
    if let Some((format, block)) = extra {
        data.publish(CF_HDROP.into())?;
        if block.publish(format).is_err() {
            // Never intentionally leave a Cut looking like an ordinary Copy.
            unsafe { EmptyClipboard() };
            return Err(FAILED);
        }
    } else {
        data.publish(CF_UNICODETEXT.into())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Shell::DragQueryFileW;

    #[test]
    fn shell_accepts_a_single_unicode_file_or_folder_beyond_max_path() {
        let long = format!(r"C:\{}项目 😀\文稿 1.txt", r"数据\".repeat(120));
        for (mode, name) in [
            (Mode::Cut, long.as_str()),
            (Mode::Copy, r"C:\应用 程序\资料"),
        ] {
            let bytes = payload(Path::new(name), mode).unwrap();
            assert!(bytes.ends_with(&[0; 4]));
            // Use a private memory block, never the system clipboard.
            let block = Block::new(&bytes).unwrap();
            let mut out = vec![0; name.encode_utf16().count() + 1];
            unsafe {
                assert_eq!(DragQueryFileW(block.0, u32::MAX, null_mut(), 0), 1);
                let copied = DragQueryFileW(block.0, 0, out.as_mut_ptr(), out.len() as u32);
                assert_eq!(String::from_utf16(&out[..copied as usize]).unwrap(), name);
            }
        }
    }

    #[test]
    fn plain_path_has_one_terminator_and_no_drop_header() {
        let name = r"\\server\share\资料 中文.pdf";
        let bytes = payload(Path::new(name), Mode::Path).unwrap();
        let words: Vec<_> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect();
        assert_eq!(String::from_utf16(&words).unwrap(), format!("{name}\0"));
    }

    #[test]
    fn reject_relative_device_root_and_injected_paths() {
        for invalid in [
            r"file.txt",
            r"C:relative",
            r"C:\",
            r"\\.\pipe\test",
            "C:\\first\0C:\\second",
            &format!("C:\\{}", "x".repeat(32_764)),
        ] {
            assert_eq!(payload(Path::new(invalid), Mode::Cut), Err(INVALID));
        }
    }
}
