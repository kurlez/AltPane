//! No device names or addresses are passed via the command line, saved or logged.
//! A request encodes an explicit desired state, never "toggle whatever it is now".
#[cfg(windows)]
use super::windows;
use super::{Device, Request};
#[cfg(windows)]
use std::{
    io::{Read, Write},
    sync::atomic::AtomicBool,
    time::Duration,
};

#[cfg(windows)]
const HELPER: &str = "--altpane-bluetooth";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    Audio,
    Enable,
    Disconnect,
}

fn apply(
    device: &Device,
    connected: bool,
    mut invoke: impl FnMut(Method) -> bool,
    mut poll: impl FnMut() -> Option<bool>,
) -> Result<(), &'static str> {
    if device.connected == connected {
        return Ok(());
    }
    let mut accepted = false;
    let fallback = if connected {
        Method::Enable
    } else {
        Method::Disconnect
    };
    for method in [Method::Audio, fallback] {
        if method == Method::Audio && !device.is_audio() {
            continue;
        }
        if !invoke(method) {
            continue;
        }
        accepted = true;
        for _ in 0..12 {
            if poll() == Some(connected) {
                return Ok(());
            }
        }
    }
    if accepted {
        Ok(())
    } else {
        Err("设备未响应，请唤醒设备或使用 Windows 蓝牙设置")
    }
}

#[cfg(windows)]
fn execute(request: Request) -> Result<Vec<Device>, &'static str> {
    if let Request::Set { id, connected } = request {
        let devices = windows::list(false)?;
        let d = devices
            .iter()
            .find(|d| d.id == id)
            .ok_or("未找到此设备，请刷新列表")?;
        let outcome = apply(
            d,
            connected,
            |method| match method {
                Method::Audio => windows::audio(id, connected),
                Method::Enable => windows::enable(id),
                Method::Disconnect => windows::disconnect(id),
            },
            || {
                std::thread::sleep(Duration::from_millis(500));
                windows::refresh(id)
            },
        );
        // Switching audio devices can change other connections too. Check
        // the entire list again, even if a driver rejected the request.
        let updated = windows::list(true)?;
        if !updated
            .iter()
            .any(|d| d.id == id && d.connected == connected)
        {
            outcome?;
        }
        return Ok(updated);
    }
    windows::list(true)
}

fn encode(devices: &[Device]) -> String {
    let mut data = String::new();
    for d in devices {
        let name = d.name.replace(char::is_control, " ");
        data.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            d.id,
            d.class,
            d.connected,
            d.battery.unwrap_or(255),
            name
        ));
    }
    data.push_str("OK\n");
    data
}

fn decode(raw: &str) -> Option<Vec<Device>> {
    let mut devices = Vec::new();
    for line in raw.strip_suffix("OK\n")?.lines() {
        let mut parts = line.splitn(5, '\t');
        let id = parts.next()?.parse().ok()?;
        let class = parts.next()?.parse().ok()?;
        let connected = parts.next()?.parse().ok()?;
        let percent = parts.next()?.parse::<u8>().ok()?;
        let name = parts.next()?.to_owned();
        if !(1..=0xffff_ffff_ffff).contains(&id)
            || name.len() > 1024
            || name.chars().any(char::is_control)
        {
            return None;
        }
        devices.push(Device {
            id,
            name,
            class,
            connected,
            battery: (percent <= 100).then_some(percent),
        });
    }
    Some(devices)
}

fn request(data: [u8; 9]) -> Option<Request> {
    let id = u64::from_le_bytes(data[..8].try_into().ok()?);
    match (id, data[8]) {
        (0, 0) => Some(Request::List),
        (1..=0xffff_ffff_ffff, flag @ 1..=2) => Some(Request::Set {
            id,
            connected: flag == 1,
        }),
        _ => None,
    }
}

#[cfg(windows)]
pub fn helper() -> bool {
    if !std::env::args_os().skip(1).eq([HELPER]) {
        return false;
    }
    if !crate::probe::watchdog(Duration::from_secs(24)) {
        return true;
    }
    let mut buf = [0; 9];
    if std::io::stdin().read_exact(&mut buf).is_ok()
        && let Some(req) = request(buf)
    {
        let response = match execute(req) {
            Ok(devices) => encode(&devices),
            Err(msg) => format!("ERROR {msg}\n"),
        };
        let _ = std::io::stdout().lock().write_all(response.as_bytes());
    }
    true
}

#[cfg(windows)]
pub(super) fn run(action: Request) -> Result<Vec<Device>, String> {
    let mut data = [0; 9];
    let timeout = if let Request::Set { id, connected } = action {
        data[..8].copy_from_slice(&id.to_le_bytes());
        data[8] = if connected { 1 } else { 2 };
        19
    } else {
        6
    };
    let response = crate::probe::capture(
        HELPER,
        &data,
        Duration::from_secs(timeout),
        &AtomicBool::new(true),
    );
    let text = std::str::from_utf8(&response).unwrap_or_default();
    if let Some(msg) = text
        .strip_prefix("ERROR ")
        .and_then(|m| m.strip_suffix('\n'))
    {
        return Err(msg.to_owned());
    }
    decode(text).ok_or_else(|| "蓝牙服务未及时响应，请刷新重试".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Device {
        Device {
            id: 123,
            name: "耳机 A".into(),
            class: 0x418,
            connected: false,
            battery: Some(58),
        }
    }
    #[test]
    fn ipc_roundtrip_and_corruption() {
        let device = sample();
        let raw = encode(std::slice::from_ref(&device));
        assert_eq!(decode(&raw), Some(vec![device]));
        assert!(decode(&raw[..raw.len() - 1]).is_none());
        assert_eq!(decode("OK\n"), Some(vec![]));
        assert_eq!(request([0; 9]), Some(Request::List));
        assert_eq!(request([255; 9]), None);
        let mut buf = [0; 9];
        buf[0] = 123;
        buf[8] = 2;
        assert_eq!(
            request(buf),
            Some(Request::Set {
                id: 123,
                connected: false
            })
        );
    }
    #[test]
    fn only_try_another_method_if_the_state_has_not_changed() {
        let mut methods = vec![];
        let mut polls = 0;
        assert!(
            apply(
                &sample(),
                true,
                |m| {
                    methods.push(m);
                    true
                },
                || {
                    polls += 1;
                    Some(polls > 12)
                }
            )
            .is_ok()
        );
        assert_eq!(methods, [Method::Audio, Method::Enable]);
        assert_eq!(polls, 13);
        let mut headphones = sample();
        headphones.connected = true;
        apply(
            &headphones,
            false,
            |m| {
                assert_eq!(m, Method::Audio);
                true
            },
            || Some(false),
        )
        .unwrap();
        apply(&headphones, true, |_| unreachable!(), || unreachable!()).unwrap();
    }
    #[test]
    fn peripheral_does_not_use_audio_and_never_unpairs() {
        let mut keyboard = sample();
        keyboard.class = 0x540;
        assert!(
            apply(
                &keyboard,
                true,
                |m| {
                    assert_eq!(m, Method::Enable);
                    false
                },
                || unreachable!()
            )
            .is_err()
        );
        keyboard.connected = true;
        apply(
            &keyboard,
            false,
            |m| {
                assert_eq!(m, Method::Disconnect);
                true
            },
            || Some(false),
        )
        .unwrap();
    }
}
