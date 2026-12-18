mod file_tasks;
use crate::*;
use rune::{
    Align, AppHandle, CloseResponse, DisplayTarget, OverlayPlacement, ScreenEdge, SharedWindowSpec,
    Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, WindowHandle, WindowOptions,
};
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use trigger::Event;

const APP_ID: &str = "io.github.kurlez.AltPaneRune";
const DRAG_TITLE: &str = "AltPane Rune Drag";
pub struct Desktop {
    pub me: AppHandle<State>,
    pub tray: Option<Tray>,
    pub loader: icons::Loader,
    pub item_loader: itemicons::Loader,
    pub search: search::Worker,
    sampler: usage::Sampler,
    trigger: Option<trigger::Trigger>,
    mirrors: HashMap<(i32, i32), WindowHandle>,
    drag_panel: Option<WindowHandle>,
    dragging: Option<Arc<AtomicBool>>,
    hovered: Option<(usize, Instant)>,
    jump: Option<dialog::Target>,
    active: bool,
    held: bool,
    pub paused: bool,
    session: u64,
    folder_probe: Option<Arc<AtomicBool>>,
    navigation: Option<Arc<AtomicBool>>,
    pub pending_opens: usize,
    pub exit_after_file: bool,
    pub refresh_files: bool,
    pub file_complete: Option<&'static str>,
    deferred_error: Option<&'static str>,
    pub notice: Option<&'static str>,
}

fn placement() -> OverlayPlacement {
    OverlayPlacement::Edge {
        edge: ScreenEdge::Top,
        margin: 110.,
        align: Align::Center,
        inset: 0.,
    }
}

fn options(main: bool) -> WindowOptions {
    // Transparent Windows surfaces need a working GPU. Keep CPU boot available.
    WindowOptions::launcher_panel()
        .transparent(false)
        .always_on_top(true)
        .windows(|w| {
            w.tool_window(true)
                .no_activate(!main)
                .undecorated_shadow(true)
        })
}

fn mirror(key: String, title: &str) -> SharedWindowSpec<State> {
    SharedWindowSpec::new(key, title, SIZE, view::panel)
        .options(options(false))
        .keep_running()
}

impl State {
    pub fn toggle_pause(&mut self) {
        self.desktop.paused = !self.desktop.paused;
        self.desktop.held = false;
        if let Err(msg) = self.configure() {
            self.desktop.paused = !self.desktop.paused;
            self.desktop.notice = Some(msg);
            return;
        }
        if let Some(t) = &self.desktop.tray {
            t.set_menu(menu(self.desktop.paused));
        }
    }
    fn configure(&self) -> Result<(), &'static str> {
        let on = |k| !self.desktop.paused && self.prefs.on(k);
        self.desktop
            .trigger
            .as_ref()
            .ok_or("无法启动系统快捷键")?
            .configure(
                on(Setting::AltTab),
                on(Setting::WinTab),
                on(Setting::Classic),
                on(Setting::Jump),
                on(Setting::WinAlone) && on(Setting::Apps),
            )?;
        self.desktop
            .sampler
            .track_switches(on(Setting::AltTab) && on(Setting::SmartTab));
        Ok(())
    }

    pub fn apply_option(&mut self, key: Setting) -> Result<(), &'static str> {
        match key {
            Setting::AltTab
            | Setting::SmartTab
            | Setting::WinTab
            | Setting::Classic
            | Setting::WinAlone
            | Setting::Jump => self.configure()?,
            Setting::Apps if self.prefs.on(Setting::WinAlone) => self.configure()?,
            Setting::Autostart if !startup::set(self.prefs.on(key)) => {
                return Err("无法更新登录启动项");
            }
            Setting::Mirror => self.sync_monitors(),
            _ => {}
        }
        Ok(())
    }

    fn sync_monitors(&mut self) {
        for h in self.desktop.mirrors.values() {
            h.hide();
        }
        if self.screen_count < 2
            || !self.prefs.on(Setting::Mirror)
            || !self.desktop.active
            || self.desktop.dragging.is_some()
            || self.scope == Scope::Jump
        {
            return;
        }
        let screens = controls::displays();
        for display in rune::displays() {
            let Some(screen) = screens.iter().find(|d| d.origin() == display.position) else {
                continue;
            };
            if screen.id == self.current_screen {
                continue;
            }
            let Some(id) = display.id else { continue };
            let h = self
                .desktop
                .mirrors
                .entry(display.position)
                .or_insert_with(|| {
                    let key = format!("display-{}-{}", display.position.0, display.position.1);
                    self.desktop
                        .me
                        .open_shared_window(mirror(key, "AltPane Rune Display"))
                });
            h.place(DisplayTarget::Id(id), placement());
            h.show();
        }
    }

    fn cancel_probe(&mut self) {
        if let Some(live) = self.desktop.folder_probe.take() {
            live.store(false, Ordering::Release);
        }
    }
    fn load_windows(&mut self) {
        self.cancel_probe();
        if let Some(token) = self.desktop.navigation.take() {
            token.store(false, Ordering::Release);
        }
        self.desktop.session = self.desktop.session.wrapping_add(1);
        self.desktop.loader.reset();
        self.desktop.item_loader.reset();
        self.icons.clear();
        self.item_icons.clear();
        self.model = Model::new(vec![], 0);
        self.recent.clear();
        if self.scope == Scope::Jump {
            self.original.clear();
            self.pairs.clear();
            self.shortcuts.clear();
            self.desktop.sampler.watch(&[]);
            return;
        }
        self.original = native::snapshot();
        let displays = controls::displays();
        self.screen_count = displays.len();
        self.current_screen = displays
            .iter()
            .find(|d| d.under_pointer)
            .map(|d| d.id)
            .unwrap_or(1);
        self.screens = self
            .original
            .iter()
            .map(|e| (e.hwnd, controls::screen(e, &displays)))
            .collect();
        self.pairs = if self.prefs.on(Setting::Pairs) {
            let find = |hwnd| self.original.iter().find(|e| e.hwnd == hwnd).cloned();
            controls::pairs(&self.original, &displays)
                .into_iter()
                .filter_map(|(a, b)| Some((find(a)?, find(b)?)))
                .collect()
        } else {
            vec![]
        };
        self.report.minutes = self.desktop.sampler.minutes();
        self.organize();
        self.desktop.sampler.watch(&self.original);
        self.update_list();
    }
    pub fn reload(&mut self) {
        self.desktop.search.submit(self.revision, None, true);
        self.load_windows();
        self.request_folders();
        self.sync_monitors();
    }
    fn prune(&mut self) {
        let index = self.model.index();
        let old = self.selected();
        let count = self.original.len();
        self.original.retain(controls::live);
        if self.original.len() != count {
            self.pairs
                .retain(|(a, b)| controls::live(a) && controls::live(b));
            self.organize();
            self.model.select(index.min(self.count().saturating_sub(1)));
            self.restore_selection(old);
            self.desktop.sampler.watch(&self.original);
        }
    }

    pub fn request_folders(&mut self) {
        if self.desktop.folder_probe.is_some()
            || !self.desktop.active
            || !matches!(self.scope, Scope::Jump | Scope::All | Scope::Folders)
            || (self.scope != Scope::Jump && !self.original.iter().any(|e| e.folder))
        {
            return;
        }
        let jump = self.scope == Scope::Jump;
        let defer = self.scope == Scope::All;
        let live = Arc::new(AtomicBool::new(true));
        self.desktop.folder_probe = Some(live.clone());
        let session = self.desktop.session;
        let me = self.desktop.me.clone();
        if thread::Builder::new()
            .name("explorer".into())
            .spawn(move || {
                // A quick Alt+Tab needs only window handles. Defer COM startup
                // until the user has actually stayed in the switcher.
                if defer {
                    thread::sleep(Duration::from_millis(160));
                }
                let rows = folders::collect(jump, &live);
                if rows.is_empty() || !live.load(Ordering::Acquire) {
                    return;
                }
                me.update_if(move |s, _| {
                    if !s.desktop.active || s.desktop.session != session {
                        return false;
                    }
                    let previous = s.selected();
                    let mut paths = HashMap::new();
                    let mut seen = std::collections::HashSet::new();
                    s.recent.clear();
                    for row in rows {
                        if row.hwnd != 0
                            && s.original.iter().any(|e| e.folder && e.hwnd == row.hwnd)
                        {
                            paths
                                .entry(row.hwnd)
                                .or_insert_with(|| row.path.to_string_lossy().into_owned());
                        }
                        if jump && seen.insert(row.path.to_string_lossy().to_lowercase()) {
                            s.recent.push(row.path);
                        }
                    }
                    s.model.update_paths(paths);
                    if s.scope == Scope::Jump {
                        s.items = search::combine(s.jump_rows(), std::mem::take(&mut s.items));
                    } else if !s.search_text().is_empty() {
                        s.filter();
                    }
                    s.restore_selection(previous);
                    true
                })
            })
            .is_err()
        {
            self.desktop.folder_probe = None;
        }
    }

    fn show(&mut self, scope: Scope, tx: &mut Tx) {
        self.previous = native::foreground();
        if scope != Scope::Jump {
            self.desktop.jump = None;
        }
        self.desktop.active = true;
        self.desktop.held = false;
        self.local_only = false;
        self.scope = scope;
        self.query = search_field();
        self.preedit = None;
        self.page = Page::List;
        self.items.clear();
        self.load_windows();
        self.search(tx);
        self.file_feedback = self.desktop.file_complete.take();
        if let Some(error) = self.desktop.deferred_error.take() {
            self.error = Some(error);
        }
        self.desktop
            .me
            .place(DisplayTarget::UnderPointer, placement());
        self.desktop.me.open();
        self.sync_monitors();
        self.request_folders();
        tx.focus_when_shown("query", false);
    }
    fn summon(&mut self, tx: &mut Tx) {
        if self.desktop.active && self.page == Page::Bluetooth {
            self.toggle_radio(tx);
        } else if self.desktop.active && self.page != Page::List {
            self.escape(tx);
        } else if self.desktop.active {
            self.step(1, true);
        } else {
            self.show(Scope::All, tx);
        }
    }

    fn event(&mut self, event: Event, tx: &mut Tx) {
        if self.desktop.paused {
            return;
        }
        match event {
            Event::Cycle { reverse, alt } => {
                if self.desktop.active {
                    if self.page != Page::List {
                        self.escape(tx);
                    }
                    self.step(if reverse { -1 } else { 1 }, true);
                } else if self.prefs.on(Setting::Drag) && drag::dragging() {
                    self.show_drag();
                } else {
                    let at = Instant::now();
                    self.show(Scope::All, tx);
                    if reverse {
                        self.select(self.count().saturating_sub(1));
                    } else if alt
                        && let Some(current) =
                            self.original.iter().find(|e| e.hwnd == self.previous)
                        && let Some(target) = self.desktop.sampler.alt_tab_target(current, at)
                    {
                        // Only the opening chord can change the order. Held
                        // repeats always step through this same snapshot.
                        self.prefer_alt_tab(target);
                    }
                }
                self.desktop.held = self.desktop.dragging.is_none() && self.scope != Scope::Jump;
            }
            Event::Release
                if self.desktop.active && self.desktop.held && self.page == Page::List =>
            {
                self.desktop.held = false;
                match self.selected() {
                    Some(pick @ (Pick::Window(_) | Pick::Pair(_, _))) => {
                        self.activate(pick, false, false, false, tx)
                    }
                    Some(Pick::Item(_)) => {}
                    None => self.cancel(tx),
                }
            }
            Event::Jump(target) if dialog::capture() == Some(target) => {
                self.desktop.jump = Some(target);
                self.show(Scope::Jump, tx);
            }
            Event::Apps if self.prefs.on(Setting::Apps) => {
                if self.desktop.active {
                    self.cancel(tx);
                } else {
                    self.show(Scope::Apps, tx);
                }
            }
            _ => {}
        }
    }

    pub fn restore_foreground(&self) {
        if let Some(target) = self.desktop.jump {
            dialog::restore(&target);
        } else if let Some(e) = self.original.iter().find(|e| e.hwnd == self.previous) {
            controls::return_to_previous(e.hwnd, e.pid);
        }
    }

    pub fn hide(&mut self) {
        self.cancel_probe();
        self.desktop.active = false;
        self.desktop.held = false;
        self.desktop.jump = None;
        if let Some(flag) = self.desktop.dragging.take() {
            flag.store(false, Ordering::Release);
        }
        if let Some(h) = &self.desktop.drag_panel {
            h.hide();
        }
        for h in self.desktop.mirrors.values() {
            h.hide();
        }
        self.desktop.me.hide();
        self.desktop.sampler.watch(&[]);
        self.desktop.loader.reset();
        self.desktop.item_loader.reset();
        self.revision = self.revision.wrapping_add(1);
        self.desktop.search.submit(self.revision, None, false);
        self.icons.clear();
        self.item_icons.clear();
        self.original.clear();
        self.model = Model::new(vec![], 0);
        self.pairs.clear();
        self.shortcuts.clear();
        self.recent.clear();
        self.items.clear();
        self.confirm = None;
        self.actions = Default::default();
        self.resume_file = None;
        self.query = search_field();
        self.preedit = None;
        self.scope = Scope::All;
        self.page = Page::List;
    }

    pub fn after_action(&mut self, entry: &Entry, action: Action) {
        let hwnd = entry.hwnd;
        if action == Action::Move
            && let Some(d) = controls::displays().iter().find(|d| d.under_pointer)
        {
            self.screens.insert(hwnd, d.id);
        }
        if matches!(action, Action::Close | Action::EndTask) {
            return;
        }
        for e in &mut self.original {
            if e.hwnd == hwnd && action != Action::Move {
                e.minimized = action == Action::Minimize;
            }
        }
        let old = self.selected();
        self.organize();
        self.restore_selection(old);
    }

    pub fn activate_native(
        &mut self,
        pick: &Pick,
        stay: bool,
        elevate: bool,
        reveal: bool,
    ) -> Result<(), &'static str> {
        let switch = |e: &Entry| {
            if !stay && self.screen_count > 1 && self.prefs.on(Setting::Move) {
                controls::perform(e, Action::Move);
            }
            native::activate(e)
        };
        let ok = match pick {
            Pick::Window(e) => switch(e),
            Pick::Pair(a, b) => controls::activate_pair(a, b),
            Pick::Item(item) => {
                if !elevate
                    && !reveal
                    && let Some(e) = self.running_app(item)
                {
                    return switch(e).then_some(()).ok_or("窗口已关闭或无法切换");
                }
                let target = match self.scope {
                    Scope::Jump if item.kind == Kind::Folder => {
                        Some(self.desktop.jump.ok_or("文件对话框已关闭")?)
                    }
                    Scope::Jump => return Err("请选择文件夹"),
                    _ => None,
                };
                let navigation = target.map(|_| Arc::new(AtomicBool::new(true)));
                self.desktop.navigation = navigation.clone();
                if let Some(t) = target {
                    dialog::restore(&t);
                }
                let me = self.desktop.me.clone();
                let item = item.clone();
                let session = self.desktop.session;
                let query = self.query.text.clone();
                let started = Instant::now();
                thread::Builder::new()
                    .name("open".into())
                    .spawn(move || {
                        let result = if let (Some(t), Some(token)) = (target, navigation) {
                            dialog::navigate(&t, &item.path, &token)
                        } else {
                            (if reveal {
                                catalog::reveal(&item)
                            } else {
                                catalog::open(&item, elevate && item.kind == Kind::App)
                            })
                            .then_some(())
                            .ok_or("无法打开项目，可能已移动或取消操作")
                        };
                        me.update(move |s, tx| {
                            s.desktop.pending_opens = s.desktop.pending_opens.saturating_sub(1);
                            if s.desktop.session == session
                                && let Err(msg) = result
                            {
                                if let Some(t) = target
                                    && !s.desktop.active
                                    && started.elapsed() < Duration::from_secs(1)
                                    && dialog::capture() == Some(t)
                                {
                                    s.event(Event::Jump(t), tx);
                                    if s.scope == Scope::Jump {
                                        s.query = TextEdit::new(query);
                                        s.query.focused = true;
                                        s.search(tx);
                                    }
                                }
                                if s.desktop.active {
                                    s.error = Some(msg);
                                } else {
                                    s.desktop.deferred_error = Some(msg);
                                }
                            }
                            if !s.desktop.active
                                && s.desktop.tray.is_none()
                                && s.desktop.pending_opens == 0
                            {
                                tx.quit();
                            }
                        });
                    })
                    .map_err(|_| "无法创建打开项目的后台线程")?;
                self.desktop.pending_opens += 1;
                true
            }
        };
        ok.then_some(()).ok_or("操作失败，窗口可能已关闭或权限不足")
    }

    fn show_drag(&mut self) {
        self.scope = Scope::All;
        self.desktop.active = true;
        self.previous = native::foreground();
        self.local_only = false;
        self.load_windows();
        self.desktop.hovered = None;
        let h = self.desktop.drag_panel.get_or_insert_with(|| {
            self.desktop
                .me
                .open_shared_window(mirror("drag".into(), DRAG_TITLE))
        });
        h.place(DisplayTarget::UnderPointer, placement());
        h.show();
        let live = Arc::new(AtomicBool::new(true));
        self.desktop.dragging = Some(live.clone());
        let me = self.desktop.me.clone();
        drag::track(DRAG_TITLE, move |point| {
            if !live.load(Ordering::Acquire) {
                return false;
            }
            let token = live.clone();
            me.update_if(move |s, tx| {
                if !token.load(Ordering::Acquire) {
                    return false;
                }
                let Some((x, y)) = point else {
                    s.dismiss(tx);
                    return true;
                };
                let hovered = view::drag_row(s, x, y);
                let Some(i) = hovered else {
                    s.desktop.hovered = None;
                    return false;
                };
                if let Some((n, t)) = s.desktop.hovered
                    && i == n
                {
                    if t.elapsed() >= Duration::from_millis(700) {
                        if let Some(pick) = s.pick(i) {
                            s.activate(pick, true, false, false, tx);
                        }
                        return true;
                    }
                    return false;
                }
                s.desktop.hovered = Some((i, Instant::now()));
                s.hover(i);
                true
            });
            true
        });
    }
}
fn tray_icon() -> TrayIcon {
    // Use the same resource as Explorer and the Rune windows.
    use windows_sys::Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};
    unsafe {
        let icon = LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            std::ptr::without_provenance(1), // MAKEINTRESOURCEW(1)
            IMAGE_ICON,
            32,
            32,
            LR_SHARED,
        );
        if !icon.is_null()
            && let Some(bytes) = icons::native::render(icon)
        {
            return TrayIcon::rgba(32, 32, bytes);
        }
    }
    let mut pixels = vec![0; 32 * 32 * 4];
    for y in 4..28 {
        for x in 1..31 {
            let offset = (y * 32 + x) * 4;
            let color = match x {
                1..=11 => [88, 213, 185, 255],
                15..=30 => [108, 155, 255, 255],
                _ => continue,
            };
            pixels[offset..offset + 4].copy_from_slice(&color);
        }
    }
    TrayIcon::rgba(32, 32, pixels)
}

fn menu(paused: bool) -> Vec<TrayItem> {
    vec![
        TrayItem::action("open", "切换窗口    Ctrl+Alt+空格"),
        TrayItem::action("apps", "启动应用"),
        TrayItem::action("files", "查找文件"),
        TrayItem::action("bluetooth", "蓝牙设备"),
        TrayItem::Separator,
        TrayItem::action("settings", "设置"),
        TrayItem::action(
            "pause",
            if paused {
                "恢复系统快捷键接管"
            } else {
                "暂停系统快捷键接管"
            },
        ),
        TrayItem::Separator,
        TrayItem::action("quit", "退出 AltPane Rune"),
    ]
}
fn make_tray(me: AppHandle<State>) -> Option<Tray> {
    Tray::new(
        TraySpec::new(APP_ID, "AltPane Rune", tray_icon())
            .tooltip("AltPane Rune  ·  Ctrl+Alt+Space")
            .menu(menu(false)),
        move |ev| match ev {
            TrayEvent::Activate { .. } => me.update(State::summon),
            TrayEvent::Menu(id) => match id.as_str() {
                "quit" => me.update(State::exit),
                "bluetooth" => me.update(|s, tx| {
                    s.show(Scope::All, tx);
                    s.toggle_radio(tx);
                }),
                "pause" => me.update(|s, _| s.toggle_pause()),
                "open" => me.update(State::summon),
                "apps" | "files" | "settings" => me.update(move |s, tx| {
                    s.show(
                        match id.as_str() {
                            "apps" => Scope::Apps,
                            "files" => Scope::Files,
                            _ => Scope::All,
                        },
                        tx,
                    );
                    if id == "settings" {
                        s.show_settings(tx);
                    }
                }),
                _ => {}
            },
            _ => {}
        },
    )
    .ok()
}

fn listen_for_setup(me: AppHandle<State>) -> Option<Arc<OwnedHandle>> {
    use windows_sys::{
        Win32::{
            Foundation::WAIT_OBJECT_0,
            System::Threading::{CreateEventW, INFINITE, WaitForSingleObject},
        },
        core::w,
    };

    let raw = unsafe {
        CreateEventW(
            std::ptr::null(),
            0,
            0,
            w!(r"Local\AltPaneRune.QuitForSetup.v1"),
        )
    };
    if raw.is_null() {
        return None;
    }
    // SAFETY: CreateEventW returned a valid handle owned by this process.
    let event = Arc::new(unsafe { OwnedHandle::from_raw_handle(raw) });
    let waiter = event.clone();
    thread::Builder::new()
        .name("setup-exit".into())
        .stack_size(128 * 1024)
        .spawn(move || {
            if unsafe { WaitForSingleObject(waiter.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0 {
                me.update(State::exit);
            }
        })
        .ok()?;
    // Setup waits for the event to disappear. State::exit can defer quitting
    // until a file operation finishes, so keep it alive for the whole UI loop.
    Some(event)
}

pub fn run(app: App<State>) {
    rune::set_app_id(APP_ID);
    if !rune::single_instance(APP_ID) {
        return;
    }
    let foreground = native::foreground();
    let me = app.handle();
    let _setup_event = listen_for_setup(me.clone());
    let tray = make_tray(me.clone());
    let background = tray.is_some() && std::env::args_os().any(|s| s == "--background");
    let mut prefs = Preferences::load();
    if prefs.on(Setting::Autostart) != startup::enabled() {
        prefs.toggle(Setting::Autostart);
    }
    let ready = me.clone();
    me.place(DisplayTarget::UnderPointer, placement());
    app.keep_running()
        .window_options(options(true).visible(!background))
        .init(move || {
            let callback = me.clone();
            let trigger =
                trigger::Trigger::new(move |ev| callback.update(move |s, tx| s.event(ev, tx))).ok();
            let callback = me.clone();
            let sampler = usage::Sampler::new(move |report| {
                callback.update_if(move |s, _| {
                    if !s.desktop.active {
                        return false;
                    }
                    s.report = report;
                    s.prune();
                    true
                })
            });
            let desktop = Desktop {
                loader: icons::Loader::new(me.clone()),
                item_loader: itemicons::Loader::new(me.clone()),
                search: search::Worker::new(me.clone()),
                me,
                tray,
                trigger,
                sampler,
                paused: false,
                active: !background,
                held: false,
                session: 0,
                folder_probe: None,
                navigation: None,
                pending_opens: 0,
                exit_after_file: false,
                refresh_files: false,
                file_complete: None,
                deferred_error: None,
                notice: None,
                jump: None,
                mirrors: HashMap::new(),
                drag_panel: None,
                dragging: None,
                hovered: None,
            };
            let mut state = State::new(prefs, desktop);
            state.previous = foreground;
            if !background {
                state.load_windows();
            }
            state
        })
        .global_shortcut("ctrl+alt+space", State::summon)
        .on_ready(move |_| {
            ready.update(|s, tx| {
                s.desktop.notice = if s.desktop.tray.is_none() {
                    Some("托盘不可用，收起面板即退出")
                } else if !s.desktop.me.take_shortcut_errors().is_empty() {
                    Some("唤起快捷键被占用，请从托盘打开")
                } else {
                    None
                };
                if let Err(msg) = s.configure() {
                    s.desktop.notice = Some(msg);
                }
                if s.desktop.active {
                    s.sync_monitors();
                    s.request_folders();
                    tx.focus_when_shown("query", false);
                }
            })
        })
        .on_reopen(|s, _, tx| {
            if !s.desktop.active {
                s.show(Scope::All, tx);
            } else {
                s.desktop.me.focus();
            }
            true
        })
        .on_focus(|s, focused, tx| {
            if !focused && s.desktop.active && s.desktop.dragging.is_none() {
                s.dismiss(tx);
            }
        })
        .on_close_request(|s, tx| {
            s.cancel(tx);
            CloseResponse::Defer
        })
        .run();
}
