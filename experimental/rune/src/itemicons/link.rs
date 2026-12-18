//! Read MS-SHLLINK metadata without resolving the shortcut or contacting its target.
//! The caller validates every candidate after environment expansion.

use crate::catalog::shell::{STORE_PREFIX, valid_app_id};
use std::path::Path;
use windows_sys::Win32::Globalization::{CP_ACP, MB_ERR_INVALID_CHARS, MultiByteToWideChar};

fn dword(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*data.get(offset..)?.first_chunk()?))
}

fn decode(data: &[u8], wide: bool, terminated: bool) -> Option<String> {
    let width = if wide { 2 } else { 1 };
    let bytes = if terminated {
        let count = data
            .chunks_exact(width)
            .position(|c| c.iter().all(|&b| b == 0))?;
        &data[..count * width]
    } else {
        data
    };
    if wide {
        let units: Vec<_> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect();
        return String::from_utf16(&units).ok();
    }
    if bytes.is_empty() {
        return Some(String::new());
    }
    let len = i32::try_from(bytes.len()).ok()?;
    let mut units = vec![0; bytes.len()];
    let n = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            len,
            units.as_mut_ptr(),
            len,
        )
    };
    if n <= 0 {
        return None;
    }
    String::from_utf16(&units[..n as usize]).ok()
}

fn local_target(info: &[u8]) -> Option<String> {
    let header = dword(info, 4)? as usize;
    if header < 0x1c || header > info.len() || dword(info, 8)? & 1 == 0 {
        return None;
    }
    let field = |ansi, wide| {
        let offset = |pos| {
            dword(info, pos)
                .map(|n| n as usize)
                .filter(|&n| n >= header)
        };
        if header >= 0x24
            && let Some(pos) = offset(wide)
        {
            return decode(info.get(pos..)?, true, true);
        }
        decode(info.get(offset(ansi)?..)?, false, true)
    };
    let mut base = field(16, 28)?;
    if let Some(suffix) = field(24, 32).filter(|s| !s.is_empty()) {
        if !base.ends_with('\\') {
            base.push('\\');
        }
        base.push_str(suffix.trim_start_matches('\\'));
    }
    Some(base)
}

// A Store shortcut may hold only a PIDL. Read PKEY_AppUserModel_ID from its
// serialized property storage (MS-PROPSTORE). Never bind a shortcut's PIDL.
const APP_STORAGE: &[u8] = b"1SPS\x55\x28\x4c\x9f\x79\x9f\x39\x4b\xa8\xd0\xe1\xd4\x2d\xe1\xd5\xf3";

fn package(data: &[u8]) -> Option<String> {
    let start = data
        .windows(APP_STORAGE.len())
        .position(|w| w == APP_STORAGE)?
        .checked_sub(4)?;
    let size = dword(data, start)? as usize;
    let mut properties = data.get(start..)?.get(24..size)?;
    while let Some(len) = dword(properties, 0).filter(|&len| len >= 13) {
        let (entry, tail) = properties.split_at_checked(len as usize)?;
        properties = tail;
        // PID 5, reserved byte, VT_LPWSTR with two padding bytes.
        if dword(entry, 4)? == 5 && dword(entry, 9)? == 31 {
            let count = dword(entry, 13)? as usize;
            if !(2..=257).contains(&count) {
                return None;
            }
            let id = decode(entry.get(17..17 + count * 2)?, true, true)?;
            return valid_app_id(&id).then(|| format!("{STORE_PREFIX}{id}"));
        }
    }
    None
}

// Squirrel launchers name the app in --processStart, with the actual
// installation directory as the working directory. Accept one basename
// only. Never run the updater or interpret arbitrary arguments as paths.
fn launcher_icon(target: &str, work: Option<&str>, args: &str) -> Option<String> {
    let exe = Path::new(target).file_name()?;
    let args = args.trim();
    if exe.eq_ignore_ascii_case("explorer.exe") {
        let id = args.trim_matches('"').strip_prefix(STORE_PREFIX)?;
        return valid_app_id(id).then(|| format!("{STORE_PREFIX}{id}"));
    }
    if !exe.eq_ignore_ascii_case("update.exe") {
        return None;
    }
    let name = args
        .strip_prefix("--processStart ")?
        .trim()
        .trim_matches('"');
    let file = Path::new(name);
    let dir = Path::new(work?);
    if !dir.is_absolute()
        || file.file_name()? != name
        || !file.extension()?.eq_ignore_ascii_case("exe")
    {
        return None;
    }
    dir.join(file).to_str().map(str::to_owned)
}

fn parse(data: &[u8]) -> Option<Vec<(String, i32)>> {
    const CLSID: [u8; 16] = [1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70];
    if dword(data, 0)? != 0x4c || data.get(4..20)? != CLSID {
        return None;
    }
    let flags = dword(data, 0x14)?;
    let index = dword(data, 0x38)? as i32;
    let mut rest = data.get(0x4c..)?;
    let count = |d: &[u8]| Some(u16::from_le_bytes(*d.first_chunk()?) as usize);
    let mut store = None;
    if flags & 1 != 0 {
        let len = count(rest)?;
        store = package(rest.get(2..2 + len)?);
        rest = rest.get(2 + len..)?;
    }
    let mut target = None;
    if flags & 2 != 0 {
        let (info, next) = rest.split_at_checked(dword(rest, 0)? as usize)?;
        target = local_target(info);
        rest = next;
    }

    // Counted StringData fields in wire order. Never treat arguments as paths.
    let wide = flags & 0x80 != 0;
    let (mut relative, mut icon) = (None, None);
    let (mut work, mut args) = (None, None);
    for bit in [4, 8, 16, 32, 64] {
        if flags & bit != 0 {
            let length = count(rest)? * if wide { 2 } else { 1 };
            let (field, next) = rest.get(2..)?.split_at_checked(length)?;
            match bit {
                8 => relative = decode(field, wide, false),
                16 => work = decode(field, wide, false),
                32 => args = decode(field, wide, false),
                64 => icon = decode(field, wide, false),
                _ => {}
            }
            rest = next;
        }
    }
    let (mut env_target, mut env_icon) = (None, None);
    while let Some(size) = dword(rest, 0).filter(|&size| size >= 8) {
        let (block, next) = rest.split_at_checked(size as usize)?;
        rest = next;
        if dword(block, 4)? == 0xa0000009 && store.is_none() {
            store = package(&block[8..]);
        }
        if size != 0x314 {
            continue;
        }
        let name = || {
            decode(&block[268..], true, true)
                .filter(|p| !p.is_empty())
                .or_else(|| decode(&block[8..268], false, true))
        };
        match dword(block, 4)? {
            0xa0000001 => env_target = name(),
            0xa0000007 => env_icon = name(),
            _ => {}
        }
    }
    let app = target
        .as_deref()
        .or(env_target.as_deref())
        .or(relative.as_deref())
        .and_then(|t| launcher_icon(t, work.as_deref(), args.as_deref()?));
    let mut choices = Vec::new();
    for (path, n) in [
        (env_icon, index),
        (icon, index),
        (store, 0),
        (app, 0),
        (target, 0),
        (env_target, 0),
        (relative, 0),
    ] {
        if let Some(p) = path.filter(|s| !s.is_empty() && !s.contains('\0')) {
            choices.push((p, n));
        }
    }
    Some(choices)
}

pub(super) fn resources(data: &[u8]) -> Vec<(String, i32)> {
    parse(data).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(flags: u8) -> Vec<u8> {
        let mut data = vec![0; 0x4c];
        data[0] = 0x4c;
        data[4..20].copy_from_slice(&[1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70]);
        data[20] = flags;
        data[56..60].copy_from_slice(&(-42i32).to_le_bytes());
        data
    }

    #[test]
    fn reads_only_validated_package_ids_from_shortcut_metadata() {
        let id = "OpenAI.ChatGPT-Desktop_2p2nqsd0c76g0!ChatGPT";
        let mut values = vec![0; 4];
        values.extend_from_slice(APP_STORAGE);
        let mut prop = vec![0; 17];
        prop[4] = 5;
        prop[9] = 31;
        prop[13] = (id.len() + 1) as u8;
        prop.extend(id.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        prop[0] = prop.len() as u8;
        values.extend(prop);
        values[0] = values.len() as u8;
        let mut data = header(1);
        data.extend((values.len() as u16).to_le_bytes());
        data.extend(values);
        assert_eq!(resources(&data), [(format!("{STORE_PREFIX}{id}"), 0)]);
        for end in 0..data.len() {
            assert!(resources(&data[..end]).is_empty());
        }
        assert!(
            launcher_icon(
                r"C:\Windows\explorer.exe",
                None,
                r"shell:AppsFolder\Vendor_Id!App --arg"
            )
            .is_none()
        );
    }

    #[test]
    fn updater_only_allows_an_executable_basename_in_its_working_directory() {
        let extract =
            |s: &str| launcher_icon(r"C:\Feishu\Update.exe", Some(r"C:\Feishu\app-1.2"), s);
        assert_eq!(
            extract(r#"--processStart "Feishu.exe""#).unwrap(),
            r"C:\Feishu\app-1.2\Feishu.exe"
        );
        for name in [
            r"..\evil.exe",
            r"C:\tools.exe",
            r"\\host\a.exe",
            "app.exe --arg",
            "app.cmd",
        ] {
            assert!(extract(&format!("--processStart {name}")).is_none());
        }
    }

    #[test]
    fn custom_icon_precedes_target_and_ignores_arguments() {
        let mut data = header(0b1110_0010);
        let mut info = vec![0; 28];
        info[4] = 28;
        info[8] = 1;
        info[16] = 28;
        info.extend(b"C:\\Bin\0");
        info[24] = info.len() as u8;
        info.extend(b"app.exe\0");
        info[0] = info.len() as u8;
        data.extend(info);
        for s in [r"C:\ignored.exe", r"C:\图标.dll"] {
            data.extend((s.encode_utf16().count() as u16).to_le_bytes());
            data.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
        }
        assert_eq!(
            resources(&data),
            [(r"C:\图标.dll".into(), -42), (r"C:\Bin\app.exe".into(), 0)]
        );
        for end in 0..data.len() {
            assert!(resources(&data[..end]).is_empty());
        }
    }

    #[test]
    fn environment_icon_block_preserves_variables() {
        let mut data = header(0);
        let mut block = vec![0; 0x314];
        block[..4].copy_from_slice(&0x314u32.to_le_bytes());
        block[4..8].copy_from_slice(&0xa0000007u32.to_le_bytes());
        let name = r"%SystemRoot%\app.ico";
        block[8..8 + name.len()].copy_from_slice(name.as_bytes());
        data.extend(block);
        assert_eq!(resources(&data), [(name.into(), -42)]);
    }
}
