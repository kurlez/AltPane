#![cfg_attr(
    all(windows, not(test), not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod bluetooth;
mod catalog;
mod commands;
mod files;
mod ime;
mod menu;
mod model;
mod preferences;
mod search;
mod settings;
mod usage;
mod view;

#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod controls;
#[cfg(windows)]
mod dialog;
#[cfg(windows)]
mod drag;
#[cfg(windows)]
mod fileops;
#[cfg(windows)]
mod folders;
#[cfg(any(windows, test))]
mod icons;
#[cfg(windows)]
mod itemicons;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod probe;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod startup;
#[cfg(windows)]
mod trigger;

use catalog::{Item, Kind};
use model::{Entry, Model};
use preferences::{OptionKey as Setting, Preferences};
use rune::{App, AppSpec, Key, KeyEvent, Pixels, TextEdit, Tx};
use std::{collections::HashMap, path::PathBuf, time::Instant};

const VISIBLE: usize = 6;
const SIZE: (f32, f32) = (764., 510.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Minimize,
    Maximize,
    Restore,
    Close,
    EndTask,
    Move,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    All,
    Folders,
    Apps,
    Files,
    Jump,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    List,
    Settings,
    Actions,
    Bluetooth,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    Window(Entry),
    Pair(Entry, Entry),
    Item(Item),
}

struct State {
    model: Model,
    original: Vec<Entry>,
    previous: isize,
    pairs: Vec<(Entry, Entry)>,
    shortcuts: Vec<Entry>,
    items: Vec<Item>,
    recent: Vec<PathBuf>,
    query: TextEdit,
    preedit: Option<String>,
    prefs: Preferences,
    scope: Scope,
    page: Page,
    actions: menu::Menu,
    setting_index: usize,
    bt: bluetooth::Panel,
    file_busy: Option<files::Command>,
    file_feedback: Option<&'static str>,
    resume_file: Option<Item>,
    pending: bool,
    revision: u64,
    screens: HashMap<isize, usize>,
    current_screen: usize,
    screen_count: usize,
    local_only: bool,
    report: usage::Report,
    icons: HashMap<(isize, u32), Pixels>,
    item_icons: HashMap<PathBuf, Pixels>,
    error: Option<&'static str>,
    confirm: Option<(isize, u32, Instant)>,
    wheel: f32,
    last_key: Instant,
    hover_first: Option<usize>,
    #[cfg(all(test, not(windows)))]
    selection: Option<isize>,
    #[cfg(all(test, not(windows)))]
    opened: Option<(Item, bool)>,
    #[cfg(windows)]
    desktop: shell::Desktop,
}

fn search_field() -> TextEdit {
    let mut query = TextEdit::new("");
    query.focused = true;
    query
}

impl State {
    fn new(prefs: Preferences, #[cfg(windows)] desktop: shell::Desktop) -> Self {
        Self {
            model: Model::new(vec![], 0),
            original: vec![],
            previous: 0,
            pairs: vec![],
            shortcuts: vec![],
            items: vec![],
            recent: vec![],
            query: search_field(),
            preedit: None,
            prefs,
            scope: Scope::All,
            page: Page::List,
            actions: Default::default(),
            setting_index: 0,
            bt: Default::default(),
            file_busy: None,
            file_feedback: None,
            resume_file: None,
            pending: false,
            revision: 0,
            screens: Default::default(),
            current_screen: 1,
            screen_count: 1,
            local_only: false,
            report: Default::default(),
            icons: Default::default(),
            item_icons: Default::default(),
            error: None,
            confirm: None,
            wheel: 0.,
            last_key: Instant::now(),
            hover_first: None,
            #[cfg(all(test, not(windows)))]
            selection: None,
            #[cfg(all(test, not(windows)))]
            opened: None,
            #[cfg(windows)]
            desktop,
        }
    }

    fn window_count(&self) -> usize {
        if matches!(self.scope, Scope::All | Scope::Folders) {
            self.model.rows().len()
        } else {
            0
        }
    }
    fn pair_count(&self) -> usize {
        if self.scope == Scope::All
            && self.search_text().is_empty()
            && self.prefs.on(Setting::Pairs)
            && !self.local_only
        {
            self.pairs.len()
        } else {
            0
        }
    }
    fn count(&self) -> usize {
        self.window_count() + self.pair_count() + self.items.len()
    }

    fn pick(&self, i: usize) -> Option<Pick> {
        let n = self.window_count();
        if i < n {
            return self.model.rows().nth(i).cloned().map(Pick::Window);
        }
        if i < n + self.pair_count() {
            let (a, b) = &self.pairs[i - n];
            return Some(Pick::Pair(a.clone(), b.clone()));
        }
        self.items
            .get(i - n - self.pair_count())
            .cloned()
            .map(Pick::Item)
    }

    fn selected(&self) -> Option<Pick> {
        if self.model.index() < self.window_count() {
            return self.model.selected().cloned().map(Pick::Window);
        }
        self.pick(self.model.index())
    }
    fn visible(&self) -> std::ops::Range<usize> {
        let count = self.count();
        let index = self.model.index();
        let first = self
            .hover_first
            .filter(|&start| (start..start + VISIBLE).contains(&index))
            .unwrap_or_else(|| index.saturating_sub(VISIBLE / 2))
            .min(count.saturating_sub(VISIBLE));
        first..(first + VISIBLE).min(count)
    }
    fn find(&self, old: &Pick) -> Option<usize> {
        match old {
            Pick::Window(e) if self.window_count() > 0 => self
                .model
                .rows()
                .position(|r| r.hwnd == e.hwnd && r.pid == e.pid),
            Pick::Item(item) => self
                .items
                .iter()
                .position(|i| i.path == item.path)
                .map(|i| i + self.window_count() + self.pair_count()),
            Pick::Pair(a, b) if self.pair_count() > 0 => self
                .pairs
                .iter()
                .position(|(x, y)| a.hwnd == x.hwnd && b.hwnd == y.hwnd)
                .map(|i| i + self.window_count()),
            _ => None,
        }
    }
    fn restore_selection(&mut self, pick: Option<Pick>) {
        if let Some(old) = pick
            && let Some(i) = self.find(&old)
        {
            self.model.select(i);
        } else if self.model.index() >= self.count() {
            self.model.select(self.count().saturating_sub(1));
        }
        self.update_list();
    }
    fn update_list(&mut self) {
        #[cfg(windows)]
        {
            let mut tasks = vec![];
            let mut items = vec![];
            for i in self.visible() {
                match self.pick(i) {
                    Some(Pick::Window(e)) => tasks.push(e),
                    Some(Pick::Pair(a, b)) => tasks.extend([a, b]),
                    Some(Pick::Item(item)) if item.kind != Kind::Folder => items.push(item),
                    _ => {}
                }
            }
            if self.sidebar() {
                tasks.extend(self.shortcuts.iter().cloned());
            }
            self.desktop
                .loader
                .request(tasks.iter().filter(|e| !e.folder), &mut self.icons);
            self.desktop.item_loader.request(&items);
        }
    }

    #[cfg(any(windows, test))]
    fn prefer_alt_tab(&mut self, target: (isize, u32)) {
        if self.prefs.sort != preferences::Sort::Recent
            || !self.prefs.on(Setting::SmartTab)
            || self.scope != Scope::All
            || !self.search_text().is_empty()
        {
            return;
        }
        let Some(default) = self.model.selected() else {
            return;
        };
        let priority = |e: &Entry| self.prefs.priority.get(&e.process.to_lowercase()).copied();
        let tier = priority(default);
        if tier == Some(preferences::Priority::Rare) {
            return;
        }
        let position = self.model.rows().position(|e| {
            (e.hwnd, e.pid) == target && e.hwnd != self.previous && priority(e) == tier
        });
        if let Some(position) = position
            && position > self.model.index()
        {
            self.model.promote(position);
            self.update_list();
        }
    }

    fn organize(&mut self) {
        let rows = self.prefs.ordered(&self.original, &self.report);
        self.shortcuts = self.prefs.frequent(&self.original, &self.report.minutes);
        let paths = std::mem::take(&mut self.model.paths);
        let codes = std::mem::take(&mut self.model.codes);
        let mut model = Model::new(rows, self.previous);
        if !codes.is_empty() {
            model.codes = codes;
        }
        model.update_paths(paths);
        self.model = model;
        self.filter();
    }
    fn filter(&mut self) {
        self.hover_first = None;
        self.model.folders_only = self.scope == Scope::Folders;
        self.model.screen_filter = self.local_only.then(|| {
            self.screens
                .iter()
                .filter_map(|(&hwnd, &id)| (id == self.current_screen).then_some(hwnd))
                .collect()
        });
        if matches!(self.scope, Scope::All | Scope::Folders) {
            self.model
                .filter(self.preedit.as_deref().unwrap_or(&self.query.text));
        } else {
            self.model.select(0);
        }
    }

    fn jump_rows(&self) -> Vec<Item> {
        if self.scope != Scope::Jump {
            return vec![];
        }
        let q = self.search_text().to_lowercase();
        let terms: Vec<_> = q.split_whitespace().collect();
        let path = PathBuf::from(self.search_text().trim().trim_matches('"'));
        let typed = path.is_absolute().then(|| search::folder(path));
        let folders = self
            .recent
            .iter()
            .filter(|p| {
                terms.is_empty()
                    || model::Matcher::new(&p.to_string_lossy())
                        .rank(&terms)
                        .is_some()
            })
            .take(64)
            .cloned()
            .map(search::folder);
        search::combine(typed.into_iter().collect(), folders.collect())
    }

    fn receive(&mut self, id: u64, items: Vec<Item>, done: bool) -> bool {
        if self.revision != id {
            return false;
        }
        let previous = self.selected();
        self.items = search::combine(self.jump_rows(), items);
        self.pending = !done;
        // The app results can arrive before the cancelled file action's
        // target. Only the final batch can restore the file by path.
        let resume = if done {
            self.resume_file.take().map(Pick::Item)
        } else {
            None
        };
        self.restore_selection(resume.filter(|p| self.find(p).is_some()).or(previous));
        true
    }

    fn search(&mut self, _: &mut Tx) {
        self.preedit = ime::preview(&self.query);
        self.actions = Default::default();
        self.resume_file = None;
        self.file_feedback = None;
        self.last_key = Instant::now();
        self.page = Page::List;
        self.error = None;
        self.confirm = None;
        self.wheel = 0.;
        self.filter();
        self.revision = self.revision.wrapping_add(1);
        self.items = self.jump_rows();
        let req = search::Request {
            scope: self.scope,
            query: self.search_text().to_owned(),
            apps: self.prefs.on(Setting::Apps),
            files: self.prefs.on(Setting::Files),
            // Keep uncommitted composition in-process.
            everything: self.preedit.is_none() && self.prefs.on(Setting::Everything),
        };
        self.pending = req.wants_apps() || req.files_query().is_some();
        #[cfg(windows)]
        if !self.desktop.search.submit(
            self.revision,
            self.pending.then_some(req),
            std::mem::take(&mut self.desktop.refresh_files),
        ) && self.pending
        {
            self.pending = false;
            self.error = Some("搜索服务不可用");
        }
        #[cfg(not(windows))]
        if self.pending {
            self.receive(self.revision, search::preview(&req), true);
        }
        self.update_list();
    }
    fn select(&mut self, i: usize) {
        self.resume_file = None;
        self.file_feedback = None;
        if i >= self.count() {
            return;
        }
        self.model.select(i);
        self.hover_first = None;
        self.last_key = Instant::now();
        self.error = None;
        self.confirm = None;
        self.update_list();
    }
    // Keep the same row under the pointer for a click or drag hover.
    fn hover(&mut self, i: usize) {
        if self.visible().contains(&i) && i != self.model.index() {
            self.resume_file = None;
            self.file_feedback = None;
            self.hover_first = Some(self.visible().start);
            self.model.select(i);
            self.confirm = None;
            self.error = None;
        }
    }
    fn step(&mut self, by: i32, wrap: bool) {
        self.resume_file = None;
        self.file_feedback = None;
        let count = self.count();
        // After a hover the selection can be anywhere in the viewport.
        // Recentering it on the next notch can scroll several rows backwards.
        self.hover_first = self
            .hover_first
            .filter(|_| !wrap && matches!(by, -1 | 1))
            .map(|_| {
                self.visible()
                    .start
                    .saturating_add_signed(by as isize)
                    .min(count.saturating_sub(VISIBLE))
            });
        self.model.advance(by, count, wrap);
        self.confirm = None;
        self.error = None;
        self.last_key = Instant::now();
        self.update_list();
    }
    fn set_scope(&mut self, scope: Scope, tx: &mut Tx) {
        if self.scope == Scope::Jump {
            return;
        }
        self.scope = scope;
        self.search(tx);
        #[cfg(windows)]
        if matches!(scope, Scope::All | Scope::Folders) {
            self.request_folders();
        }
        tx.focus_when_shown("query", false);
    }
    fn toggle_folders(&mut self, tx: &mut Tx) {
        self.set_scope(
            if self.scope == Scope::Folders {
                Scope::All
            } else {
                Scope::Folders
            },
            tx,
        );
    }
    fn running_app(&self, item: &Item) -> Option<&Entry> {
        if item.kind != Kind::App {
            return None;
        }
        // Only associate an unambiguous executable or shortcut name.
        let name = item.path.file_stem()?.to_str()?;
        self.model.entries().iter().find(|e| {
            e.process.eq_ignore_ascii_case(name) || e.process.eq_ignore_ascii_case(&item.title)
        })
    }

    fn notice(&self) -> Option<&'static str> {
        if self.error.is_some() {
            return self.error;
        }
        #[cfg(windows)]
        if let Some(note) = self.desktop.notice {
            return Some(note);
        }
        None
    }
}

fn app() -> App<State> {
    rune::text::add_static_font(include_bytes!("../assets/AltPaneUI.otf"));
    App::new(AppSpec {
        families: ("Inter, AltPane UI", "ui-monospace"),
        on_key: Some(State::key),
        poll: Some(State::poll_preedit),
        #[cfg(all(not(windows), feature = "preview"))]
        scenes: &[
            ("icons", |s| {
                // A distinctive bitmap on every row, including Explorer. The
                // latter must still use its folder drawing (tools/check_icons.py).
                let pixels = Pixels::from_rgba(32, 32, [240, 35, 193, 255].repeat(32 * 32));
                for e in &s.original {
                    s.icons.insert((e.hwnd, e.pid), pixels.clone());
                }
            }),
            ("folders", |s| {
                s.scope = Scope::Folders;
                s.filter();
            }),
        ],
        ..AppSpec::new("AltPane Rune", SIZE, init, view::panel)
    })
}
fn main() {
    #[cfg(windows)]
    {
        if folders::helper() || itemicons::helper() || bluetooth::helper() {
            return;
        }
        rune::set_app_icon_resource(1);
        shell::run(app());
    }
    #[cfg(not(windows))]
    app().run();
}
#[cfg(windows)]
fn init() -> State {
    unreachable!("The Windows shell installs the state factory before launch")
}
// No native calls, shortcuts or tray in the portable renderer test harness.
#[cfg(not(windows))]
fn init() -> State {
    let entries = [
        ("main.rs — AltPane — Visual Studio Code", "Code", false),
        ("下载", "explorer", false),
        ("Rune · Desktop toolkit — Microsoft Edge", "msedge", false),
        ("PowerShell", "WindowsTerminal", false),
        ("项目计划.xlsx", "EXCEL", true),
        ("设计笔记.txt", "Notepad", false),
        ("文档", "explorer", false),
        ("设置", "SystemSettings", false),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (title, process, minimized))| Entry {
        hwnd: i as isize + 1,
        pid: i as u32 + 10,
        title: title.into(),
        process: process.into(),
        folder: process == "explorer",
        minimized,
    })
    .collect();

    let mut state = State::new(Preferences::default());
    state.original = entries;
    state.previous = 1;
    state.report = usage::Report {
        cpu: 12.,
        ram: 46.,
        ..Default::default()
    };
    let sampler = usage::Sampler::new(|_| {});
    state.report.minutes = sampler.minutes();
    sampler.watch(&state.original);
    for (i, e) in state.original.iter().enumerate() {
        state.report.processes.insert(
            e.pid,
            usage::Load {
                cpu: [4.8, 0.2, 9.3, 0.1, 0.8, 0., 0.1, 0.][i],
                mb: [628, 94, 1260, 65, 298, 22, 94, 44][i],
            },
        );
    }
    state
        .model
        .paths
        .insert(2, r"C:\Users\Alex\Downloads".into());
    state.organize();
    state
}

#[cfg(all(test, not(windows), feature = "preview"))]
mod ui_tests;
