//! Classic Bluetooth only. All driver calls, including the read-only SetupAPI
//! walk, run in a short-lived helper. Lookup and control use the address, never
//! a display name, and every operation rechecks the device is still paired.
use super::Device;
use std::{
    mem::{offset_of, size_of},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::{
    Win32::{
        Devices::{
            Bluetooth::{
                BLUETOOTH_DEVICE_INFO as Info, BLUETOOTH_DEVICE_SEARCH_PARAMS as Search,
                BLUETOOTH_FIND_RADIO_PARAMS as RadioSearch, BLUETOOTH_SERVICE_ENABLE,
            },
            DeviceAndDriverInstallation::*,
            Properties::{
                DEVPKEY_Device_ContainerId, DEVPROP_TYPE_BYTE, DEVPROP_TYPE_GUID,
                DEVPROP_TYPE_UINT32,
            },
        },
        Foundation::{
            DEVPROPKEY, ERROR_NO_MORE_ITEMS, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE,
            INVALID_HANDLE_VALUE,
        },
        Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            IO::DeviceIoControl,
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        },
        UI::{
            Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{GUID, w},
};

const MASK: u64 = 0xffff_ffff_ffff;
const UNAVAILABLE: &str = "未检测到可用的蓝牙适配器，请检查蓝牙是否已开启";
const READ_ERROR: &str = "无法读取已配对设备，请检查蓝牙服务";

// BluetoothApis.dll is optional on some Windows installations. Do not make
// it a load-time dependency of the switcher itself. Resolve only exports from
// System32, with their bluetoothapis.h signatures, once per helper process.
macro_rules! bluetooth_api {
    ($($field:ident: $name:literal ($($arg:ty),*) -> $result:ty,)*) => {
        struct Api {
            $($field: unsafe extern "system" fn($($arg),*) -> $result,)*
        }

        fn api() -> Option<&'static Api> {
            static API: OnceLock<Option<Api>> = OnceLock::new();
            API.get_or_init(|| unsafe {
                let module = LoadLibraryExW(
                    w!("BluetoothApis.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32,
                );
                if module.is_null() {
                    return None;
                }
                // SAFETY: all signatures below match BluetoothApis.h. Retain
                // the library reference for the entire lifetime of API.
                Some(Api {
                    $($field: std::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        unsafe extern "system" fn($($arg),*) -> $result
                    >(GetProcAddress(module, $name.as_ptr().cast())?),)*
                })
            }).as_ref()
        }
    }
}

bluetooth_api! {
    first_radio: c"BluetoothFindFirstRadio"(*const RadioSearch, *mut HANDLE) -> HANDLE,
    next_radio: c"BluetoothFindNextRadio"(HANDLE, *mut HANDLE) -> i32,
    end_radio: c"BluetoothFindRadioClose"(HANDLE) -> i32,
    first_device: c"BluetoothFindFirstDevice"(*const Search, *mut Info) -> HANDLE,
    next_device: c"BluetoothFindNextDevice"(HANDLE, *mut Info) -> i32,
    end_device: c"BluetoothFindDeviceClose"(HANDLE) -> i32,
    services: c"BluetoothEnumerateInstalledServices"(HANDLE, *const Info, *mut u32, *mut GUID) -> u32,
    set_service: c"BluetoothSetServiceState"(HANDLE, *const Info, *const GUID, u32) -> u32,
}

struct SearchHandle(HANDLE, unsafe extern "system" fn(HANDLE) -> i32);
impl Drop for SearchHandle {
    fn drop(&mut self) {
        unsafe { (self.1)(self.0) };
    }
}

fn radios(api: &Api) -> Vec<OwnedHandle> {
    let params = RadioSearch {
        dwSize: size_of::<RadioSearch>() as u32,
    };
    let mut radio = null_mut();
    let mut result = vec![];
    unsafe {
        let handle = (api.first_radio)(&params, &mut radio);
        if handle.is_null() {
            return result;
        }
        let find = SearchHandle(handle, api.end_radio);
        loop {
            if !radio.is_null() && radio != INVALID_HANDLE_VALUE {
                // Radio handles are closed with CloseHandle, distinct from find.
                result.push(OwnedHandle::from_raw_handle(radio));
            }
            if (api.next_radio)(find.0, &mut radio) == 0 {
                break;
            }
        }
    }
    result
}

fn remembered(api: &Api, radio: HANDLE) -> Result<Vec<Info>, &'static str> {
    let search = Search {
        dwSize: size_of::<Search>() as u32,
        fReturnAuthenticated: 1,
        fReturnRemembered: 1,
        fReturnConnected: 1,
        // No inquiry or discovery. Do not wake devices just to draw a list.
        hRadio: radio,
        ..Default::default()
    };
    let empty = Info {
        dwSize: size_of::<Info>() as u32,
        ..Default::default()
    };
    let mut info = empty;
    let mut result = vec![];
    unsafe {
        let handle = (api.first_device)(&search, &mut info);
        if handle.is_null() {
            return match GetLastError() {
                ERROR_NO_MORE_ITEMS | 0 => Ok(result),
                _ => Err(READ_ERROR),
            };
        }
        let find = SearchHandle(handle, api.end_device);
        loop {
            if info.fRemembered != 0 && address(&info) != 0 {
                result.push(info);
            }
            info = empty;
            if (api.next_device)(find.0, &mut info) == 0 {
                break;
            }
        }
    }
    Ok(result)
}

fn address(info: &Info) -> u64 {
    // The low 48 bits of the address union are the device BD_ADDR.
    unsafe { info.Address.Anonymous.ullLong & MASK }
}

fn wide_name(value: &[u16]) -> String {
    let length = value.iter().position(|&w| w == 0).unwrap_or(value.len());
    String::from_utf16_lossy(&value[..length])
}

fn device(info: &Info) -> Device {
    let id = address(info);
    let name = wide_name(&info.szName).replace(char::is_control, " ");
    let name = name.trim();
    Device {
        id,
        name: if name.is_empty() {
            format!("蓝牙设备 {:04X}", id & 0xffff)
        } else {
            name.to_owned()
        },
        class: info.ulClassofDevice,
        connected: info.fConnected != 0,
        battery: None,
    }
}

fn unique_devices(records: Vec<Info>) -> Vec<Device> {
    let mut devices = std::collections::BTreeMap::new();
    for info in records {
        let entry = devices
            .entry(address(&info))
            .or_insert_with(|| device(&info));
        entry.connected |= info.fConnected != 0;
    }
    devices.into_values().collect()
}

pub(super) fn list(with_battery: bool) -> Result<Vec<Device>, &'static str> {
    let api = api().ok_or(UNAVAILABLE)?;
    if radios(api).is_empty() {
        return Err(UNAVAILABLE);
    }
    let mut devices = unique_devices(remembered(api, null_mut())?);
    if with_battery && !devices.is_empty() {
        let tree = nodes(true);
        for d in &mut devices {
            d.battery = battery(&tree, d.id);
        }
    }
    Ok(devices)
}

pub(super) fn refresh(id: u64) -> Option<bool> {
    let records = remembered(api()?, null_mut()).ok()?;
    records
        .iter()
        .filter(|info| address(info) == id)
        .map(|info| info.fConnected != 0)
        .max()
}

// Match the selected device against each local radio's own pairing table.
fn with_radio(
    id: u64,
    connect: bool,
    mut request: impl FnMut(&Api, HANDLE, &Info) -> bool,
) -> bool {
    let Some(api) = api() else {
        return false;
    };
    for radio in radios(api) {
        let handle = radio.as_raw_handle();
        let Ok(devices) = remembered(api, handle) else {
            continue;
        };
        if let Some(info) = devices
            .iter()
            .find(|d| address(d) == id && (d.fConnected != 0) != connect)
            && request(api, handle, info)
        {
            return true;
        }
    }
    false
}

// Only enable the relevant standard device profiles. Do not remove pairings,
// disable profiles or enable unrelated services (file transfer, PAN, etc.).
const AUDIO_SERVICES: &[u32] = &[0x110b, 0x111e, 0x1108];
const HID_SERVICES: &[u32] = &[0x1124];
fn profile(id: u32) -> GUID {
    GUID {
        data1: id,
        ..GUID::from_u128(0x00000000_0000_1000_8000_00805f9b34fb)
    }
}
fn supported_profiles(audio: bool, installed: &[GUID]) -> impl Iterator<Item = GUID> + '_ {
    let wanted = if audio { AUDIO_SERVICES } else { HID_SERVICES };
    wanted.iter().copied().map(profile).filter(|guid| {
        installed.is_empty()
            || installed.iter().any(|s| {
                s.data1 == guid.data1
                    && s.data2 == guid.data2
                    && s.data3 == guid.data3
                    && s.data4 == guid.data4
            })
    })
}

pub(super) fn enable(id: u64) -> bool {
    with_radio(id, true, |api, radio, info| {
        let mut services = [GUID::default(); 64];
        let mut count = services.len() as u32;
        let status = unsafe { (api.services)(radio, info, &mut count, services.as_mut_ptr()) };
        let installed = if status == 0 {
            &services[..(count as usize).min(services.len())]
        } else {
            &[]
        };
        let mut accepted = false;
        for guid in supported_profiles(device(info).is_audio(), installed) {
            accepted |=
                unsafe { (api.set_service)(radio, info, &guid, BLUETOOTH_SERVICE_ENABLE) == 0 };
        }
        accepted
    })
}

const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x0041000c;
const IOCTL_KS_PROPERTY: u32 = 0x002f0003;
fn control<T>(handle: HANDLE, code: u32, request: &T) -> bool {
    let mut bytes = 0;
    unsafe {
        DeviceIoControl(
            handle,
            code,
            std::ptr::from_ref(request).cast(),
            size_of::<T>() as u32,
            null_mut(),
            0,
            &mut bytes,
            null_mut(),
        ) != 0
    }
}

pub(super) fn disconnect(id: u64) -> bool {
    with_radio(id, false, |_, handle, _| {
        control(handle, IOCTL_BTH_DISCONNECT_DEVICE, &id)
    })
}

pub(super) fn settings() -> bool {
    unsafe {
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        // Resolve the settings URI before the caller's worker thread exits.
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: w!("open"),
            lpFile: w!("ms-settings:bluetooth"),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        let result = ShellExecuteExW(&mut info);
        if com >= 0 {
            CoUninitialize();
        }
        result != 0
    }
}

// Bluetooth audio and battery nodes often don't carry a device address, but
// Windows places them in the same container as the device's BTHENUM node.
type Container = [u8; 16];
const BATTERY_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};
const AUDIO_CLASS: GUID = GUID::from_u128(0x6994ad04_93ef_11d0_a3cc_00a0c9223196);

struct DeviceSet(HDEVINFO);
impl Drop for DeviceSet {
    fn drop(&mut self) {
        unsafe {
            SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}

impl DeviceSet {
    fn open(class: Option<&GUID>) -> Option<Self> {
        let flags = DIGCF_PRESENT
            | if class.is_some() {
                DIGCF_DEVICEINTERFACE
            } else {
                DIGCF_ALLCLASSES
            };
        let set = unsafe {
            SetupDiGetClassDevsW(
                class.map_or(null(), std::ptr::from_ref),
                null(),
                null_mut(),
                flags,
            )
        };
        (set != -1 && set != 0).then(|| Self(set))
    }

    fn instance(&self, dev: &SP_DEVINFO_DATA) -> String {
        let mut text = [0u16; 512];
        if unsafe {
            SetupDiGetDeviceInstanceIdW(
                self.0,
                dev,
                text.as_mut_ptr(),
                text.len() as u32,
                null_mut(),
            )
        } == 0
        {
            return String::new();
        }
        wide_name(&text).to_ascii_uppercase()
    }

    fn property(&self, dev: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<(u32, u32, [u8; 16])> {
        let (mut kind, mut len) = (0, 0);
        let mut data = [0u8; 16];
        let ok = unsafe {
            SetupDiGetDevicePropertyW(
                self.0,
                dev,
                key,
                &mut kind,
                data.as_mut_ptr(),
                data.len() as u32,
                &mut len,
                0,
            )
        };
        (ok != 0).then_some((kind, len, data))
    }

    fn container(&self, dev: &SP_DEVINFO_DATA) -> Option<Container> {
        let (DEVPROP_TYPE_GUID, 16, id) = self.property(dev, &DEVPKEY_Device_ContainerId)? else {
            return None;
        };
        // All internal nodes of a host can share the root container.
        let root = id[..8] == [0; 8] && id[8..] == [0xff; 8];
        (!root && id != [0; 16] && id != [0xff; 16]).then_some(id)
    }

    fn battery(&self, dev: &SP_DEVINFO_DATA) -> Option<u8> {
        let value = match self.property(dev, &BATTERY_KEY)? {
            (DEVPROP_TYPE_BYTE, 1, bytes) => bytes[0],
            (DEVPROP_TYPE_UINT32, 4, bytes) if bytes[1..4] == [0; 3] => bytes[0],
            _ => return None,
        };
        (value <= 100).then_some(value)
    }
}

fn dev_info() -> SP_DEVINFO_DATA {
    SP_DEVINFO_DATA {
        cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
        ..Default::default()
    }
}
struct Node {
    instance: String,
    container: Option<Container>,
    battery: Option<u8>,
}

fn nodes(with_battery: bool) -> Vec<Node> {
    let mut nodes = Vec::new();
    let Some(set) = DeviceSet::open(None) else {
        return nodes;
    };
    for index in 0.. {
        let mut dev = dev_info();
        if unsafe { SetupDiEnumDeviceInfo(set.0, index, &mut dev) } == 0 {
            break;
        }
        let instance = set.instance(&dev);
        if instance.starts_with("BTH") {
            nodes.push(Node {
                instance,
                container: set.container(&dev),
                battery: if with_battery {
                    set.battery(&dev)
                } else {
                    None
                },
            });
        }
    }
    nodes
}

fn mentions(path: &str, id: u64) -> bool {
    // GUID tails (e.g. the standard Bluetooth service base) are also
    // twelve hexadecimal digits but never identify a remote device.
    path.split(['{', '}'])
        .step_by(2)
        .flat_map(|part| part.split(|c: char| !c.is_ascii_hexdigit()))
        .any(|s| s.len() == 12 && u64::from_str_radix(s, 16) == Ok(id))
}

fn container(nodes: &[Node], id: u64) -> Option<Container> {
    nodes
        .iter()
        .filter(|n| mentions(&n.instance, id))
        .find_map(|n| n.container)
}
fn battery(nodes: &[Node], id: u64) -> Option<u8> {
    let group = container(nodes, id);
    nodes
        .iter()
        .filter(|n| mentions(&n.instance, id) || (group.is_some() && n.container == group))
        .find_map(|n| n.battery)
}

// SP_DEVICE_INTERFACE_DETAIL_DATA_W.cbSize is 8 on x64, but DevicePath
// already starts at byte 4. Use an aligned buffer and keep the original UTF-16.
#[repr(C)]
struct Detail {
    size: u32,
    path: [u16; 16_382],
}
const _: () =
    assert!(offset_of!(Detail, path) == offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath));

#[repr(C)]
struct KsProperty {
    set: GUID,
    id: u32,
    flags: u32,
}

fn one_shot(path: &[u16], connect: bool) -> bool {
    if !path.contains(&0) {
        return false;
    }
    let request = KsProperty {
        // KSPROPSETID_BtAudio: ONESHOT_RECONNECT=0, ONESHOT_DISCONNECT=1.
        set: GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d),
        id: u32::from(!connect),
        flags: 1, // KSPROPERTY_TYPE_GET
    };
    for access in [GENERIC_READ | GENERIC_WRITE, GENERIC_READ, 0] {
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
            let file = unsafe { OwnedHandle::from_raw_handle(handle) };
            return control(file.as_raw_handle(), IOCTL_KS_PROPERTY, &request);
        }
    }
    false
}

pub(super) fn audio(id: u64, connect: bool) -> bool {
    if refresh(id) != Some(!connect) {
        return false;
    }
    let Some(set) = DeviceSet::open(Some(&AUDIO_CLASS)) else {
        return false;
    };
    let group = container(&nodes(false), id);
    let mut accepted = false;
    for index in 0.. {
        let mut interface = SP_DEVICE_INTERFACE_DATA {
            cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };
        if unsafe {
            SetupDiEnumDeviceInterfaces(set.0, null(), &AUDIO_CLASS, index, &mut interface)
        } == 0
        {
            break;
        }
        let mut dev = dev_info();
        let mut detail = Detail {
            size: size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32,
            path: [0; 16_382],
        };
        let ok = unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                set.0,
                &interface,
                std::ptr::from_mut(&mut detail).cast(),
                size_of::<Detail>() as u32,
                null_mut(),
                &mut dev,
            )
        };
        if ok == 0 {
            continue;
        }
        let path = wide_name(&detail.path).to_ascii_uppercase();
        let instance = set.instance(&dev);
        if !path.starts_with(r"\\?\") || (!instance.starts_with("BTH") && !path.contains("BTH")) {
            continue;
        }
        if mentions(&path, id)
            || mentions(&instance, id)
            || (group.is_some() && set.container(&dev) == group)
        {
            accepted |= one_shot(&detail.path, connect);
        }
    }
    accepted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_whole_tokens_outside_service_guids() {
        let id = 0x001122aabbcc;
        let path = r"\\?\bthenum#{0000110b-0000-1000-8000-00805f9b34fb}#8&2c6c7ad&0&001122aabbcc_c00000000";
        assert!(mentions(path, id));
        assert!(mentions(r"BTHENUM\DEV_001122AABBCC\7&12", id));
        assert!(!mentions(path, 0x00805f9b34fb));
        assert!(!mentions(r"BTHENUM\DEV_001122AABBCC0", id));
        assert!(!mentions(r"BTHENUM\DEV_F001122AABBCC", id));
    }

    #[test]
    fn deduplication_is_by_address_and_merges_radio_states() {
        let mut a = Info::default();
        a.Address.Anonymous.ullLong = 0xff00_001122aabbcc;
        let s: Vec<_> = "耳机\nA".encode_utf16().collect();
        a.szName[..s.len()].copy_from_slice(&s);
        let mut second = a;
        second.Address.Anonymous.ullLong = 0x001122aabbcd;
        let mut other_radio = a;
        other_radio.fConnected = 1;
        let items = unique_devices(vec![a, second, other_radio]);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, 0x001122aabbcc);
        assert_eq!(items[0].name, "耳机 A");
        assert_eq!(items[0].name, items[1].name);
        assert!(items[0].connected && !items[1].connected);
    }

    #[test]
    fn battery_can_be_read_from_a_sibling_but_never_an_unrelated_node() {
        let tree = [
            Node {
                instance: "BTHENUM_UNKNOWN".into(),
                container: None,
                battery: Some(99),
            },
            Node {
                instance: "BTHENUM_DEV_001122AABBCC".into(),
                container: Some([1; 16]),
                battery: None,
            },
            Node {
                instance: "BTHHFENUM_AUDIO".into(),
                container: Some([1; 16]),
                battery: Some(31),
            },
        ];
        assert_eq!(battery(&tree, 0x001122aabbcc), Some(31));
        assert_eq!(battery(&tree, 0x001122aabbcd), None);
    }

    #[test]
    fn limit_service_enables_to_the_selected_profile() {
        let mut unrelated = profile(0x111e);
        unrelated.data4[2] ^= 1;
        let available = [profile(0x1124), profile(0x110b), profile(0x1105), unrelated];
        let pick = |audio| {
            supported_profiles(audio, &available)
                .map(|s| s.data1)
                .collect::<Vec<_>>()
        };
        assert_eq!(pick(true), [0x110b]);
        assert_eq!(pick(false), [0x1124]);
        assert_eq!(supported_profiles(true, &[]).count(), 3);
    }
}
