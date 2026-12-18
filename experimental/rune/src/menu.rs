//! Both the menu view and its keyboard handler use this same ordered list.
//! Capture a target when the menu opens. A late search response must never
//! redirect an action to whatever now happens to occupy that result index.
use crate::{files::Command, preferences::Priority, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Open,
    File(Command),
    Reveal,
    Elevate,
    Window(Action),
    Prioritize(Option<Priority>),
    Stay,
}

use Choice::*;

const FILE: &[Choice] = &[
    Open,
    File(Command::Copy),
    File(Command::Cut),
    File(Command::Path),
    File(Command::CopyTo),
    File(Command::MoveTo),
    Reveal,
];
const APP: &[Choice] = &[Open, Elevate, Reveal];
const WINDOW: &[Choice] = &[
    Open,
    Window(Action::Minimize),
    Window(Action::Maximize),
    Window(Action::Restore),
    Window(Action::Move),
    Window(Action::Close),
    Stay,
    Prioritize(Some(Priority::Pin)),
    Prioritize(Some(Priority::Rare)),
    Prioritize(None),
    Window(Action::EndTask),
];
pub const COLUMN: usize = 6;

impl Choice {
    pub fn label(self, confirm: bool) -> (&'static str, &'static str) {
        match self {
            Open => ("打开", ""),
            File(c) => (c.label(), c.shortcut()),
            Reveal => ("在资源管理器中显示", ""),
            Elevate => ("以管理员身份运行", "Ctrl+Shift+Enter"),
            Window(Action::Minimize) => ("最小化", "Ctrl+M"),
            Window(Action::Maximize) => ("最大化", "Ctrl+Shift+M"),
            Window(Action::Restore) => ("还原", "Ctrl+R"),
            Window(Action::Move) => ("移至此屏", ""),
            Window(Action::Close) => ("关闭窗口", "Del"),
            Window(Action::EndTask) if confirm => ("确认结束进程", "Ctrl+Enter"),
            Window(Action::EndTask) => ("结束进程", "Shift+Del"),
            Prioritize(Some(Priority::Pin)) => ("固定应用", "Ctrl+Shift+P"),
            Prioritize(Some(Priority::Rare)) => ("设为不常用", "Ctrl+Shift+B"),
            Prioritize(None) => ("恢复默认排序", "Ctrl+Shift+U"),
            Stay => ("切换但不移动", "Shift+Enter"),
        }
    }
    pub fn key(self) -> String {
        match self {
            File(c) => format!("file-{c:?}"),
            Window(a) => format!("action-{a:?}"),
            _ => format!("menu-{self:?}"),
        }
    }
}

impl Pick {
    pub fn file_result(&self) -> bool {
        matches!(self, Self::Item(i) if i.kind != Kind::App)
    }
}

#[derive(Default)]
pub struct Menu {
    pub target: Option<Pick>,
    pub cursor: usize,
}

impl Menu {
    pub fn items(&self) -> &'static [Choice] {
        match &self.target {
            Some(Pick::Window(_)) => WINDOW,
            Some(Pick::Pair(..)) => &[Open],
            Some(Pick::Item(i)) if i.kind == Kind::App => APP,
            Some(Pick::Item(_)) => FILE,
            None => &[],
        }
    }
    pub fn split(&self) -> bool {
        matches!(self.target, Some(Pick::Window(_)))
    }
}

impl State {
    pub fn menu(&mut self, i: usize, tx: &mut Tx) {
        if self.scope == Scope::Jump || self.page != Page::List {
            return;
        }
        let Some(target) = self.pick(i) else { return };
        let first = self.visible().start;
        self.select(i);
        self.hover_first = Some(first);
        self.actions = Menu {
            target: Some(target),
            cursor: 0,
        };
        self.page = Page::Actions;
        self.wheel = 0.;
        tx.focus_when_shown("actions-page", false);
    }

    pub fn valid_menu(&self) -> bool {
        self.page == Page::Actions
            && self.actions.target.is_some()
            && self.actions.target == self.selected()
    }

    pub fn focus_action(&mut self, i: usize) {
        if i < self.actions.items().len() && i != self.actions.cursor {
            self.actions.cursor = i;
            self.confirm = None;
            self.error = None;
        }
    }

    pub fn run_choice(&mut self, choice: Choice, tx: &mut Tx) {
        if !self.valid_menu() || !self.actions.items().contains(&choice) {
            return;
        }
        let Some(pick) = self.selected() else { return };
        match choice {
            File(c) => {
                if let Pick::Item(i) = pick {
                    self.do_file(&i, c, tx)
                }
            }
            Window(a) => self.action(a, tx),
            Prioritize(p) => self.priority(p, tx),
            Open | Stay | Elevate | Reveal => self.activate(
                pick,
                choice == Stay,
                choice == Elevate,
                choice == Reveal,
                tx,
            ),
        }
    }

    pub fn menu_key(&mut self, ev: &KeyEvent, tx: &mut Tx) {
        let i = self.actions.cursor;
        let entries = self.actions.items();
        let n = entries.len();
        let mods = ev.mods;
        if matches!(ev.key, Key::Left) && (!self.actions.split() || i < COLUMN) {
            self.escape(tx);
            return;
        }
        if !self.valid_menu() || i >= n {
            return;
        }
        match ev.key {
            Key::Up | Key::Tab if ev.key == Key::Up || mods.shift => {
                self.focus_action((i + n - 1) % n)
            }
            Key::Down | Key::Tab => self.focus_action((i + 1) % n),
            Key::Right if self.actions.split() && i < COLUMN => {
                self.focus_action((i + COLUMN).min(n - 1))
            }
            Key::Left => self.focus_action(i - COLUMN),
            Key::Home | Key::PageUp => self.focus_action(0),
            Key::End | Key::PageDown => self.focus_action(n - 1),
            _ if tx.key_repeat() => (),
            Key::Enter if self.confirm.is_some() => {
                if mods.ctrl && !mods.shift {
                    self.run_choice(Window(Action::EndTask), tx);
                }
            }
            Key::Enter if mods.shift && mods.ctrl => self.run_choice(Elevate, tx),
            Key::Enter if mods.shift => self.run_choice(Stay, tx),
            Key::Enter => self.run_choice(entries[i], tx),
            Key::Text(ref t) if t == " " && self.confirm.is_none() && entries[i] != Open => {
                self.run_choice(entries[i], tx)
            }
            Key::Command('c' | 'x' | 'm') if self.file_key(ev, tx) => (),
            Key::Command('m') => self.run_choice(
                Window(if mods.shift {
                    Action::Maximize
                } else {
                    Action::Minimize
                }),
                tx,
            ),
            Key::Command('r') => self.run_choice(Window(Action::Restore), tx),
            Key::Command('p') if mods.shift => self.run_choice(Prioritize(Some(Priority::Pin)), tx),
            Key::Command('b') if mods.shift => {
                self.run_choice(Prioritize(Some(Priority::Rare)), tx)
            }
            Key::Command('u') if mods.shift => self.run_choice(Prioritize(None), tx),
            Key::Delete if mods.shift && self.confirm.is_none() => {
                self.run_choice(Window(Action::EndTask), tx)
            }
            Key::Delete if !mods.shift => self.run_choice(Window(Action::Close), tx),
            _ => (),
        }
    }
}
