//! Read MS-SHLLINK metadata without resolving the shortcut or contacting its target.
//! The caller validates every candidate after environment expansion.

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

fn parse(data: &[u8]) -> Option<Vec<(String, i32)>> {
    const CLSID: [u8; 16] = [1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70];
    if dword(data, 0)? != 0x4c || data.get(4..20)? != CLSID {
        return None;
    }
    let flags = dword(data, 0x14)?;
    let index = dword(data, 0x38)? as i32;
    let mut rest = data.get(0x4c..)?;
    let count = |d: &[u8]| Some(u16::from_le_bytes(*d.first_chunk()?) as usize);
    if flags & 1 != 0 {
        rest = rest.get(2 + count(rest)?..)?;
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
    for bit in [4, 8, 16, 32, 64] {
        if flags & bit != 0 {
            let length = count(rest)? * if wide { 2 } else { 1 };
            let (field, next) = rest.get(2..)?.split_at_checked(length)?;
            match bit {
                8 => relative = decode(field, wide, false),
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
    let mut choices = Vec::new();
    for (path, n) in [
        (env_icon, index),
        (icon, index),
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
