//! Everything 1.4 Unicode IPC. A fresh message-only window on the calling
//! worker thread receives one bounded reply. No DLL, subprocess or HTTP.
use super::{DOCUMENTS, Item, Kind, Scope, excluded, has_extension, plan};
use std::path::PathBuf;

const MAX_ITEMS: usize = 64;
const MAX_BYTES: usize = 512 * 1024;

fn request(query: &str) -> Option<(Scope, String)> {
    let (scope, text) = plan(query);
    if text.is_empty() || text.len() > 1_024 || text.contains('\0') {
        return None;
    }
    let mut search = match scope {
        Scope::Folders => "folder:".to_owned(),
        Scope::Files => "file:".to_owned(),
        Scope::Documents => format!("file: ext:{}", DOCUMENTS.join(";")),
        Scope::Apps => return None,
    };
    // Quote each token separately so a search string cannot switch modes.
    for word in text.split_whitespace() {
        search.push_str(" \"");
        search.push_str(&word.replace('"', "\"\""));
        search.push('"');
    }
    search.push_str(" !path:node_modules !path:AppData sort:run-count");
    Some((scope, search))
}

fn dword(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn wide(data: &[u8], offset: usize, floor: usize) -> Option<String> {
    if offset < floor || !offset.is_multiple_of(2) {
        return None;
    }
    let mut words = Vec::new();
    for pair in data.get(offset..)?.as_chunks::<2>().0.iter().take(32_768) {
        let word = u16::from_le_bytes(*pair);
        if word == 0 {
            return String::from_utf16(&words).ok();
        }
        words.push(word);
    }
    None
}

fn segment(s: &str) -> bool {
    !s.is_empty()
        && !s.ends_with([' ', '.'])
        && !excluded(s)
        && !s.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        && !s.chars().any(char::is_control)
}

fn local_path(parent: &str, name: &str) -> Option<PathBuf> {
    let (root, tail) = parent.split_at_checked(3)?;
    if !root.as_bytes()[0].is_ascii_alphabetic() || !root.ends_with(":\\") || !segment(name) {
        return None;
    }
    let tail = tail.trim_end_matches('\\');
    if !tail.is_empty() && !tail.split('\\').all(segment) {
        return None;
    }
    Some(PathBuf::from(format!(
        "{}\\{name}",
        parent.trim_end_matches('\\')
    )))
}

// EVERYTHING_IPC_LISTW contains byte offsets relative to the start of the
// packet. Validate both the fixed table and UTF-16 strings before using a row.
fn parse(data: &[u8], scope: Scope, limit: usize) -> Option<Vec<Item>> {
    let count = dword(data, 20)?;
    if data.len() > MAX_BYTES
        || count > MAX_ITEMS
        || dword(data, 12)?.checked_add(dword(data, 16)?)? != count
    {
        return None;
    }
    let floor = 28 + 12 * count;
    if floor > data.len() {
        return None;
    }
    let mut out = Vec::new();
    for i in 0..count {
        let at = 28 + 12 * i;
        let folder = dword(data, at)? & 1 != 0;
        if folder != (scope == Scope::Folders) {
            continue;
        }
        let title = wide(data, dword(data, at + 4)?, floor)?;
        let parent = wide(data, dword(data, at + 8)?, floor)?;
        let Some(path) = local_path(&parent, &title) else {
            continue;
        };
        if scope == Scope::Documents && !has_extension(&path, DOCUMENTS) {
            continue;
        }
        out.push(Item {
            title,
            path,
            kind: if folder { Kind::Folder } else { Kind::File },
        });
        if out.len() >= limit {
            break;
        }
    }
    Some(out)
}

#[cfg(windows)]
pub fn everything(query: &str, limit: usize) -> Vec<Item> {
    if limit == 0 {
        return Vec::new();
    }
    let Some((scope, search)) = request(query) else {
        return Vec::new();
    };
    win::send(&search, limit.saturating_mul(3).min(MAX_ITEMS))
        .and_then(|data| parse(&data, scope, limit))
        .unwrap_or_default()
}

#[cfg(windows)]
mod win {
    use std::cell::Cell;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::DataExchange::COPYDATASTRUCT,
        UI::{
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    };
    use windows_sys::core::w;

    thread_local! {
        static RESPONSE:Cell<Option<Vec<u8>>> = const { Cell::new(None) };
    }

    unsafe extern "system" fn receive(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        cookie: usize,
        _: usize,
    ) -> LRESULT {
        if msg != WM_COPYDATA {
            return unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
        }
        if lp == 0 {
            return 0;
        }
        // The system marshals the data and owns it for this callback only.
        let data = unsafe { &*(lp as *const COPYDATASTRUCT) };
        if data.dwData != cookie
            || data.lpData.is_null()
            || !(28..=super::MAX_BYTES).contains(&(data.cbData as usize))
        {
            return 0;
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize) };
        RESPONSE.set(Some(bytes.to_vec()));
        1
    }

    struct Receiver(HWND);
    impl Drop for Receiver {
        fn drop(&mut self) {
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }

    fn query(target: HWND, text: &str, max: usize) -> Option<Vec<u8>> {
        static NEXT: AtomicU32 = AtomicU32::new(0x41504e31);
        let cookie = NEXT.fetch_add(1, Ordering::Relaxed);
        let hwnd = unsafe {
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
        if hwnd.is_null() {
            return None;
        }
        let _receiver = Receiver(hwnd);
        RESPONSE.set(None);
        if unsafe { SetWindowSubclass(hwnd, Some(receive), cookie as usize, 0) } == 0 {
            return None;
        }
        let mut body: Vec<u8> = [hwnd as u32, cookie, 0, 0, max as u32]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        body.extend(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        let copy = COPYDATASTRUCT {
            dwData: 2,
            cbData: body.len() as u32,
            lpData: body.as_mut_ptr().cast(),
        };
        let budget = Duration::from_millis(180);
        let start = Instant::now();
        let sent = unsafe {
            SendMessageTimeoutW(
                target,
                WM_COPYDATA,
                hwnd as usize,
                &copy as *const _ as isize,
                SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                budget.as_millis() as u32,
                null_mut(),
            )
        };
        loop {
            // PeekMessage dispatches synchronous WM_COPYDATA sends. Do not
            // dequeue messages owned by any other window on this thread.
            unsafe {
                PeekMessageW(&mut MSG::default(), hwnd, 0, 0, PM_QS_SENDMESSAGE);
            }
            if let Some(reply) = RESPONSE.take() {
                return Some(reply);
            }
            let left = budget.saturating_sub(start.elapsed()).as_millis() as u32;
            if sent == 0 || left == 0 {
                return None;
            }
            unsafe {
                MsgWaitForMultipleObjectsEx(0, null(), left, QS_SENDMESSAGE, MWMO_INPUTAVAILABLE);
            }
        }
    }

    pub(super) fn send(text: &str, max: usize) -> Option<Vec<u8>> {
        use crate::native::{process_name, window_pid};
        let mut seen = Vec::new();
        for class in [
            w!("EVERYTHING_IPC_WNDCLASS"),
            w!("EVERYTHING_TASKBAR_NOTIFICATION"),
            w!("EVERYTHING"),
        ] {
            for parent in [HWND_MESSAGE, null_mut()] {
                let hwnd = unsafe { FindWindowExW(parent, null_mut(), class, null()) };
                if hwnd.is_null() || seen.contains(&hwnd) {
                    continue;
                }
                // A class name alone is not enough to identify a local search
                // provider. Never forward search text to another application.
                let Some(pid) = window_pid(hwnd) else {
                    continue;
                };
                let Some(name) = process_name(pid, &mut [0u16; 1024]) else {
                    continue;
                };
                if !["Everything", "Everything64", "Everything32"]
                    .iter()
                    .any(|n| name.eq_ignore_ascii_case(n))
                    || window_pid(hwnd) != Some(pid)
                {
                    continue;
                }
                seen.push(hwnd);
                if let Some(reply) = query(hwnd, text, max) {
                    return Some(reply);
                }
                if seen.len() >= 3 {
                    return None;
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reply(dir: &str, name: &str) -> Vec<u8> {
        let mut data = vec![0u8; 40];
        data[16] = 1;
        data[20] = 1;
        for (at, s) in [(32, name), (36, dir)] {
            let pos = (data.len() as u32).to_le_bytes();
            data[at..at + 4].copy_from_slice(&pos);
            data.extend(s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        data
    }
    #[test]
    fn unicode_reply_requires_valid_offsets_lengths_and_terminators() {
        let mut data = reply(r"C:\资料", "简历.pdf");
        let hits = parse(&data, Scope::Documents, 8).unwrap();
        assert_eq!(hits[0].path, PathBuf::from(r"C:\资料\简历.pdf"));
        assert!(parse(&data[..data.len() - 2], Scope::Files, 8).is_none());
        data[32] = 39;
        assert!(parse(&data, Scope::Files, 8).is_none());
        data[32..36].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse(&data, Scope::Files, 8).is_none());
        data[20] = 2;
        assert!(parse(&data, Scope::Files, 8).is_none());
        assert_eq!(parse(&[0; 28], Scope::Files, 8), Some(vec![]));
    }

    #[test]
    fn rejects_foreign_paths_and_checks_file_types_again() {
        for dir in [
            r"\\host\docs",
            r"C:\x\..\docs",
            r"C:\.codex\test",
            r"C:\NODE_modules",
            "workspace",
        ] {
            assert!(
                parse(&reply(dir, "hello.txt"), Scope::Files, 2)
                    .unwrap()
                    .is_empty()
            );
        }
        for name in ["app.exe", r"..\readme.txt", "foo:bar.txt", "app.exe."] {
            assert!(
                parse(&reply(r"C:\Docs", name), Scope::Documents, 2)
                    .unwrap()
                    .is_empty()
            );
        }
        let mut data = reply(r"D:\", "下载");
        data[28] = 1;
        data[16] = 0;
        data[12] = 1;
        assert_eq!(
            parse(&data, Scope::Folders, 2).unwrap()[0].kind,
            Kind::Folder
        );
        assert!(parse(&data, Scope::Files, 2).unwrap().is_empty());
    }

    #[test]
    fn search_uses_only_requested_mode_and_quotes_operators() {
        assert!(request("f ").is_none());
        assert!(request("folder:").is_none());
        assert!(
            request("Folder:资料")
                .unwrap()
                .1
                .starts_with("folder: \"资料\"")
        );
        assert!(
            request("project ext:exe")
                .unwrap()
                .1
                .contains("\"project\" \"ext:exe\"")
        );
    }
}
