//! Read only the local LinkInfo of recent directory links. Never execute,
//! resolve or open a link target just to produce suggestions.

use std::{
    cmp::Reverse,
    fs::{self, File},
    io::Read,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Globalization::{CP_ACP, MB_ERR_INVALID_CHARS, MultiByteToWideChar},
    Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, GetDriveTypeW,
    },
    UI::Shell::{CSIDL_FLAG_DONT_VERIFY, CSIDL_RECENT, SHGetFolderPathW},
};

const MAX_LINK: u64 = 256 * 1024;
const SKIP: u32 = FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_OPEN
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

fn fixed_drive(path: &Path) -> bool {
    const DRIVE_FIXED: u32 = 3;
    let Some(s) = path.to_str() else { return false };
    if !super::valid_path(s) || s.starts_with('\\') {
        return false;
    }
    let root = [s.as_bytes()[0] as u16, b':' as u16, b'\\' as u16, 0];
    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED }
}

fn recent_dir() -> Option<PathBuf> {
    let mut buf = [0; 260];
    let id = (CSIDL_RECENT | CSIDL_FLAG_DONT_VERIFY) as i32;
    if unsafe { SHGetFolderPathW(null_mut(), id, null_mut(), 0, buf.as_mut_ptr()) } != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0)?;
    let dir = PathBuf::from(String::from_utf16(&buf[..len]).ok()?);
    if !fixed_drive(&dir) || dir.symlink_metadata().ok()?.file_attributes() & SKIP != 0 {
        return None;
    }
    Some(dir)
}

pub(super) fn enumerate() {
    let Some(dir) = recent_dir() else { return };
    let Ok(files) = fs::read_dir(dir) else { return };
    let mut links = Vec::new();
    for entry in files.take(4096).flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("lnk"))
        {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.file_attributes() & SKIP != 0 || !meta.is_file() || meta.len() > MAX_LINK {
            continue;
        }
        links.push((Reverse(meta.last_write_time()), path));
    }
    links.sort_unstable();
    let mut bytes = Vec::new();
    for (_, link) in links.into_iter().take(32) {
        let Ok(file) = File::open(link) else { continue };
        bytes.clear();
        if file.take(MAX_LINK + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > MAX_LINK
        {
            continue;
        }
        if let Some(path) = directory_link(&bytes).filter(|p| fixed_drive(p)) {
            super::publish(0, &path);
        }
    }
}

fn dword(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*data.get(offset..)?.first_chunk()?))
}

// [MS-SHLLINK] 2.1 ShellLinkHeader and 2.3 LinkInfo. Bound all offsets to
// their own block. Prefer Unicode, falling back to the system ANSI codepage.
fn directory_link(bytes: &[u8]) -> Option<PathBuf> {
    const CLSID: [u8; 16] = [1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70];
    let flags = dword(bytes, 20)?;
    if dword(bytes, 0)? != 0x4c
        || bytes.get(4..20)? != CLSID
        || flags & 2 == 0
        || dword(bytes, 24)? & (SKIP | FILE_ATTRIBUTE_DIRECTORY) != FILE_ATTRIBUTE_DIRECTORY
    {
        return None;
    }
    let mut block = bytes.get(0x4c..)?;
    if flags & 1 != 0 {
        let id_size = u16::from_le_bytes(*block.first_chunk()?);
        block = block.get(2 + id_size as usize..)?;
    }
    let block = block.get(..dword(block, 0)? as usize)?;
    let header = dword(block, 4)? as usize;
    if header < 0x1c || header > block.len() || dword(block, 8)? & 1 == 0 {
        return None;
    }
    let field = |ansi, wide| {
        let unicode = if header >= 0x24 {
            dword(block, wide)?
        } else {
            0
        };
        let offset = if unicode != 0 {
            unicode
        } else {
            dword(block, ansi)?
        } as usize;
        if offset < header {
            return None;
        }
        let data = block.get(offset..)?;
        if unicode != 0 {
            let mut units = Vec::new();
            for pair in data.as_chunks::<2>().0 {
                let u = u16::from_le_bytes(*pair);
                if u == 0 {
                    return String::from_utf16(&units).ok();
                }
                units.push(u);
            }
            return None;
        }
        let n = data.iter().position(|&b| b == 0)?;
        if n == 0 {
            return Some(String::new());
        }
        let mut units = vec![0u16; n];
        let len = unsafe {
            MultiByteToWideChar(
                CP_ACP,
                MB_ERR_INVALID_CHARS,
                data.as_ptr(),
                n as i32,
                units.as_mut_ptr(),
                n as i32,
            )
        };
        if len <= 0 {
            return None;
        }
        String::from_utf16(&units[..len as usize]).ok()
    };
    let mut path = field(16, 28)?;
    let suffix = field(24, 32)?;
    if !suffix.is_empty() {
        if !path.ends_with('\\') {
            path.push('\\');
        }
        path.push_str(suffix.trim_start_matches('\\'));
    }
    (super::valid_path(&path) && !path.starts_with('\\')).then(|| path.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> Vec<u8> {
        let mut bytes = vec![0; 0x4c];
        bytes[0] = 0x4c;
        bytes[4..20].copy_from_slice(&[1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70]);
        bytes[20] = 2;
        bytes[24] = FILE_ATTRIBUTE_DIRECTORY as u8;
        let mut info = vec![0; 0x24];
        info[4] = 0x24;
        info[8] = 1;
        info[28] = 0x24;
        for unit in "D:\\文档\0".encode_utf16() {
            info.extend(unit.to_le_bytes());
        }
        info[32] = info.len() as u8;
        for unit in "照片\0".encode_utf16() {
            info.extend(unit.to_le_bytes());
        }
        info[0] = info.len() as u8;
        bytes.extend(info);
        bytes
    }

    #[test]
    fn reads_unicode_directory_shortcuts_without_accessing_target() {
        let bytes = link();
        assert_eq!(
            directory_link(&bytes).unwrap(),
            PathBuf::from(r"D:\文档\照片")
        );
    }

    #[test]
    fn ignores_files_and_truncated_or_corrupt_shortcuts() {
        let mut bytes = link();
        for end in 0..bytes.len() {
            assert_eq!(directory_link(&bytes[..end]), None);
        }
        bytes[24] = 0;
        assert_eq!(directory_link(&bytes), None);
        bytes[24] = FILE_ATTRIBUTE_DIRECTORY as u8;
        bytes[0x4c + 28] = 250;
        assert_eq!(directory_link(&bytes), None);
    }
}
