//! Small, bounded request/reply transport for isolated Windows helpers.
//! Only call capture from a worker. The response can be partial on timeout.
use std::{
    io::{Read, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Command, Stdio},
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{Pipes::PeekNamedPipe, Threading::CREATE_NO_WINDOW};

const MAX_BYTES: usize = 512 * 1024;

pub fn watchdog(timeout: Duration) -> bool {
    thread::Builder::new()
        .spawn(move || {
            thread::sleep(timeout);
            std::process::exit(0);
        })
        .is_ok()
}

pub fn capture(mode: &str, request: &[u8], timeout: Duration, live: &AtomicBool) -> Vec<u8> {
    // Only a fixed-size request may be written synchronously.
    assert!(request.len() <= 32);
    let Ok(exe) = std::env::current_exe() else {
        return Vec::new();
    };
    let Ok(mut child) = Command::new(exe)
        .arg(mode)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(if request.is_empty() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
    else {
        return Vec::new();
    };
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(request).is_err()
    {
        let _ = child.kill();
        return Vec::new();
    }
    let deadline = Instant::now() + timeout;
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
    data
}
