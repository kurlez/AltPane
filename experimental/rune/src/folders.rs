//! Read-only Explorer and Recent snapshot. Shell extensions and COM proxies may
//! hang indefinitely, so the switcher never loads them into the UI process.

mod explorer;
mod recent;

use std::{
    collections::HashSet,
    io::{self, Read, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{Pipes::PeekNamedPipe, Threading::CREATE_NO_WINDOW};

const PROBE: &str = "--altpane-folder-probe";
const OPEN_ONLY: &str = "--altpane-open-folders";
const TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// Top-level Explorer HWND, or zero for a Recent shortcut.
    pub hwnd: isize,
    pub path: PathBuf,
}

/// Run before single-instance dispatch, tray setup or creating the Rune app.
pub fn helper() -> bool {
    let recent = std::env::args_os().skip(1).eq([PROBE]);
    if !recent && !std::env::args_os().skip(1).eq([OPEN_ONLY]) {
        return false;
    }
    // A crashed parent cannot enforce its deadline. Keep the helper short-lived
    // even if its parent exits during a call into Explorer.
    if thread::Builder::new()
        .spawn(|| {
            thread::sleep(TIMEOUT * 2);
            std::process::exit(0);
        })
        .is_err()
    {
        return true;
    }
    let links = recent.then(|| thread::Builder::new().spawn(recent::enumerate));
    explorer::enumerate();
    if let Some(Ok(links)) = links {
        let _ = links.join();
    }
    true
}

fn publish(hwnd: isize, path: &Path) {
    if let Some(text) = path.to_str().filter(|p| valid_path(p)) {
        // One UTF-8 record per write, with no file names in arguments or logs.
        let _ = writeln!(io::stdout().lock(), "{hwnd}\t{text}");
    }
}

/// Call on a worker, never the UI thread. Partial records from a hung or crashed
/// provider are ignored. Complete records already received are still usable.
pub fn collect(recent: bool, live: &AtomicBool) -> Vec<Folder> {
    if !live.load(Ordering::Acquire) {
        return Vec::new();
    }
    let Ok(exe) = std::env::current_exe() else {
        return Vec::new();
    };
    let Ok(mut child) = Command::new(exe)
        .arg(if recent { PROBE } else { OPEN_ONLY })
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
    else {
        return Vec::new();
    };
    let deadline = Instant::now() + TIMEOUT;
    let mut data = Vec::new();
    if let Some(mut pipe) = child.stdout.take() {
        let mut buf = [0; 8192];
        // Read only available bytes; a blocking read_to_end can hang even
        // after the helper exits if a shell component inherited the pipe.
        while live.load(Ordering::Acquire) && Instant::now() < deadline && data.len() < MAX_BYTES {
            let done = !matches!(child.try_wait(), Ok(None));
            let mut available = 0;
            let ok = unsafe {
                PeekNamedPipe(
                    pipe.as_raw_handle(),
                    null_mut(),
                    0,
                    null_mut(),
                    &mut available,
                    null_mut(),
                )
            };
            if ok == 0 {
                break;
            }
            if available == 0 {
                if done {
                    break;
                }
                thread::sleep(Duration::from_millis(12));
                continue;
            }
            let size = (available as usize)
                .min(buf.len())
                .min(MAX_BYTES - data.len());
            match pipe.read(&mut buf[..size]) {
                Ok(0) | Err(_) => break,
                Ok(n) => data.extend_from_slice(&buf[..n]),
            }
        }
    }
    if matches!(child.try_wait(), Ok(None)) {
        let _ = child.kill();
    }
    decode(&data)
}

fn valid_path(path: &str) -> bool {
    // Reject shell namespaces, device names, traversal, ADS and separators
    // used by the pipe protocol. No metadata lookup, even for UNC paths.
    let local = path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && path.as_bytes().get(1..3) == Some(b":\\");
    let rest = if local {
        &path[3..]
    } else if let Some(unc) = path.strip_prefix(r"\\") {
        if !unc.split_once('\\').is_some_and(|(host, share)| {
            !host.is_empty() && !share.is_empty() && !share.starts_with('\\')
        }) {
            return false;
        }
        unc
    } else {
        return false;
    };
    path.len() <= 4 * 32_767
        && !rest.starts_with('\\')
        && !rest.contains(['/', ':', '<', '>', '"', '*', '?', '|'])
        && !rest.chars().any(char::is_control)
        && !rest.split('\\').any(|part| matches!(part, "." | ".."))
}

fn decode(data: &[u8]) -> Vec<Folder> {
    let mut seen = HashSet::new();
    let mut folders = Vec::new();
    for line in data.split_inclusive(|&b| b == b'\n') {
        let Some(line) = line.strip_suffix(b"\n") else {
            continue;
        };
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
        let Some((key, path)) = line.split_once('\t') else {
            continue;
        };
        let Ok(hwnd) = key.parse::<isize>() else {
            continue;
        };
        if !valid_path(path) {
            continue;
        }
        let path = if path.len() > 3 {
            path.trim_end_matches('\\')
        } else {
            path
        };
        if seen.insert((hwnd, path.to_lowercase())) {
            folders.push(Folder {
                hwnd,
                path: path.into(),
            });
        }
    }
    // Recent files may finish before COM. Keep distinct Explorer HWNDs for
    // the same directory but do not repeat those paths as Recent entries.
    folders.sort_by_key(|row| row.hwnd == 0);
    let mut open = HashSet::new();
    folders.retain(|entry| {
        let path = entry.path.to_string_lossy().to_lowercase();
        if entry.hwnd == 0 {
            !open.contains(&path)
        } else {
            open.insert(path);
            true
        }
    });
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_complete_records_in_source_order_and_prefer_open_windows() {
        let rows = decode(
            "0\tC:\\work\n0\tC:\\Other\n12\tC:\\Work\\\n13\tC:\\Work\n0\tC:\\truncated".as_bytes(),
        );
        let keys: Vec<_> = rows.iter().map(|row| row.hwnd).collect();
        assert_eq!(keys, [12, 13, 0]);
        assert_eq!(rows[2].path, Path::new(r"C:\Other"));
    }

    #[test]
    fn reject_non_folder_paths() {
        for path in [
            r"shell:Home",
            r"\\.\C:\foo",
            r"\\?\C:\foo",
            r"C:work",
            r"D:\..\x",
            r"C:\x.exe:stream",
            r"\\server",
            r"\\server\\",
            r"C:\\",
            "C:\\x\ny",
        ] {
            assert!(!valid_path(path), "{path}");
        }
        for path in [r"C:\", r"\\server\share", r"D:\项目 & 文件"] {
            assert!(valid_path(path), "{path}");
        }
    }
}
