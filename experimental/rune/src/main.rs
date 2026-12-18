#![cfg_attr(
    all(windows, not(test), not(debug_assertions)),
    windows_subsystem = "windows"
)]

#[cfg(any(windows, test))]
mod icons;
mod model;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod shell;
mod view;

use model::{Entry, Model};
use rune::{App, AppSpec, Key, KeyEvent, Pixels, TextEdit, Tx};
use std::collections::HashMap;

const VISIBLE: usize = 6;
const SIZE: (f32, f32) = (612.0, 466.0);

struct State {
    model: Model,
    query: TextEdit,
    icons: HashMap<(isize, u32), Pixels>,
    error: Option<&'static str>,
    wheel: f32,
    #[cfg(all(test, not(windows)))]
    selection: Option<isize>,
    #[cfg(windows)]
    me: rune::AppHandle<State>,
    #[cfg(windows)]
    loader: icons::Loader,
    #[cfg(windows)]
    resident: bool,
    #[cfg(windows)]
    shortcut_failed: bool,
}

fn visible(model: &Model) -> impl Iterator<Item = (usize, &Entry)> + Clone {
    let len = model.rows().len();
    let start = model
        .index()
        .saturating_sub(VISIBLE / 2)
        .min(len.saturating_sub(VISIBLE));
    model.rows().enumerate().skip(start).take(VISIBLE)
}

fn search_field() -> TextEdit {
    let mut query = TextEdit::new("");
    query.focused = true;
    query
}

impl State {
    fn update_list(&mut self) {
        self.error = None;
        #[cfg(windows)]
        self.loader.request(visible(&self.model).map(|(_, e)| e));
    }

    fn search(&mut self, _: &mut Tx) {
        self.model.filter(&self.query.text);
        self.wheel = 0.0;
        self.update_list();
    }

    fn step(&mut self, by: i32) {
        self.model.step(by);
        self.update_list();
    }

    fn toggle_folders(&mut self, tx: &mut Tx) {
        self.model.folders_only = !self.model.folders_only;
        self.search(tx);
        tx.focus_when_shown("query", false);
    }

    fn refresh(&mut self, tx: &mut Tx) {
        #[cfg(windows)]
        {
            self.loader.reset();
            self.icons.clear();
            let scope = self.model.folders_only;
            self.model = Model::new(native::snapshot(), 0);
            self.model.folders_only = scope;
        }
        self.search(tx);
        tx.focus_when_shown("query", false);
    }

    fn dismiss(&mut self, tx: &mut Tx) {
        #[cfg(windows)]
        if self.resident {
            self.loader.reset();
            self.icons.clear();
            self.model = Model::new(Vec::new(), 0);
            self.query = search_field();
            self.me.hide();
            return;
        }
        tx.quit();
    }

    fn escape(&mut self, tx: &mut Tx) {
        if self.query.text.is_empty() {
            self.dismiss(tx);
        } else {
            self.query = search_field();
            self.search(tx);
            tx.focus_when_shown("query", false);
        }
    }

    fn switch_to(&mut self, entry: &Entry, tx: &mut Tx) {
        #[cfg(windows)]
        if !native::activate(entry) {
            self.refresh(tx);
            self.error = Some("无法切换，窗口列表已刷新");
            return;
        }
        #[cfg(not(windows))]
        eprintln!("Preview selection: {}", entry.title);
        #[cfg(all(test, not(windows)))]
        {
            self.selection = Some(entry.hwnd);
        }
        self.dismiss(tx);
    }

    fn submit(&mut self, tx: &mut Tx) {
        if let Some(entry) = self.model.selected().cloned() {
            self.switch_to(&entry, tx);
        }
    }

    fn key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        match ev.key {
            Key::Up => self.step(-1),
            Key::Down => self.step(1),
            Key::Tab => self.step(if ev.mods.shift { -1 } else { 1 }),
            Key::PageDown => {
                let remaining = self
                    .model
                    .rows()
                    .len()
                    .saturating_sub(self.model.index() + 1);
                self.step(remaining.min(VISIBLE) as i32);
            }
            Key::PageUp => self.step(-(self.model.index().min(VISIBLE) as i32)),
            Key::Escape => self.escape(tx),
            Key::Function(5) => self.refresh(tx),
            Key::Command('e') => self.toggle_folders(tx),
            Key::Command('q') => tx.quit(),
            _ => return false,
        }
        true
    }

    fn notice(&self) -> Option<&'static str> {
        #[cfg(windows)]
        if self.error.is_none() {
            if !self.resident {
                return Some("托盘不可用，关闭面板即退出");
            }
            if self.shortcut_failed {
                return Some("快捷键不可用，请从托盘打开");
            }
        }
        self.error
    }
}

fn app() -> App<State> {
    // Keep labels legible even before system CJK fonts have loaded.
    rune::text::add_static_font(include_bytes!("../assets/AltPaneUI.otf"));
    App::new(AppSpec {
        families: ("Inter, AltPane UI", "ui-monospace"),
        on_key: Some(State::key),
        ..AppSpec::new("AltPane Rune", SIZE, init, view::panel)
    })
}

fn main() {
    #[cfg(windows)]
    shell::run(app());
    #[cfg(not(windows))]
    app().run();
}

#[cfg(windows)]
fn init() -> State {
    unreachable!("shell::run installs the native state factory before starting Rune")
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
    State {
        model: Model::new(entries, 1),
        query: search_field(),
        icons: HashMap::new(),
        error: None,
        wheel: 0.0,
        #[cfg(test)]
        selection: None,
    }
}

#[cfg(all(test, not(windows), feature = "preview"))]
mod tests {
    use super::*;
    use rune::{Env, Mods, Runtime};

    fn start() -> Runtime<State> {
        let mut ui = app().headless_runtime(SIZE, Env::new(true, 1.0));
        ui.frame(0.0);
        ui
    }

    fn press(ui: &mut Runtime<State>, key: Key) {
        ui.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        ui.frame(1.0 / 60.0);
    }

    #[test]
    fn type_search_clear_and_move_selection() {
        let mut ui = start();
        assert_eq!(ui.state.model.index(), 1);
        press(&mut ui, Key::Text("xz explorer".into()));
        assert_eq!(ui.state.model.rows().len(), 1);
        assert_eq!(ui.state.model.selected().unwrap().title, "下载");
        press(&mut ui, Key::Escape);
        assert!(ui.state.query.text.is_empty());
        assert_eq!(ui.state.model.index(), 1);
        press(&mut ui, Key::Tab);
        assert_eq!(ui.state.model.index(), 2);
        ui.key(KeyEvent {
            key: Key::Tab,
            mods: Mods {
                shift: true,
                ..Default::default()
            },
        });
        ui.frame(1.0 / 60.0);
        assert_eq!(ui.state.model.index(), 1);
        press(&mut ui, Key::Up);
        press(&mut ui, Key::Up);
        assert_eq!(ui.state.model.index(), 7);
        assert!(ui.find("window-8-17").is_some());
        assert!(ui.find("window-1-10").is_none());
        press(&mut ui, Key::Down);
        assert_eq!(ui.state.model.index(), 0);
        assert!(ui.find("window-1-10").is_some());
    }

    #[test]
    fn enter_ignores_empty_results_and_commits_selection() {
        let mut ui = start();
        press(&mut ui, Key::Text("no matches here".into()));
        assert_eq!(ui.state.model.rows().len(), 0);
        press(&mut ui, Key::Enter);
        assert_eq!(ui.state.selection, None);
        press(&mut ui, Key::Escape);
        press(&mut ui, Key::PageDown);
        assert_eq!(ui.state.model.index(), 7);
        press(&mut ui, Key::Enter);
        assert_eq!(ui.state.selection, Some(8));
    }

    #[test]
    fn folder_mode_keeps_query_and_focus_after_refresh() {
        let mut ui = start();
        ui.key(KeyEvent {
            key: Key::Command('e'),
            mods: Mods {
                cmd: true,
                ctrl: true,
                ..Default::default()
            },
        });
        ui.frame(1.0 / 60.0);
        assert!(ui.state.model.folders_only);
        assert_eq!(ui.state.model.rows().len(), 2);
        press(&mut ui, Key::Text("wd".into()));
        assert_eq!(ui.state.model.selected().unwrap().title, "文档");
        ui.click("refresh");
        ui.frame(1.0 / 60.0);
        assert_eq!(ui.state.model.rows().len(), 1);
        ui.click("folders");
        ui.frame(1.0 / 60.0);
        assert!(!ui.state.model.folders_only);
        assert_eq!(ui.state.query.text, "wd");
        press(&mut ui, Key::Escape);
        press(&mut ui, Key::Text("Edge".into()));
        assert_eq!(ui.state.model.selected().unwrap().process, "msedge");
    }

    #[test]
    fn mouse_activates_the_visible_row_even_if_another_is_selected() {
        let mut ui = start();
        press(&mut ui, Key::Text("explorer".into()));
        assert_eq!(ui.state.model.rows().len(), 2);
        ui.click("window-7-16");
        ui.frame(1.0 / 60.0);
        assert_eq!(ui.state.selection, Some(7));
    }
}
