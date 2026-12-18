//! Copy or move one search result. Run on a dedicated thread: the modal
//! destination picker and the Shell's own progress/conflict UI own their STA.
use std::{
    ffi::{OsString, c_void},
    fs::{File, OpenOptions},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{E_NOTIMPL, HWND, MAX_PATH},
        Storage::FileSystem::*,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::*,
    },
    core::{BOOL, GUID, HRESULT, IUnknown_Vtbl, w},
};

const STALE: &str = "原项目已变化、不可用或受保护，请刷新搜索结果";
const DESTINATION: &str = "请选择可访问的目标文件夹";
const FAILED: &str = "文件操作未完成，请检查目标文件夹、权限和可用空间";
const CANCELLED: HRESULT = 0x800704C7u32 as _; // HRESULT_FROM_WIN32(ERROR_CANCELLED)
type Result<T> = std::result::Result<T, &'static str>;
type Raw = *mut c_void;

// windows-sys omits the COM interfaces. Only declare the vtable prefixes
// needed from shobjidl.h, using pointer-sized slots for intervening methods.
#[repr(C)]
struct Picker {
    base: IUnknown_Vtbl,
    show: unsafe extern "system" fn(Raw, HWND) -> HRESULT,
    through_unadvise: [Raw; 5],
    set_options: unsafe extern "system" fn(Raw, FILEOPENDIALOGOPTIONS) -> HRESULT,
    get_options: unsafe extern "system" fn(Raw, *mut FILEOPENDIALOGOPTIONS) -> HRESULT,
    through_get_file_name: [Raw; 6],
    title: unsafe extern "system" fn(Raw, *const u16) -> HRESULT,
    ok_text: unsafe extern "system" fn(Raw, *const u16) -> HRESULT,
    set_file_name_label: Raw,
    result: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT,
}
#[repr(C)]
struct Item {
    base: IUnknown_Vtbl,
    through_get_parent: [Raw; 2],
    name: unsafe extern "system" fn(Raw, SIGDN, *mut *mut u16) -> HRESULT,
}
type Enqueue = unsafe extern "system" fn(Raw, Raw, Raw, *const u16, Raw) -> HRESULT;
#[repr(C)]
struct Operation {
    base: IUnknown_Vtbl,
    through_unadvise: [Raw; 2],
    flags: unsafe extern "system" fn(Raw, FILEOPERATION_FLAGS) -> HRESULT,
    through_rename_items: [Raw; 8],
    move_item: Enqueue,
    move_items: Raw,
    copy_item: Enqueue,
    through_new_item: [Raw; 4],
    perform: unsafe extern "system" fn(Raw) -> HRESULT,
    aborted: unsafe extern "system" fn(Raw, *mut BOOL) -> HRESULT,
}

struct Sta;
impl Sta {
    fn init() -> Result<Self> {
        let flags = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
        if unsafe { CoInitializeEx(null(), flags) } < 0 {
            return Err(FAILED);
        }
        Ok(Self)
    }
}
impl Drop for Sta {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

struct Com<T>(*mut *const T);
impl<T> Com<T> {
    // SAFETY: call must return one owned reference to the matching interface.
    unsafe fn get(call: impl FnOnce(*mut Raw) -> HRESULT) -> Option<Self> {
        let mut p = null_mut();
        if call(&mut p) < 0 || p.is_null() {
            return None;
        }
        Some(Self(p.cast()))
    }
    fn raw(&self) -> Raw {
        self.0.cast()
    }
    fn methods(&self) -> &T {
        unsafe { &**self.0 }
    }
}
impl<T> Drop for Com<T> {
    fn drop(&mut self) {
        // All interfaces start with IUnknown.
        unsafe {
            ((**self.0.cast::<*const IUnknown_Vtbl>()).Release)(self.raw());
        }
    }
}

fn choose(source: &Path, moving: bool) -> Result<Option<PathBuf>> {
    const IID: GUID = GUID::from_u128(0xd57c7288_d4ad_4768_be02_9d969532d960);
    let name = source.file_name().ok_or(STALE)?.to_string_lossy();
    let action = if moving { "移动" } else { "复制" };
    let title: Vec<u16> = format!("将“{name}”{action}到…\0").encode_utf16().collect();
    let ok = if moving {
        w!("移动到这里")
    } else {
        w!("复制到这里")
    };
    // SAFETY: IID_IFileOpenDialog returns the IFileDialog prefix, GetResult
    // returns IShellItem and GetDisplayName returns a CoTaskMem string.
    unsafe {
        let dlg = Com::<Picker>::get(|out| {
            CoCreateInstance(&FileOpenDialog, null_mut(), CLSCTX_INPROC_SERVER, &IID, out)
        })
        .ok_or(DESTINATION)?;
        let (p, v) = (dlg.raw(), dlg.methods());
        let mut flags = 0;
        if (v.get_options)(p, &mut flags) < 0
            || (v.set_options)(
                p,
                flags
                    | FOS_PICKFOLDERS
                    | FOS_FORCEFILESYSTEM
                    | FOS_PATHMUSTEXIST
                    | FOS_NOCHANGEDIR
                    | FOS_DONTADDTORECENT,
            ) < 0
            || (v.title)(p, title.as_ptr()) < 0
        {
            return Err(DESTINATION);
        }
        // Some Shell implementations only support the default OK label.
        (v.ok_text)(p, ok);
        match (v.show)(p, null_mut()) {
            CANCELLED => return Ok(None),
            hr if hr < 0 => return Err(DESTINATION),
            _ => {}
        }
        let dir = Com::<Item>::get(|out| (v.result)(p, out)).ok_or(DESTINATION)?;
        let mut raw = null_mut();
        let hr = (dir.methods().name)(dir.raw(), SIGDN_FILESYSPATH, &mut raw);
        if raw.is_null() {
            return Err(DESTINATION);
        }
        let mut len = 0;
        while len < 32_768 && *raw.add(len) != 0 {
            len += 1;
        }
        let path = (hr >= 0 && (1..32_768).contains(&len))
            .then(|| OsString::from_wide(std::slice::from_raw_parts(raw, len)));
        CoTaskMemFree(raw.cast());
        path.map(PathBuf::from).map(Some).ok_or(DESTINATION)
    }
}

fn shell_item(path: &Path) -> Result<Com<Item>> {
    const IID: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        Com::get(|out| SHCreateItemFromParsingName(name.as_ptr(), null_mut(), &IID, out))
            .ok_or(FAILED)
    }
}

// Some Shell implementations expose IFileOperation without CopyItem. Use
// the compatibility API only when the request was never queued, before any
// transfer could have occurred. It needs double-NUL lists and short paths.
fn legacy(source: &Path, dest: &Path, moving: bool, flags: u32) -> Result<bool> {
    let target = dest.join(source.file_name().ok_or(STALE)?);
    if [source, target.as_path()]
        .iter()
        .any(|p| p.as_os_str().encode_wide().count() >= MAX_PATH as usize)
    {
        return Err("此系统无法处理该长度的路径");
    }
    let list = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain([0, 0])
            .collect::<Vec<_>>()
    };
    let (from, to) = (list(source), list(dest));
    let mut op = SHFILEOPSTRUCTW {
        pFrom: from.as_ptr(),
        pTo: to.as_ptr(),
        wFunc: if moving { FO_MOVE } else { FO_COPY },
        fFlags: flags as u16,
        ..Default::default()
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    if op.fAnyOperationsAborted != 0 {
        return Ok(false);
    }
    (code == 0).then_some(true).ok_or(FAILED)
}

fn perform(source: &Path, dest: &Path, moving: bool) -> Result<bool> {
    const IID: GUID = GUID::from_u128(0x947aab5f_0a5c_4c13_b4d6_4bf7836fc9f8);
    let src = shell_item(source)?;
    let dst = shell_item(dest)?;
    // Never use FOF_NOCONFIRMATION. Retain standard progress, cancel, and
    // conflict prompts. Do not include the sibling *_files of an HTML result.
    let flags =
        FOF_ALLOWUNDO | FOFX_ADDUNDORECORD | FOF_NO_CONNECTED_ELEMENTS | FOF_NORECURSEREPARSE;
    // SAFETY: the IFileOperation object and both IShellItems live in this STA
    // through PerformOperations, including any interactive Shell dialogs.
    unsafe {
        let op = Com::<Operation>::get(|out| {
            CoCreateInstance(&FileOperation, null_mut(), CLSCTX_INPROC_SERVER, &IID, out)
        })
        .ok_or(FAILED)?;
        let (p, v) = (op.raw(), op.methods());
        let enqueue = if moving { v.move_item } else { v.copy_item };
        if (v.flags)(p, flags) < 0 {
            return Err(FAILED);
        }
        match enqueue(p, src.raw(), dst.raw(), null(), null_mut()) {
            E_NOTIMPL => return legacy(source, dest, moving, flags),
            hr if hr < 0 => return Err(FAILED),
            _ => {}
        }
        let hr = (v.perform)(p);
        let mut aborted = 0;
        let checked = (v.aborted)(p, &mut aborted);
        match hr {
            CANCELLED
            | COPYENGINE_E_USER_CANCELLED
            | COPYENGINE_E_CANCELLED
            | COPYENGINE_S_USER_IGNORED => Ok(false),
            _ if hr < 0 || checked < 0 => Err(FAILED),
            _ => Ok(aborted == 0),
        }
    }
}

fn device_alias(name: &str) -> bool {
    // Windows recognizes reserved devices even with a file extension.
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "NUL" | "CON" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| {
            let mut chars = n.chars();
            matches!(chars.next(), Some('1'..='9' | '¹' | '²' | '³')) && chars.next().is_none()
        })
}

// A source is one ordinary drive-qualified search result. Reject roots,
// relative paths, shell namespaces, wildcard patterns and alternate streams.
fn source_path(path: &Path) -> bool {
    let Some(s) = path.to_str() else { return false };
    s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.as_bytes().get(1..3) == Some(b":\\")
        && s[3..].split('\\').all(|name| {
            !name.is_empty()
                && !device_alias(name)
                && !name.ends_with([' ', '.'])
                && !name.contains(['<', '>', '"', ':', '/', '?', '*', '|'])
                && !name.chars().any(char::is_control)
        })
}

#[derive(PartialEq, Eq)]
struct Id(u32, u32, u32);
fn identify(path: &Path, folder: bool) -> Result<(File, Id)> {
    let handle = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| STALE)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut info) } == 0
        || (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) != folder
        || info.dwFileAttributes
            & (FILE_ATTRIBUTE_REPARSE_POINT
                | FILE_ATTRIBUTE_SYSTEM
                | FILE_ATTRIBUTE_DEVICE
                | FILE_ATTRIBUTE_OFFLINE)
            != 0
    {
        return Err(STALE);
    }
    Ok((
        handle,
        Id(
            info.dwVolumeSerialNumber,
            info.nFileIndexHigh,
            info.nFileIndexLow,
        ),
    ))
}

fn check_destination(source: &Path, dest: &Path, folder: bool) -> Result<()> {
    if !dest.is_absolute() || !dest.is_dir() {
        return Err(DESTINATION);
    }
    // Compare components after resolving mount points and junctions. A raw
    // prefix comparison would incorrectly reject "report" -> "reports".
    let canonical = |p: &Path| {
        p.canonicalize()
            .map(|v| PathBuf::from(v.to_string_lossy().to_lowercase()))
    };
    let src = canonical(source).map_err(|_| STALE)?;
    let dst = canonical(dest).map_err(|_| DESTINATION)?;
    if src.parent() == Some(dst.as_path()) {
        return Err("请选择另一个文件夹");
    }
    if folder && dst.starts_with(&src) {
        return Err("不能将文件夹复制或移动到自身或子文件夹");
    }
    Ok(())
}

pub fn transfer(source: &Path, is_folder: bool, move_item: bool) -> Result<Option<PathBuf>> {
    if !source_path(source) {
        return Err(STALE);
    }
    let _sta = Sta::init()?;
    // Keep a reference to the original file while the user browses. The path
    // may have been moved, deleted, or replaced while the picker was open.
    let (original, id) = identify(source, is_folder)?;
    let Some(dest) = choose(source, move_item)? else {
        return Ok(None);
    };
    check_destination(source, &dest, is_folder)?;
    if identify(source, is_folder)?.1 != id {
        return Err(STALE);
    }
    drop(original);
    Ok(perform(source, &dest, move_item)?.then_some(dest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reject_patterns_roots_and_namespace_paths() {
        for value in [
            r"C:\",
            r"\\server\share\file",
            r"\\?\C:\folder\file",
            r"\\.\NUL",
            r"C:\..\file",
            r"relative",
            r"C:\test\Nul.txt",
            r"C:\COM1.log",
            r"C:\lPt².pdf",
            r"C:part",
            r"C:\a\b:alternate",
            r"C:\*.txt",
            "C:\\a\0b",
            r"C:\folder.",
        ] {
            assert!(!source_path(Path::new(value)), "{value:?}");
        }
        assert!(source_path(Path::new(r"C:\文档\项目 (2) & foo.xlsx")));
    }

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let id = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root =
                std::env::temp_dir().join(format!("altpane-fileop-{}-{id}", std::process::id()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn stale_source_and_recursive_target_are_rejected() {
        let dir = Scratch::new();
        let src = dir.0.join("item");
        let dest = dir.0.join("items");
        let child = src.join("child");
        fs::create_dir_all(&child).unwrap();
        fs::create_dir(&dest).unwrap();
        assert!(check_destination(&src, &src, true).is_err());
        assert!(check_destination(&src, &dir.0, true).is_err());
        assert!(check_destination(&src, &child, true).is_err());
        assert!(check_destination(&src, &dest, true).is_ok());
        assert!(identify(&src, false).is_err());
        let file = src.join("item.txt");
        fs::write(&file, b"original").unwrap();
        let (_original, id) = identify(&file, false).unwrap();
        fs::rename(&file, src.join("renamed.txt")).unwrap();
        assert!(identify(&file, false).is_err());
        fs::write(&file, b"replacement").unwrap();
        assert!(identify(&file, false).unwrap().1 != id);
    }

    #[test]
    #[ignore = "runs a real Shell transfer in a temporary directory on an isolated desktop"]
    fn shell_copies_then_moves_files_and_folders() {
        let _sta = Sta::init().unwrap();
        let dir = Scratch::new();
        let source = dir.0.join("项目 (demo) & test.txt");
        let dest = dir.0.join("复制");
        let target = dir.0.join("移动");
        fs::create_dir(&dest).unwrap();
        fs::create_dir(&target).unwrap();
        fs::write(&source, b"content").unwrap();
        assert!(perform(&source, &dest, false).unwrap());
        let copy = dest.join(source.file_name().unwrap());
        assert_eq!(fs::read(&copy).unwrap(), b"content");
        assert_eq!(fs::read(&source).unwrap(), b"content");
        assert!(perform(&copy, &target, true).unwrap());
        assert!(!copy.exists());
        assert_eq!(
            fs::read(target.join(source.file_name().unwrap())).unwrap(),
            b"content"
        );
        let folder = dir.0.join("project");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("child.txt"), b"nested").unwrap();
        assert!(perform(&folder, &dest, false).unwrap());
        assert!(perform(&dest.join("project"), &target, true).unwrap());
        assert_eq!(
            fs::read(target.join("project/child.txt")).unwrap(),
            b"nested"
        );
        assert!(folder.join("child.txt").is_file());
        assert!(!dest.join("project").exists());
    }
}
