//! Win32 worker operations. Never pass a search string to a command interpreter.
use super::{Catalog, Item, Kind, excluded, executable_file, has_extension};
use std::collections::{HashSet, VecDeque};
use std::ffi::{OsStr, OsString, c_void};
use std::os::windows::{
    ffi::{OsStrExt, OsStringExt},
    fs::MetadataExt,
};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Storage::FileSystem::*,
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
    UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl, w};

pub(crate) const STORE_PREFIX: &str = r"shell:AppsFolder\";
const SKIP: u32 = FILE_ATTRIBUTE_HIDDEN
    | FILE_ATTRIBUTE_SYSTEM
    | FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
    | FILE_ATTRIBUTE_RECALL_ON_OPEN;

struct Apartment;
impl Apartment {
    fn new() -> Option<Self> {
        let hr = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
        if hr >= 0 { Some(Self) } else { None }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

// SAFETY: value is a shell-returned, NUL-terminated CoTaskMem string or null.
unsafe fn take_name(value: *mut u16) -> Option<OsString> {
    if value.is_null() {
        return None;
    }
    unsafe {
        let mut len = 0;
        while len < 32_768 && *value.add(len) != 0 {
            len += 1;
        }
        let result = (1..32_768)
            .contains(&len)
            .then(|| OsString::from_wide(std::slice::from_raw_parts(value, len)));
        CoTaskMemFree(value.cast());
        result
    }
}

fn root(id: &GUID) -> Option<PathBuf> {
    let mut raw = null_mut();
    let ok =
        unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY as u32, null_mut(), &mut raw) } >= 0;
    let path = PathBuf::from(unsafe { take_name(raw) }?);
    let std::path::Component::Prefix(p) = path.components().next()? else {
        return None;
    };
    let std::path::Prefix::Disk(letter) = p.kind() else {
        return None;
    };
    let drive = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // DRIVE_FIXED. Skip mapped drives, UNC folders and whole-volume redirects.
    (ok && path.is_absolute()
        && path.file_name().is_some()
        && unsafe { GetDriveTypeW(drive.as_ptr()) } == 3)
        .then_some(path)
}

fn local_entry(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.file_attributes() & SKIP == 0)
}

pub fn scan_apps() -> Catalog {
    let _com = Apartment::new();
    let mut entries = walk(
        &[(FOLDERID_Programs, 8), (FOLDERID_CommonPrograms, 8)],
        true,
        2_048,
    );
    // A third-party shell extension can stall AppsFolder. Do not let it delay
    // the shortcut list indefinitely or create more stuck workers on refresh.
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    };
    static BUSY: AtomicBool = AtomicBool::new(false);
    if !BUSY.swap(true, Ordering::AcqRel) {
        let (send, receive) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("Store apps".into())
            .spawn(move || {
                let _ = send.send(store_apps());
                BUSY.store(false, Ordering::Release);
            });
        if spawned.is_err() {
            BUSY.store(false, Ordering::Release);
        } else if let Ok(apps) = receive.recv_timeout(Duration::from_millis(950)) {
            entries.extend(apps);
        }
    }
    // Bare system names also work on installs without Start shortcuts.
    // Get the trusted system directory from Windows, never from PATH.
    let mut buf = [0; 1024];
    let len = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    } as usize;
    if (1..buf.len()).contains(&len) {
        let system = PathBuf::from(OsString::from_wide(&buf[..len]));
        for name in [
            "notepad",
            "mspaint",
            "calc",
            "cmd",
            "charmap",
            "snippingtool",
            "taskmgr",
        ] {
            let path = system.join(format!("{name}.exe"));
            if local_entry(&path) {
                entries.push(Item {
                    title: name.into(),
                    kind: Kind::App,
                    path,
                });
            }
        }
    }
    // Desktop shortcuts must not shadow a Start menu or packaged app just
    // because they happened to be enumerated earlier in the directory walk.
    entries.extend(walk(
        &[(FOLDERID_Desktop, 0), (FOLDERID_PublicDesktop, 0)],
        true,
        512,
    ));
    Catalog::build(entries, true)
}

pub fn scan_files() -> Catalog {
    let _com = Apartment::new();
    let entries = walk(
        &[
            (FOLDERID_Desktop, 8),
            (FOLDERID_Documents, 8),
            (FOLDERID_Downloads, 8),
            (FOLDERID_Pictures, 8),
            (FOLDERID_Music, 8),
            (FOLDERID_Videos, 8),
            (FOLDERID_OneDrive, 8),
            (FOLDERID_Profile, 8),
        ],
        false,
        12_000,
    );
    Catalog::build(entries, false)
}

fn walk(roots: &[(GUID, u8)], apps: bool, limit: usize) -> Vec<Item> {
    let mut pending = VecDeque::new();
    for (id, depth) in roots {
        if let Some(path) = root(id) {
            pending.push_back((path, *depth));
        }
    }
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    let mut visited = 0;
    let started = Instant::now();
    // Breadth-first search gives the standard locations a chance before
    // descending into the user's other folders. No symlinks or placeholders.
    while let Some((dir, depth)) = pending.pop_front() {
        if seen.len() >= 2_048 || started.elapsed() > Duration::from_secs(5) {
            break;
        }
        if !seen.insert(dir.to_string_lossy().to_lowercase()) || !local_entry(&dir) {
            continue;
        }
        let Ok(children) = dir.read_dir() else {
            continue;
        };
        for child in children.flatten() {
            visited += 1;
            if rows.len() >= limit
                || visited > 32_000
                || (visited % 128 == 0 && started.elapsed() > Duration::from_secs(5))
            {
                return rows;
            }
            let name = child.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if excluded(name) || name.chars().any(char::is_control) {
                continue;
            }
            let Ok(meta) = child.metadata() else {
                continue;
            };
            if meta.file_attributes() & SKIP != 0 {
                continue;
            }
            let path = child.path();
            if path.as_os_str().len() > 1024 {
                continue;
            }
            let (title, kind) = if meta.is_dir() {
                if depth > 0 && seen.len() + pending.len() < 2_048 {
                    pending.push_back((path.clone(), depth - 1));
                }
                if apps {
                    continue;
                }
                (name, Kind::Folder)
            } else if apps {
                if !has_extension(&path, &["lnk", "exe", "appref-ms"]) {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(OsStr::to_str) else {
                    continue;
                };
                (stem, Kind::App)
            } else {
                (name, Kind::File)
            };
            rows.push(Item {
                title: title.to_owned(),
                path,
                kind,
            });
        }
    }
    rows
}

pub(crate) fn valid_app_id(id: &str) -> bool {
    id.len() <= 256
        && id.split_once('!').is_some_and(|(package, app)| {
            package.contains('_')
                && !app.is_empty()
                && [package, app].into_iter().all(|s| {
                    s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                })
        })
}

fn wide(path: &Path) -> Option<Vec<u16>> {
    let mut value: Vec<_> = path.as_os_str().encode_wide().collect();
    if value.is_empty() || value.contains(&0) {
        return None;
    }
    value.push(0);
    Some(value)
}

pub fn open(item: &Item, elevated: bool) -> bool {
    let store = item
        .path
        .to_str()
        .and_then(|p| p.strip_prefix(STORE_PREFIX));
    if let Some(id) = store {
        if item.kind != Kind::App || elevated || !valid_app_id(id) {
            return false;
        }
    } else {
        if !item.path.is_absolute() || !local_entry(&item.path) {
            return false;
        }
        if elevated && (item.kind != Kind::App || !has_extension(&item.path, &["lnk", "exe"])) {
            return false;
        }
        if item.kind == Kind::File && executable_file(&item.path) {
            return reveal(item);
        }
        if item.kind == Kind::App && !has_extension(&item.path, &["lnk", "exe", "appref-ms"]) {
            return false;
        }
        if (item.kind == Kind::Folder) != item.path.is_dir() {
            return false;
        }
    }
    let Some(_com) = Apartment::new() else {
        return false;
    };
    let Some(path) = wide(&item.path) else {
        return false;
    };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: path.as_ptr(),
        lpVerb: if elevated { w!("runas") } else { null() },
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // Execute the exact shortcut with its original arguments and working
    // directory. Never expand a path as a command or append text from a query.
    unsafe {
        if store.is_none() {
            return ShellExecuteExW(&mut info) != 0;
        }
        // Resolve the canonical shell:AppsFolder identifier to a PIDL. It is
        // a virtual shell item, not a path to an executable.
        let mut pidl = null_mut();
        if SHParseDisplayName(path.as_ptr(), null_mut(), &mut pidl, 0, null_mut()) < 0
            || pidl.is_null()
        {
            return false;
        }
        info.lpFile = null();
        info.lpIDList = pidl.cast();
        info.fMask |= SEE_MASK_INVOKEIDLIST;
        let ok = ShellExecuteExW(&mut info) != 0;
        CoTaskMemFree(pidl.cast());
        ok
    }
}

pub fn reveal(item: &Item) -> bool {
    if !item.path.is_absolute() {
        return false;
    }
    let Some(_com) = Apartment::new() else {
        return false;
    };
    let Some(path) = wide(&item.path) else {
        return false;
    };
    unsafe {
        let absolute = ILCreateFromPathW(path.as_ptr());
        if absolute.is_null() {
            return false;
        }
        // With cidl == 0 the shell selects the last component in its parent.
        let result = SHOpenFolderAndSelectItems(absolute, 0, null(), 0);
        ILFree(absolute);
        result >= 0
    }
}

// IShellItem and IEnumShellItems vtable prefixes in Windows SDK order.
// Windows-sys provides the ABI functions but no generated COM interfaces.
type Ptr = *mut c_void;
#[repr(C)]
struct ShellItem {
    base: IUnknown_Vtbl,
    bind: unsafe extern "system" fn(Ptr, Ptr, *const GUID, *const GUID, *mut Ptr) -> HRESULT,
    parent: unsafe extern "system" fn(Ptr, *mut Ptr) -> HRESULT,
    name: unsafe extern "system" fn(Ptr, SIGDN, *mut *mut u16) -> HRESULT,
}
#[repr(C)]
struct EnumItems {
    base: IUnknown_Vtbl,
    next: unsafe extern "system" fn(Ptr, u32, *mut Ptr, *mut u32) -> HRESULT,
}
struct Owned(Ptr);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let base = *self.0.cast::<*const IUnknown_Vtbl>();
            ((*base).Release)(self.0);
        }
    }
}

unsafe fn display_name(item: &Owned, mode: SIGDN) -> Option<String> {
    let mut raw = null_mut();
    unsafe {
        let vt = *item.0.cast::<*const ShellItem>();
        let hr = ((*vt).name)(item.0, mode, &mut raw);
        let name = take_name(raw)?;
        (hr >= 0).then(|| name.to_string_lossy().into_owned())
    }
}

fn store_apps() -> Vec<Item> {
    const ITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);
    const ENUM: GUID = GUID::from_u128(0x70629033_e363_4a28_a567_0db78006e6d7);
    let mut out = Vec::new();
    let Some(_com) = Apartment::new() else {
        return out;
    };
    unsafe {
        let mut raw = null_mut();
        if SHGetKnownFolderItem(&FOLDERID_AppsFolder, 0, null_mut(), &ITEM, &mut raw) < 0
            || raw.is_null()
        {
            return out;
        }
        let root = Owned(raw);
        let vt = *root.0.cast::<*const ShellItem>();
        let mut raw = null_mut();
        if ((*vt).bind)(root.0, null_mut(), &BHID_EnumItems, &ENUM, &mut raw) < 0 || raw.is_null() {
            return out;
        }
        let items = Owned(raw);
        let vt = *items.0.cast::<*const EnumItems>();
        for _ in 0..2_048 {
            let mut raw = null_mut();
            let mut fetched = 0;
            if ((*vt).next)(items.0, 1, &mut raw, &mut fetched) != 0 || raw.is_null() {
                break;
            }
            let item = Owned(raw);
            let Some(id) = display_name(&item, SIGDN_PARENTRELATIVEPARSING) else {
                continue;
            };
            if !valid_app_id(&id) {
                continue;
            }
            let Some(title) = display_name(&item, SIGDN_NORMALDISPLAY) else {
                continue;
            };
            out.push(Item {
                title,
                path: format!("{STORE_PREFIX}{id}").into(),
                kind: Kind::App,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_packaged_ids_but_rejects_paths_and_arguments() {
        assert!(valid_app_id(
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        ));
        for bad in [
            "",
            "abc!",
            "C:\\app.exe",
            "org_abc!app --arg",
            "org_abc!../app",
            "org_abc!app!more",
        ] {
            assert!(!valid_app_id(bad));
        }
    }
    #[test]
    fn never_elevate_store_or_untrusted_file_rows() {
        for path in [r"shell:AppsFolder\org_test!App", "relative.exe"] {
            let item = Item {
                title: "test".into(),
                path: path.into(),
                kind: Kind::App,
            };
            assert!(!open(&item, true));
        }
    }
}
