//! Snapshot ShellWindows in a private STA. Use the URL already held by Explorer
//! rather than binding to folders (which can cause network or shell extension IO).

use std::{
    ffi::c_void,
    path::PathBuf,
    ptr::{null, null_mut},
    slice,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, SysFreeString, SysStringLen},
        System::{
            Com::{
                CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
                CoCreateInstance, CoInitializeEx, CoUninitialize,
            },
            Variant::{VARIANT, VT_I4},
        },
        UI::{
            Shell::ShellWindows,
            WindowsAndMessaging::{FindWindowExW, GetClassNameW, IsWindowVisible},
        },
    },
    core::{BSTR, GUID, HRESULT, IUnknown_Vtbl, w},
};

const WINDOWS: GUID = GUID::from_u128(0x85cb6900_4d95_11cf_960c_0080c7f4ee85);
const WEB_BROWSER: GUID = GUID::from_u128(0xd30c1661_cdaf_11d0_8a3e_00c04fc9e26e);
const SERVICE_PROVIDER: GUID = GUID::from_u128(0x6d5140c1_7436_11ce_8034_00aa006009fa);
const TOP_LEVEL_BROWSER: GUID = GUID::from_u128(0x4c96be40_915c_11cf_99d3_00aa004ae837);
const SHELL_BROWSER: GUID = GUID::from_u128(0x000214e2_0000_0000_c000_000000000046);

type Raw = *mut c_void;

// windows-sys exposes IUnknown but not these COM vtables. Prefixes follow
// exdisp.h (IShellWindows, IWebBrowser2), servprov.h and shobjidl.h.
#[repr(C)]
struct Windows {
    base: IUnknown_Vtbl,
    dispatch: [Raw; 4],
    count: unsafe extern "system" fn(Raw, *mut i32) -> HRESULT,
    item: unsafe extern "system" fn(Raw, VARIANT, *mut Raw) -> HRESULT,
}

#[repr(C)]
struct Browser {
    base: IUnknown_Vtbl,
    through_location_name: [Raw; 27],
    location_url: unsafe extern "system" fn(Raw, *mut BSTR) -> HRESULT,
    through_name: [Raw; 6],
    hwnd: unsafe extern "system" fn(Raw, *mut isize) -> HRESULT,
}

#[repr(C)]
struct Services {
    base: IUnknown_Vtbl,
    query_service: unsafe extern "system" fn(Raw, *const GUID, *const GUID, *mut Raw) -> HRESULT,
}

#[repr(C)]
struct ShellBrowser {
    base: IUnknown_Vtbl,
    get_window: unsafe extern "system" fn(Raw, *mut HWND) -> HRESULT,
}

// A successful COM out parameter owns one reference in this apartment.
struct Interface<V>(*mut *const V);

impl<V> Interface<V> {
    /// The caller must request V's exact IID or a derived interface.
    unsafe fn receive(call: impl FnOnce(*mut Raw) -> HRESULT) -> Option<Self> {
        let mut raw = null_mut();
        // A failed call never supplies an owned interface to release.
        if call(&mut raw) < 0 || raw.is_null() {
            return None;
        }
        Some(Self(raw.cast()))
    }
    fn raw(&self) -> Raw {
        self.0.cast()
    }
    fn methods(&self) -> &V {
        // SAFETY: receive guarantees that the vtable has the V prefix.
        unsafe { &**self.0 }
    }
}

impl<V> Drop for Interface<V> {
    fn drop(&mut self) {
        // SAFETY: all COM interfaces start with IUnknown.
        unsafe {
            ((**self.0.cast::<*const IUnknown_Vtbl>()).Release)(self.raw());
        }
    }
}

pub(super) fn enumerate() {
    let flags = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
    if unsafe { CoInitializeEx(null(), flags) } >= 0 {
        snapshot();
        unsafe { CoUninitialize() }
    }
}

fn snapshot() {
    // SAFETY: each interface is requested by its specific IID, Item returns
    // IDispatch (an IUnknown), and the index contains no owned VARIANT fields.
    unsafe {
        let Some(windows) = Interface::<Windows>::receive(|out| {
            CoCreateInstance(
                &ShellWindows,
                null_mut(),
                CLSCTX_LOCAL_SERVER,
                &WINDOWS,
                out,
            )
        }) else {
            return;
        };
        let mut count = 0;
        if (windows.methods().count)(windows.raw(), &mut count) < 0 {
            return;
        }
        for i in 0..count.min(256) {
            let mut index = VARIANT::default();
            index.Anonymous.Anonymous.vt = VT_I4;
            index.Anonymous.Anonymous.Anonymous.lVal = i;
            let Some(item) = Interface::<IUnknown_Vtbl>::receive(|out| {
                (windows.methods().item)(windows.raw(), index, out)
            }) else {
                continue;
            };
            if let Some((hwnd, path)) = location(&item) {
                super::publish(hwnd as isize, &path);
            }
        }
    }
}

fn location(item: &Interface<IUnknown_Vtbl>) -> Option<(HWND, PathBuf)> {
    // SAFETY: the result of get_LocationURL is a caller-owned BSTR. Copy
    // before freeing it, even if the URL is virtual, empty or malformed.
    unsafe {
        let browser = Interface::<Browser>::receive(|out| {
            (item.methods().QueryInterface)(item.raw(), &WEB_BROWSER, out)
        })?;
        let mut value = 0;
        if (browser.methods().hwnd)(browser.raw(), &mut value) < 0 {
            return None;
        }
        let hwnd = value as HWND;
        let mut class = [0; 64];
        let len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        if len <= 0 || IsWindowVisible(hwnd) == 0 {
            return None;
        }
        let class = String::from_utf16_lossy(&class[..len as usize]);
        if !matches!(class.as_str(), "CabinetWClass" | "ExploreWClass") {
            return None;
        }
        let mut data = null();
        if (browser.methods().location_url)(browser.raw(), &mut data) < 0 || data.is_null() {
            return None;
        }
        let text = String::from_utf16(slice::from_raw_parts(data, SysStringLen(data) as usize));
        SysFreeString(data);
        let path = file_url(&text.ok()?)?;
        active_tab(hwnd, item).then_some((hwnd, path))
    }
}

fn active_tab(hwnd: HWND, item: &Interface<IUnknown_Vtbl>) -> bool {
    // A Windows 11 frame can have a separate ShellWindows entry per tab.
    // Compare the tab's IOleWindow to the frontmost visible ShellTabWindowClass.
    // If we cannot identify it, avoid associating a background URL with a frame.
    unsafe {
        let class = w!("ShellTabWindowClass");
        let first = FindWindowExW(hwnd, null_mut(), class, null());
        if first.is_null() || FindWindowExW(hwnd, first, class, null()).is_null() {
            return true;
        }
        let mut front = first;
        while !front.is_null() && IsWindowVisible(front) == 0 {
            front = FindWindowExW(hwnd, front, class, null());
        }
        let Some(services) = Interface::<Services>::receive(|out| {
            (item.methods().QueryInterface)(item.raw(), &SERVICE_PROVIDER, out)
        }) else {
            return false;
        };
        let Some(browser) = Interface::<ShellBrowser>::receive(|out| {
            (services.methods().query_service)(
                services.raw(),
                &TOP_LEVEL_BROWSER,
                &SHELL_BROWSER,
                out,
            )
        }) else {
            return false;
        };
        let mut tab = null_mut();
        (browser.methods().get_window)(browser.raw(), &mut tab) >= 0
            && !front.is_null()
            && tab == front
    }
}

fn file_url(url: &str) -> Option<PathBuf> {
    if !url.get(..7)?.eq_ignore_ascii_case("file://") {
        return None;
    }
    let source = url[7..].strip_prefix('/').unwrap_or(&url[5..]);
    let mut bytes = source.bytes();
    let mut decoded = Vec::with_capacity(source.len());
    while let Some(b) = bytes.next() {
        decoded.push(match b {
            b'/' => b'\\',
            b'%' => {
                let high = char::from(bytes.next()?).to_digit(16)?;
                let low = char::from(bytes.next()?).to_digit(16)?;
                (high * 16 + low) as u8
            }
            _ => b,
        });
    }
    let path = String::from_utf8(decoded).ok()?;
    super::valid_path(&path).then(|| path.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skipped_or_failed_shell_entries_have_no_reference_to_release() {
        for hr in [-1, 0, 1] {
            let item = unsafe { Interface::<IUnknown_Vtbl>::receive(|_| hr) };
            assert!(item.is_none());
        }
    }

    #[test]
    fn parses_local_and_unc_urls_with_utf8_without_treating_plus_as_space() {
        assert_eq!(
            file_url("file:///C:/a+b/%E4%B8%AD%20%2520").unwrap(),
            PathBuf::from(r"C:\a+b\中 %20")
        );
        assert_eq!(
            file_url("FILE://server/share/space%20here").unwrap(),
            PathBuf::from(r"\\server\share\space here")
        );
        for url in [
            "",
            "shell:Home",
            "http://example.com",
            "file:///C:/%00",
            "file:///C:/%X0",
        ] {
            assert_eq!(file_url(url), None);
        }
    }
}
