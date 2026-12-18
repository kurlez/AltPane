//! Read the icon registered for the exact application ID, including MSIX
//! apps whose executable is only a generic host. Called by the isolated probe.
use crate::catalog::shell::{STORE_PREFIX, valid_app_id};
use crate::icons::native;
use std::{ffi::c_void, ptr::null_mut, sync::OnceLock};
use windows_sys::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::*,
        System::Com::CoTaskMemFree,
        UI::{
            Shell::{
                SHCreateItemFromParsingName, SHFILEINFOW, SHGFI_ICON, SHGFI_PIDL, SHGetFileInfoW,
                SHParseDisplayName, SIID_APPLICATION, SIIGBF, SIIGBF_ICONONLY, SIIGBF_SCALEUP,
            },
            WindowsAndMessaging::DestroyIcon,
        },
    },
    core::{GUID, HRESULT, IUnknown_Vtbl},
};

const EDGE: i32 = 32;
type Raw = *mut c_void;
#[repr(C)]
struct ImageFactory {
    base: IUnknown_Vtbl,
    get_image: unsafe extern "system" fn(Raw, SIZE, SIIGBF, *mut HBITMAP) -> HRESULT,
}

fn factory_image(name: &[u16]) -> Option<Vec<u8>> {
    const IID: GUID = GUID::from_u128(0xbcc18b79_ba16_442f_80c4_8a59c30c463b);
    let mut obj = null_mut();
    let mut bitmap = null_mut();
    let size = SIZE { cx: EDGE, cy: EDGE };
    // SAFETY: IID_IShellItemImageFactory has one method after IUnknown.
    // Only request the icon. Do not ask the shell to generate a thumbnail.
    unsafe {
        if SHCreateItemFromParsingName(name.as_ptr(), null_mut(), &IID, &mut obj) < 0
            || obj.is_null()
        {
            return None;
        }
        let vt = &**obj.cast::<*const ImageFactory>();
        let status = (vt.get_image)(obj, size, SIIGBF_ICONONLY | SIIGBF_SCALEUP, &mut bitmap);
        (vt.base.Release)(obj);
        if bitmap.is_null() {
            return None;
        }
        let result = if status >= 0 {
            read_bitmap(bitmap)
        } else {
            None
        };
        DeleteObject(bitmap);
        result
    }
}

fn read_bitmap(bitmap: HBITMAP) -> Option<Vec<u8>> {
    let mut meta = BITMAP::default();
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: EDGE,
            biHeight: -EDGE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0; (EDGE * EDGE * 4) as usize];
    unsafe {
        // Enforce exact dimensions before handing GDI a fixed-size buffer.
        let n = size_of::<BITMAP>() as i32;
        if GetObjectW(bitmap, n, std::ptr::from_mut(&mut meta).cast()) != n
            || meta.bmWidth != EDGE
            || meta.bmHeight != EDGE
            || meta.bmBitsPixel != 32
        {
            return None;
        }
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            EDGE as u32,
            bgra.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        DeleteDC(dc);
        if lines != EDGE {
            return None;
        }
    }
    straight_rgba(&mut bgra);
    Some(bgra)
}

fn straight_rgba(data: &mut [u8]) {
    // Shell bitmaps generally use premultiplied BGRA. A component greater
    // than alpha indicates the provider already uses straight color.
    let premultiplied = data
        .as_chunks::<4>()
        .0
        .iter()
        .all(|p| p[3] == 0 || p[..3].iter().all(|&v| v <= p[3]));
    for p in data.as_chunks_mut::<4>().0 {
        let a = u16::from(p[3]);
        if a == 0 {
            p.fill(0);
            continue;
        }
        p.swap(0, 2);
        if premultiplied && a < 255 {
            for c in &mut p[..3] {
                *c = ((u16::from(*c) * 255 + a / 2) / a) as u8;
            }
        }
    }
}

fn pidl_image(name: &[u16]) -> Option<Vec<u8>> {
    let mut pidl = null_mut();
    let mut info = SHFILEINFOW::default();
    unsafe {
        if SHParseDisplayName(name.as_ptr(), null_mut(), &mut pidl, 0, null_mut()) < 0
            || pidl.is_null()
        {
            return None;
        }
        // SHGFI_PIDL expects an absolute ITEMIDLIST despite its LPWSTR signature.
        SHGetFileInfoW(
            pidl.cast(),
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_PIDL | SHGFI_ICON,
        );
        CoTaskMemFree(pidl.cast());
        if info.hIcon.is_null() {
            return None;
        }
        let bytes = native::render(info.hIcon);
        DestroyIcon(info.hIcon);
        bytes
    }
}

fn real_icon(bytes: &[u8]) -> bool {
    static DEFAULT: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    native::usable_app_icon(bytes)
        && DEFAULT
            .get_or_init(|| super::stock_icon(SIID_APPLICATION))
            .as_deref()
            != Some(bytes)
}

pub(super) fn icon(id: &str) -> Option<Vec<u8>> {
    if !valid_app_id(id) {
        return None;
    }
    let name: Vec<_> = format!("{STORE_PREFIX}{id}")
        .encode_utf16()
        .chain([0])
        .collect();
    factory_image(&name)
        .filter(|bytes| real_icon(bytes))
        .or_else(|| pidl_image(&name).filter(|bytes| real_icon(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_bitmap_preserves_alpha_and_real_colors() {
        let mut premul = [0, 64, 128, 128, 0, 0, 0, 0, 1, 2, 3, 255];
        straight_rgba(&mut premul);
        assert_eq!(premul, [255, 128, 0, 128, 0, 0, 0, 0, 3, 2, 1, 255]);
        let mut straight = [20, 50, 240, 128, 0, 0, 30, 100];
        straight_rgba(&mut straight);
        assert_eq!(straight, [240, 50, 20, 128, 30, 0, 0, 100]);
    }
}
