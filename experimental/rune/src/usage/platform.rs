use super::Report;
use super::history::History;
use super::load::{Process, Snapshot};
use super::switches::Switches;
use crate::{model::Entry, native};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::{
    Foundation::{FILETIME, HWND, INVALID_HANDLE_VALUE, WAIT_FAILED},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        SystemInformation::{GetTickCount, GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{
            CreateEventW, GetProcessTimes, GetSystemTimes, OpenProcess,
            PROCESS_QUERY_LIMITED_INFORMATION, SetEvent, WaitForSingleObject,
        },
    },
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        WindowsAndMessaging::{
            DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GetForegroundWindow,
            GetShellWindow, GetWindowLongW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
            PM_REMOVE, PeekMessageW, QS_ALLINPUT, WINEVENT_OUTOFCONTEXT, WS_EX_TOOLWINDOW,
        },
    },
};

struct State {
    history: History,
    switches: Option<Switches>,
    roots: Vec<u32>,
    generation: u64,
    stop: bool,
}

struct Shared {
    wake: OwnedHandle,
    state: Mutex<State>,
}

pub struct Sampler {
    shared: Option<Arc<Shared>>,
    worker: Option<JoinHandle<()>>,
}

impl Sampler {
    pub fn new(f: impl Fn(Report) + Send + 'static) -> Self {
        let event = unsafe { CreateEventW(null(), 0, 0, null()) };
        if event.is_null() {
            return Self {
                shared: None,
                worker: None,
            };
        }
        let shared = Arc::new(Shared {
            // SAFETY: CreateEventW returned a new, unnamed event handle.
            wake: unsafe { OwnedHandle::from_raw_handle(event) },
            state: Mutex::new(State {
                history: History::load("", 0, Instant::now()),
                switches: None,
                roots: Vec::new(),
                generation: 0,
                stop: false,
            }),
        });
        let work = shared.clone();
        let worker = thread::Builder::new()
            .name("usage".into())
            .spawn(move || run(&work, f))
            .ok();
        Self {
            shared: Some(shared),
            worker,
        }
    }

    pub fn minutes(&self) -> HashMap<String, f64> {
        self.shared
            .as_ref()
            .map(|s| s.state.lock().unwrap().history.minutes(Instant::now()))
            .unwrap_or_default()
    }

    pub fn track_switches(&self, enabled: bool) {
        if let Some(shared) = &self.shared {
            let mut state = shared.state.lock().unwrap();
            if enabled != state.switches.is_some() {
                state.switches = enabled.then(Switches::default);
            }
        }
    }

    pub fn alt_tab_target(&self, current: &Entry, at: Instant) -> Option<(isize, u32)> {
        let mut state = self.shared.as_ref()?.state.lock().unwrap();
        let switches = state.switches.as_mut()?;
        let id = (current.hwnd, current.pid);
        // A rapid second Alt+Tab may beat its foreground notification.
        switches.note(id, at);
        switches.target(id, at)
    }

    pub fn watch(&self, rows: &[Entry]) {
        let Some(s) = &self.shared else { return };
        let mut roots: Vec<_> = rows.iter().map(|e| e.pid).collect();
        roots.sort_unstable();
        roots.dedup();
        let mut state = s.state.lock().unwrap();
        if state.roots != roots {
            state.roots = roots;
            state.generation = state.generation.wrapping_add(1);
            unsafe {
                SetEvent(s.wake.as_raw_handle());
            }
        }
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        if let (Some(s), Some(worker)) = (&self.shared, &self.worker) {
            s.state.lock().unwrap().stop = true;
            unsafe {
                SetEvent(s.wake.as_raw_handle());
                // A slow roaming profile must never hang process shutdown.
                WaitForSingleObject(worker.as_raw_handle(), 250);
            }
        }
    }
}

// Out-of-context WinEvents run on the thread which installed the hook.
// Keep fast alternations even when several arrive in one message pump.
// Do all window inspection outside the callback.
thread_local! {
    static CHANGED: RefCell<VecDeque<(HWND, u32)>> = const { RefCell::new(VecDeque::new()) };
}

unsafe extern "system" fn foreground_event(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    time: u32,
) {
    CHANGED.with_borrow_mut(|events| {
        if events.len() == 16 {
            events.pop_front();
        }
        events.push_back((hwnd, time));
    });
}

fn focus_name(hwnd: HWND, time: u32) -> Option<String> {
    let mut input = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    // Read only the most recent input timestamp, never its contents.
    if hwnd.is_null()
        || unsafe {
            GetLastInputInfo(&mut input) == 0
                || time.wrapping_sub(input.dwTime) > 500
                || hwnd == GetShellWindow()
                || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
        }
    {
        return None;
    }
    let pid = native::window_pid(hwnd)?;
    if pid == std::process::id() {
        return None;
    }
    let mut path = [0u16; 1024];
    let name = native::process_name(pid, &mut path)?;
    if name.eq_ignore_ascii_case("ApplicationFrameHost")
        && let Some(child) = native::hosted_app(hwnd, pid)
        && let Some(app) = native::process_name(child, &mut path)
    {
        return Some(app);
    }
    Some(name)
}

fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn save(path: &Path, data: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(tmp, path)
}

fn run(shared: &Shared, send: impl Fn(Report)) {
    let path = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("AltPaneRune/usage.tsv"));
    let data = path
        .as_ref()
        .filter(|p| p.metadata().is_ok_and(|m| m.len() < 192 * 1024))
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    shared.state.lock().unwrap().history = History::load(&data, timestamp(), Instant::now());

    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(foreground_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    let mut hwnd = null_mut();
    let mut old = Snapshot::default();
    let mut initial = true;
    let mut roots = Vec::new();
    let mut generation = 0;
    let mut next_load = Instant::now();
    let mut next_save = Instant::now() + Duration::from_secs(60);
    let mut events = VecDeque::new();

    loop {
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
        }
        let now = Instant::now();
        let current = unsafe { GetForegroundWindow() };
        CHANGED.with_borrow_mut(|pending| std::mem::swap(&mut events, pending));
        let event = events.back().copied();
        if (!events.is_empty() || hwnd != current)
            && shared.state.lock().unwrap().switches.is_some()
        {
            let tick = unsafe { GetTickCount() };
            let shell = unsafe { GetShellWindow() };
            // Include the actual foreground on startup and if the hook is unavailable.
            if hwnd != current && event.is_none_or(|(h, _)| h != current) {
                events.push_back((current, tick));
            }
            for &(window, stamp) in &events {
                let age = Duration::from_millis(tick.wrapping_sub(stamp).into());
                if let Some(at) = now.checked_sub(age)
                    && let Some((pid, _)) = native::switchable_window(window, shell)
                    && let Some(switches) = shared.state.lock().unwrap().switches.as_mut()
                {
                    switches.note((window as isize, pid), at);
                }
            }
        }
        events.clear();
        if hwnd != current {
            hwnd = current;
            let time = event
                .filter(|(h, _)| *h == hwnd)
                .map_or_else(|| unsafe { GetTickCount() }, |(_, time)| time);
            let name = focus_name(hwnd, time);
            shared.state.lock().unwrap().history.change(name, now);
        }
        let state = shared.state.lock().unwrap();
        if generation != state.generation {
            roots.clone_from(&state.roots);
            generation = state.generation;
            next_load = now;
            old = Snapshot::default();
            initial = true;
        }
        let stop = state.stop;
        if (stop || now >= next_save)
            && let Some(path) = &path
        {
            let serialized = state.history.encode(timestamp(), now);
            drop(state);
            if let Some(data) = serialized
                && save(path, &data).is_ok()
            {
                shared.state.lock().unwrap().history.dirty = false;
            }
        } else {
            drop(state);
        }
        if stop {
            break;
        }
        if now >= next_save {
            next_save = now + Duration::from_secs(60);
        }
        let mut wake = next_save;
        if hook.is_null() {
            wake = wake.min(now + Duration::from_millis(450));
        }
        if !roots.is_empty() {
            if now >= next_load {
                let mut snapshot = system_times();
                let processes = snapshot.sample(&old, &roots, &children(), read_process);
                let mut report = Report {
                    cpu: snapshot.cpu(&old),
                    ram: memory(),
                    processes,
                    minutes: HashMap::new(),
                };
                next_load = now + Duration::from_millis(if initial { 300 } else { 1200 });
                initial = false;
                old = snapshot;
                let state = shared.state.lock().unwrap();
                if generation != state.generation || state.stop {
                    continue;
                }
                report.minutes = state.history.minutes(now);
                drop(state);
                send(report);
            }
            wake = wake.min(next_load);
        }
        let ms = wake.saturating_duration_since(Instant::now()).as_millis() as u32;
        if unsafe {
            MsgWaitForMultipleObjectsEx(
                1,
                &shared.wake.as_raw_handle(),
                ms.max(1),
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        } == WAIT_FAILED
        {
            break;
        }
    }
    if !hook.is_null() {
        unsafe {
            UnhookWinEvent(hook);
        }
    }
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn system_times() -> Snapshot {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return Snapshot::default();
    }
    Snapshot {
        total: ticks(kernel).saturating_add(ticks(user)),
        idle: ticks(idle),
        ..Default::default()
    }
}

fn memory() -> f32 {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
        status.dwMemoryLoad.min(100) as f32
    } else {
        0.0
    }
}

fn process(pid: u32) -> Option<OwnedHandle> {
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    // SAFETY: a successful OpenProcess transfers ownership of the handle.
    (!raw.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(raw) })
}

fn read_process(pid: u32) -> Option<Process> {
    let handle = process(pid)?;
    let [mut birth, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    let mut mem = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    unsafe {
        if GetProcessTimes(
            handle.as_raw_handle(),
            &mut birth,
            &mut exit,
            &mut kernel,
            &mut user,
        ) == 0
        {
            return None;
        }
        K32GetProcessMemoryInfo(handle.as_raw_handle(), &mut mem, mem.cb);
    }
    Some(Process {
        born: ticks(birth),
        ticks: ticks(kernel).saturating_add(ticks(user)),
        bytes: mem.WorkingSetSize as u64,
    })
}

fn children() -> HashMap<u32, Vec<u32>> {
    let mut map = HashMap::new();
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if raw == INVALID_HANDLE_VALUE {
        return map;
    }
    // SAFETY: this snapshot belongs to this call, and survives enumeration.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut e = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut e) };
    while more != 0 {
        if e.th32ProcessID != std::process::id() {
            map.entry(e.th32ParentProcessID)
                .or_default()
                .push(e.th32ProcessID);
        }
        more = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut e) };
    }
    map
}
