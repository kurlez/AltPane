//! One reusable, short-lived reader for launcher icons. A broken package or
//! icon handler cannot block the next batch indefinitely or crash the switcher.
//! The request is a little-endian u16 length followed by a UTF-8 path. A reply
//! is exactly 32×32 RGBA, all-zero for "no icon". No filenames on the command
//! line and no image decoders or untrusted dimensions in the parent.

use crate::catalog::shell::{STORE_PREFIX, valid_app_id};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::windows::{fs::MetadataExt, io::AsRawHandle, process::CommandExt},
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::null_mut,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Storage::FileSystem::{
        FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, GetDriveTypeW,
    },
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        Pipes::PeekNamedPipe,
        Threading::CREATE_NO_WINDOW,
    },
};

const WINDOW_PREFIX: &str = "altpane:window:";
const ARG: &str = "--altpane-app-icon-probe";
const MAX_PATH_BYTES: usize = 2048;
const BYTES: usize = 32 * 32 * 4;
const TIMEOUT: Duration = Duration::from_millis(800);
const IDLE: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(crate) struct Probe {
    child: Option<Child>,
}

impl Probe {
    pub(crate) fn window_icon(&mut self, raw: isize, pid: u32) -> Option<Vec<u8>> {
        self.app_icon(Path::new(&format!("{WINDOW_PREFIX}{raw}:{pid}")))
    }

    pub(crate) fn store_icon(&mut self, aumid: &str) -> Option<Vec<u8>> {
        if !valid_app_id(aumid) {
            return None;
        }
        self.app_icon(Path::new(&format!("{STORE_PREFIX}{aumid}")))
    }

    pub(crate) fn app_icon(&mut self, path: &Path) -> Option<Vec<u8>> {
        let name = path.to_str()?;
        if name.is_empty() || name.len() > MAX_PATH_BYTES || name.contains('\0') {
            return None;
        }
        if self
            .child
            .as_mut()
            .is_none_or(|c| !matches!(c.try_wait(), Ok(None)))
        {
            self.child = Some(
                Command::new(std::env::current_exe().ok()?)
                    .arg(ARG)
                    .creation_flags(CREATE_NO_WINDOW)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok()?,
            );
        }
        let child = self.child.as_mut()?;
        match exchange(child, name) {
            Ok(data) => data.iter().any(|&b| b != 0).then_some(data),
            Err(_) => {
                let _ = child.kill();
                self.child = None;
                None
            }
        }
    }
}

fn exchange(child: &mut Child, path: &str) -> io::Result<Vec<u8>> {
    // One small request at a time. Read only available bytes, not an unbounded
    // read_exact, since shell components could inherit the output handle.
    let input = child.stdin.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
    input.write_all(&(path.len() as u16).to_le_bytes())?;
    input.write_all(path.as_bytes())?;
    let output = child.stdout.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
    let deadline = Instant::now() + TIMEOUT;
    let mut data = vec![0; BYTES];
    let mut offset = 0;
    while offset < BYTES {
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut available = 0;
        if unsafe {
            PeekNamedPipe(
                output.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut available,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let bytes = (available as usize).min(BYTES - offset);
        if bytes == 0 {
            thread::sleep(Duration::from_millis(4));
        } else {
            output.read_exact(&mut data[offset..offset + bytes])?;
            offset += bytes;
        }
    }
    Ok(data)
}

/// Dispatch before creating any UI or registering the main instance.
pub fn helper() -> bool {
    if !std::env::args_os().skip(1).eq([ARG]) {
        return false;
    }
    // Exit after a few idle seconds even if the parent is still caching icons.
    // Also bounds a blocked shell call if the parent unexpectedly disappears.
    let (ping, rx) = mpsc::channel();
    if thread::Builder::new()
        .spawn(move || {
            while rx.recv_timeout(IDLE).is_ok() {}
            std::process::exit(0);
        })
        .is_err()
    {
        return true;
    }
    let com = unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32) } >= 0;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut size = [0u8; 2];
    let mut buf = [0u8; MAX_PATH_BYTES];
    while input.read_exact(&mut size).is_ok() {
        let Some(bytes) = buf.get_mut(..u16::from_le_bytes(size) as usize) else {
            break;
        };
        if bytes.is_empty() || input.read_exact(bytes).is_err() {
            break;
        }
        let Ok(path) = std::str::from_utf8(bytes) else {
            break;
        };
        let _ = ping.send(());
        let icon = resolve(path, com);
        let data = icon
            .as_deref()
            .filter(|p| p.len() == BYTES)
            .unwrap_or(&[0; BYTES]);
        if output.write_all(data).and_then(|_| output.flush()).is_err() {
            break;
        }
    }
    if com {
        unsafe { CoUninitialize() };
    }
    true
}

fn resolve(name: &str, com: bool) -> Option<Vec<u8>> {
    if let Some(id) = name.strip_prefix(STORE_PREFIX) {
        return com.then(|| super::packaged::icon(id)).flatten();
    }
    if let Some(source) = name.strip_prefix(WINDOW_PREFIX) {
        if !com {
            return None;
        }
        let (raw, pid) = source.split_once(':')?;
        let (id, relaunch) =
            crate::icons::native::window_properties(raw.parse().ok()?, pid.parse().ok()?)?;
        return relaunch_icon(&relaunch).or_else(|| super::packaged::icon(&id));
    }
    let path = Path::new(name);
    if !local_file(path) {
        return None;
    }
    let ext = path.extension()?;
    if ext.eq_ignore_ascii_case("exe") {
        return crate::icons::native::extract(path, 0);
    }
    if !ext.eq_ignore_ascii_case("lnk") {
        return None;
    }

    // Never hand the shortcut to a Shell icon handler. Read only the local
    // resource and executable fields without attempting link resolution.
    const MAX_LINK: u64 = 256 * 1024;
    let mut data = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_LINK + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() > MAX_LINK as usize {
        return None;
    }
    let candidates = super::link::resources(&data);
    let packaged = candidates
        .iter()
        .any(|(name, _)| name.starts_with(STORE_PREFIX));
    for (name, index) in candidates {
        if let Some(id) = name.strip_prefix(STORE_PREFIX) {
            if com && let Some(icon) = super::packaged::icon(id) {
                return Some(icon);
            }
            continue;
        }
        let (name, index) = icon_location(&name, index);
        if let Some(file) = resource(name, path)
            // Keep a branded fallback instead of showing the launcher itself.
            && !file.file_name().is_some_and(|n| {
                n.eq_ignore_ascii_case("Update.exe")
                    || (packaged && n.eq_ignore_ascii_case("explorer.exe"))
            })
            && local_file(&file)
            && let Some(bytes) = crate::icons::native::extract(&file, index)
        {
            return Some(bytes);
        }
    }
    None
}

fn relaunch_icon(name: &str) -> Option<Vec<u8>> {
    let (name, index) = icon_location(name, 0);
    // Window properties are untrusted. Never resolve a relative path against
    // the switcher or attempt to load a shell extension from a relaunch string.
    let path = resource(name, Path::new(""))?;
    if local_file(&path) {
        crate::icons::native::extract(&path, index)
    } else {
        None
    }
}

fn icon_location(name: &str, default: i32) -> (&str, i32) {
    let location = name.trim().strip_prefix('@').unwrap_or(name).trim();
    if let Some((file, suffix)) = location.rsplit_once(',')
        && let Ok(index) = suffix.trim().parse::<i32>()
    {
        return (file, index);
    }
    (location, default)
}

fn resource(name: &str, link: &Path) -> Option<PathBuf> {
    let name = name.trim().trim_matches('"');
    let path = if let Some(rest) = name.strip_prefix('%') {
        let (var, tail) = rest.split_once('%')?;
        if ![
            "SystemRoot",
            "windir",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "LocalAppData",
            "AppData",
            "ProgramData",
            "UserProfile",
            "SystemDrive",
            "ProgramW6432",
        ]
        .iter()
        .any(|v| var.eq_ignore_ascii_case(v))
        {
            return None;
        }
        let mut full = std::env::var_os(var)?;
        full.push(tail);
        PathBuf::from(full)
    } else {
        PathBuf::from(name)
    };
    // Some installers store only a relative executable. Resolve the
    // components against the link directory without shell or filesystem I/O.
    let path = if path.is_absolute() {
        path
    } else {
        let mut dir = link.parent()?.to_owned();
        for part in path.components() {
            match part {
                Component::Normal(segment) => dir.push(segment),
                Component::CurDir => (),
                Component::ParentDir if dir.pop() => (),
                _ => return None,
            }
        }
        dir
    };
    let ext = path.extension()?;
    ["exe", "dll", "ico", "icl"]
        .iter()
        .any(|x| ext.eq_ignore_ascii_case(x))
        .then_some(path)
}

fn local_file(path: &Path) -> bool {
    const SKIP: u32 = FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    let Some(s) = path.to_str() else { return false };
    // Check the string before asking Windows for metadata. Reject UNC,
    // device paths, streams, traversal, mapped drives and junctions.
    if !s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        || s.as_bytes().get(1..3) != Some(b":\\")
        || s[3..].contains(['/', ':', '"', '*', '?', '<', '>', '|'])
        || s.chars().any(char::is_control)
        || s[3..]
            .split('\\')
            .any(|part| part.is_empty() || part.ends_with([' ', '.']))
    {
        return false;
    }
    let root = [s.as_bytes()[0] as u16, b':' as u16, b'\\' as u16, 0];
    if unsafe { GetDriveTypeW(root.as_ptr()) } != 3 {
        return false;
    }
    let mut part = PathBuf::new();
    for comp in path.components() {
        part.push(comp);
        if part.file_name().is_some()
            && !part.symlink_metadata().is_ok_and(|meta| {
                meta.file_attributes() & SKIP == 0 && (part != path || meta.is_file())
            })
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_locations_support_quoted_paths_and_signed_indexes() {
        assert_eq!(
            icon_location(r#"@"C:\app,tools\app.dll",-17"#, 0),
            (r#""C:\app,tools\app.dll""#, -17)
        );
        assert_eq!(
            icon_location(r"C:\app,tools\app.ico", 9),
            (r"C:\app,tools\app.ico", 9)
        );
        assert!(relaunch_icon(r"foo.exe,0").is_none());
        assert!(relaunch_icon(r"\\server\folder\foo.ico,0").is_none());
        assert!(relaunch_icon("shell:AppsFolder\\bad").is_none());
    }

    #[test]
    fn reject_remote_and_non_resource_inputs() {
        let link = Path::new(r"C:\Shortcuts\app.lnk");
        for s in [
            r"\\server\share\a.dll",
            r"\\?\C:\windows\a.exe",
            r"C:\temp\..\x.exe",
            r"D:\x:ads.ico",
            r"c:relative.exe",
            r"https://test/app.exe",
        ] {
            assert!(!local_file(Path::new(s)));
        }
        for s in [r"C:\windows\a.cmd", r"C:\windows\a.lnk", r"%PATH%\foo.ico"] {
            assert!(resource(s, link).is_none());
        }
        assert_eq!(
            resource(r#""C:\Program Files\a.DLL""#, link).unwrap(),
            Path::new(r"C:\Program Files\a.DLL")
        );
        assert_eq!(
            resource(r"..\Apps\工具.exe", link).unwrap(),
            Path::new(r"C:\Apps\工具.exe")
        );
        assert!(resource(r"..\..\app.exe", link).is_none());
        assert!(resource(r"D:other.exe", link).is_none());
        let mut probe = Probe::default();
        assert!(probe.store_icon("invalid!../../file").is_none());
        assert!(probe.child.is_none());
    }
}
