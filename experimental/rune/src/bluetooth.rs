//! Bluetooth is never enumerated on normal switcher startup. An explicit
//! request runs on a worker, with the native driver calls in a bounded child.
use crate::{
    Key, KeyEvent, Page, Scope, State, TextEdit, Tx, VISIBLE, model::Matcher, search_field,
};
use std::time::{Duration, Instant};

#[cfg(any(windows, test))]
mod driver;
#[cfg(windows)]
mod windows;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: u64,
    pub name: String,
    pub class: u32,
    pub connected: bool,
    pub battery: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeviceType {
    Headphones,
    Microphone,
    Speaker,
    Keyboard,
    Mouse,
    Gamepad,
    Phone,
    Computer,
    Watch,
    Other,
}

impl Device {
    pub fn is_audio(&self) -> bool {
        let major = self.class >> 8 & 31;
        major == 4 || (matches!(major, 0 | 31) && self.class & (1 << 21) != 0)
    }
    pub fn kind(&self) -> DeviceType {
        use DeviceType::*;
        let minor = self.class >> 2 & 63;
        match self.class >> 8 & 31 {
            1 => Computer,
            2 => Phone,
            4 if minor == 4 => Microphone,
            4 if matches!(minor, 5 | 10) => Speaker,
            5 if minor & 16 != 0 => Keyboard,
            5 if minor & 32 != 0 => Mouse,
            5 if matches!(minor, 1 | 2) => Gamepad,
            7 => Watch,
            _ if self.is_audio() => Headphones,
            _ => Other,
        }
    }
    pub fn label(&self) -> &'static str {
        use DeviceType::*;
        match self.kind() {
            Headphones => "耳机",
            Microphone => "麦克风",
            Speaker => "音箱",
            Keyboard => "键盘",
            Mouse => "鼠标",
            Gamepad => "游戏手柄",
            Phone => "手机",
            Computer => "电脑",
            Watch => "可穿戴设备",
            Other => "蓝牙设备",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request {
    List,
    Set { id: u64, connected: bool },
}

pub struct Panel {
    pub query: TextEdit,
    pub preedit: Option<String>,
    devices: Vec<Device>,
    rows: Vec<usize>,
    pub index: usize,
    pub busy: Option<Request>,
    pub status: String,
    pub failed: bool,
    pub confirm: Option<(u64, Instant)>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            query: search_field(),
            preedit: None,
            devices: vec![],
            rows: vec![],
            index: 0,
            busy: None,
            status: String::new(),
            failed: false,
            confirm: None,
        }
    }
}

impl Panel {
    pub fn count(&self) -> usize {
        self.rows.len()
    }
    pub fn row(&self, i: usize) -> Option<&Device> {
        self.devices.get(*self.rows.get(i)?)
    }
    pub fn visible(&self) -> std::ops::Range<usize> {
        let first = self
            .index
            .saturating_sub(VISIBLE / 2)
            .min(self.count().saturating_sub(VISIBLE));
        first..(first + VISIBLE).min(self.count())
    }
    pub fn select(&mut self, index: usize) {
        self.index = index.min(self.count().saturating_sub(1));
        self.confirm = None;
    }
    pub fn step(&mut self, amount: isize) {
        self.select(self.index.saturating_add_signed(amount));
    }
    pub fn filter(&mut self) {
        self.preedit = crate::ime::preview(&self.query);
        let q = self
            .preedit
            .as_deref()
            .unwrap_or(&self.query.text)
            .to_lowercase();
        let terms: Vec<_> = q.split_whitespace().collect();
        self.rows = self
            .devices
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                let text = format!("{} {} {:04X}", d.name, d.label(), d.id & 0xffff);
                Matcher::new(&text).rank(&terms).map(|_| i)
            })
            .collect();
        self.select(0);
    }
    pub fn status_line(&self) -> &str {
        match self.busy {
            Some(Request::List) => "正在读取已配对的设备…",
            Some(Request::Set {
                connected: true, ..
            }) => "正在连接，键盘和鼠标可能需要先唤醒…",
            Some(Request::Set {
                connected: false, ..
            }) => "正在断开连接…",
            None if self.confirm.is_some() => "请点击确认断开或按 Ctrl+Enter，Esc 取消",
            None if self.status.is_empty() => {
                "仅列出已配对的经典蓝牙设备。其他设备可在 Windows 设置中管理。"
            }
            None => &self.status,
        }
    }
    fn finish(&mut self, request: Request, result: Result<Vec<Device>, String>) {
        if self.busy != Some(request) {
            return;
        }
        self.busy = None;
        let old = self.row(self.index).map(|d| d.id);
        self.failed = false;
        match result {
            Ok(mut devices) => {
                devices.sort_by_cached_key(|d| {
                    (!d.connected, !d.is_audio(), d.name.to_lowercase(), d.id)
                });
                self.status = match request {
                    Request::List => String::new(),
                    Request::Set { id, connected } => match devices.iter().find(|d| d.id == id) {
                        Some(d) if d.connected == connected => format!(
                            "{} · {}",
                            d.name,
                            if connected { "已连接" } else { "已断开" }
                        ),
                        _ => {
                            self.failed = true;
                            "Windows 尚未确认状态变化，请唤醒设备后刷新".into()
                        }
                    },
                };
                self.devices = devices;
            }
            Err(msg) => {
                self.failed = true;
                self.status = msg;
                if request == Request::List {
                    self.devices.clear();
                }
            }
        }
        self.filter();
        if let Some(id) = old
            && let Some(i) = self.rows.iter().position(|&n| self.devices[n].id == id)
        {
            self.select(i);
        }
    }
}

// Only the portable preview uses example devices. No fake devices on Windows.
#[cfg(not(windows))]
fn preview(request: Request, current: &[Device]) -> Vec<Device> {
    let mut list = if current.is_empty() {
        [
            ("Studio Headphones", 0x418, true, Some(82)),
            ("经典键盘", 0x540, true, Some(70)),
            ("客厅音箱", 0x414, false, None),
            ("Travel Buds", 0x404, false, Some(55)),
            ("无线鼠标", 0x580, false, None),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, class, connected, battery))| Device {
            id: 0x97ab + i as u64,
            name: name.into(),
            class,
            connected,
            battery,
        })
        .collect()
    } else {
        current.to_vec()
    };
    if let Request::Set { id, connected } = request
        && let Some(d) = list.iter_mut().find(|d| d.id == id)
    {
        d.connected = connected;
    }
    list
}

impl State {
    pub fn toggle_radio(&mut self, tx: &mut Tx) {
        if self.scope == Scope::Jump {
            return;
        }
        self.confirm = None;
        self.error = None;
        if self.page == Page::Bluetooth {
            self.page = Page::List;
            self.bt.confirm = None;
            tx.focus_when_shown("query", false);
        } else {
            self.page = Page::Bluetooth;
            self.bt.query = search_field();
            self.bt.filter();
            self.bt_request(Request::List);
            tx.focus_when_shown("bt-search", false);
        }
    }
    pub fn bt_request(&mut self, request: Request) {
        if self.bt.busy.is_some() {
            return;
        }
        self.bt.confirm = None;
        self.bt.busy = Some(request);
        self.bt.failed = false;
        #[cfg(windows)]
        {
            let me = self.desktop.me.clone();
            if std::thread::Builder::new()
                .name("bluetooth".into())
                .spawn(move || {
                    let result = driver::run(request);
                    me.update_if(move |s, _| {
                        s.bt.finish(request, result);
                        s.page == Page::Bluetooth
                    });
                })
                .is_err()
            {
                self.bt.finish(request, Err("无法启动蓝牙服务".into()));
            }
        }
        #[cfg(not(windows))]
        self.bt
            .finish(request, Ok(preview(request, &self.bt.devices)));
    }
    pub fn bt_choose(&mut self, id: u64, connected: bool) {
        if self.page != Page::Bluetooth || self.bt.busy.is_some() {
            return;
        }
        let Some(i) = self.bt.rows.iter().position(|&n| {
            self.bt.devices[n].id == id && self.bt.devices[n].connected != connected
        }) else {
            return;
        };
        self.bt.index = i;
        // Require independent confirmation to avoid losing the active input device.
        if !connected
            && !self
                .bt
                .confirm
                .is_some_and(|(target, t)| target == id && t.elapsed() < Duration::from_secs(5))
        {
            self.bt.confirm = Some((id, Instant::now()));
            return;
        }
        self.bt_request(Request::Set { id, connected });
    }
    pub fn bt_submit(&mut self, _: &mut Tx) {
        if self.bt.confirm.is_none()
            && !self.bt.query.is_composing()
            && let Some(d) = self.bt.row(self.bt.index)
        {
            self.bt_choose(d.id, !d.connected);
        }
    }
    pub fn bt_settings(&mut self, _: &mut Tx) {
        #[cfg(windows)]
        {
            let me = self.desktop.me.clone();
            if std::thread::Builder::new()
                .name("bluetooth-settings".into())
                .spawn(move || {
                    if !windows::settings() {
                        me.update(|s, _| {
                            s.bt.failed = true;
                            s.bt.status = "未能打开 Windows 蓝牙设置".into();
                        });
                    }
                })
                .is_err()
            {
                self.bt.failed = true;
                self.bt.status = "未能打开 Windows 蓝牙设置".into();
            }
        }
    }
    pub fn bt_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.bt.query.is_composing() {
            return false;
        }
        match ev.key {
            Key::Command('q') => self.exit(tx),
            Key::Escape if self.bt.confirm.take().is_some() => {}
            Key::Escape if !self.bt.query.text.is_empty() => {
                self.bt.query = search_field();
                self.bt.filter();
                tx.focus_when_shown("bt-search", false);
            }
            Key::Escape | Key::Command('b') => self.toggle_radio(tx),
            Key::Command('o') if !tx.key_repeat() => self.bt_settings(tx),
            Key::Function(5) | Key::Command('r') => self.bt_request(Request::List),
            // Plain Enter may repeat. Use a distinct chord to disconnect.
            Key::Enter if tx.key_repeat() => {}
            Key::Enter if ev.mods.ctrl => {
                if let Some((id, _)) = self.bt.confirm {
                    self.bt_choose(id, false);
                }
            }
            Key::Enter => self.bt_submit(tx),
            Key::Up => self.bt.step(-1),
            Key::Down => self.bt.step(1),
            Key::Tab if self.bt.count() > 0 => {
                let n = self.bt.count();
                self.bt
                    .select((self.bt.index + if ev.mods.shift { n - 1 } else { 1 }) % n);
            }
            Key::PageUp => self.bt.step(-(VISIBLE as isize)),
            Key::PageDown => self.bt.step(VISIBLE as isize),
            Key::Home if self.bt.query.text.is_empty() => self.bt.select(0),
            Key::End if self.bt.query.text.is_empty() => self.bt.select(self.bt.count()),
            _ => return false,
        }
        true
    }
}

#[cfg(windows)]
pub use driver::helper;
