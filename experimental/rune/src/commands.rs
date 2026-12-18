use super::*;
use preferences::{Priority, Sort};
use std::time::Duration;

impl State {
    pub fn exit(&mut self, tx: &mut Tx) {
        #[cfg(windows)]
        if self.file_busy.is_some() {
            self.desktop.exit_after_file = true;
            self.hide();
            return;
        }
        tx.quit();
    }
    pub fn show_settings(&mut self, tx: &mut Tx) {
        if self.scope == Scope::Jump {
            return;
        }
        self.page = if self.page == Page::Settings {
            Page::List
        } else {
            Page::Settings
        };
        self.error = None;
        self.confirm = None;
        if self.page == Page::List {
            tx.focus_when_shown("query", false);
        }
    }
    pub fn save(&mut self) {
        #[cfg(windows)]
        if self.prefs.save().is_err() {
            self.error = Some("设置无法写入，下次启动将恢复旧值");
        }
    }
    pub fn toggle(&mut self, key: Setting, tx: &mut Tx) {
        self.error = None;
        self.prefs.toggle(key);
        #[cfg(windows)]
        if let Err(msg) = self.apply_option(key) {
            self.prefs.toggle(key);
            self.error = Some(msg);
            return;
        }
        self.save();
        if matches!(
            key,
            Setting::Apps
                | Setting::Files
                | Setting::Everything
                | Setting::Pairs
                | Setting::Sidebar
        ) {
            if (self.scope == Scope::Apps && !self.prefs.on(Setting::Apps))
                || (self.scope == Scope::Files && !self.prefs.on(Setting::Files))
            {
                self.scope = Scope::All
            }
            self.search(tx);
            self.page = Page::Settings;
        }
    }
    pub fn priority(&mut self, priority: Option<Priority>, tx: &mut Tx) {
        let Some(pick @ Pick::Window(_)) = self.selected() else {
            return;
        };
        let Pick::Window(entry) = &pick else { return };
        let key = entry.process.to_lowercase();
        if let Some(p) = priority {
            self.prefs.priority.insert(key, p);
        } else {
            self.prefs.priority.remove(&key);
        }
        self.page = Page::List;
        self.confirm = None;
        self.organize();
        self.restore_selection(Some(pick));
        self.save();
        tx.focus_when_shown("query", false);
    }
    pub fn next_sort(&mut self, tx: &mut Tx) {
        let old = self.selected();
        let i = Sort::ALL
            .iter()
            .position(|s| *s == self.prefs.sort)
            .unwrap_or(0);
        self.prefs.sort = Sort::ALL[(i + 1) % Sort::ALL.len()];
        self.organize();
        self.restore_selection(old);
        self.save();
        tx.focus_when_shown("query", false);
    }
    pub fn toggle_local(&mut self, tx: &mut Tx) {
        if self.screen_count > 1 && matches!(self.scope, Scope::All | Scope::Folders) {
            let old = self.selected();
            self.local_only = !self.local_only;
            self.filter();
            self.restore_selection(old);
            tx.focus_when_shown("query", false);
        }
    }
    pub fn menu(&mut self, i: usize, tx: &mut Tx) {
        if self.scope == Scope::Jump || self.pick(i).is_none() {
            return;
        }
        self.select(i);
        self.page = Page::Actions;
        tx.focus_when_shown("query", false);
    }
    pub fn refresh(&mut self, tx: &mut Tx) {
        let old = self.selected();
        #[cfg(windows)]
        self.reload();
        self.search(tx);
        self.restore_selection(old);
        tx.focus_when_shown("query", false);
    }
    pub fn cancel(&mut self, tx: &mut Tx) {
        #[cfg(windows)]
        self.restore_foreground();
        self.dismiss(tx);
    }
    pub fn dismiss(&mut self, tx: &mut Tx) {
        #[cfg(windows)]
        if self.desktop.tray.is_some() || self.desktop.pending_opens != 0 {
            self.hide();
            return;
        }
        tx.quit();
    }
    pub fn escape(&mut self, tx: &mut Tx) {
        self.error = None;
        if self.page != Page::List || self.confirm.is_some() {
            self.page = Page::List;
            self.confirm = None;
        } else if !self.query.text.is_empty() {
            self.query = search_field();
            self.search(tx);
        } else {
            self.cancel(tx);
            return;
        }
        tx.focus_when_shown("query", false);
    }

    pub fn action(&mut self, action: Action, tx: &mut Tx) {
        let Some(Pick::Window(entry)) = self.selected() else {
            return;
        };
        if action == Action::EndTask
            && !self.confirm.is_some_and(|(hwnd, pid, time)| {
                hwnd == entry.hwnd && pid == entry.pid && time.elapsed() < Duration::from_secs(4)
            })
        {
            self.confirm = Some((entry.hwnd, entry.pid, Instant::now()));
            self.page = Page::Actions;
            self.error = Some("可能丢失未保存的工作。4 秒内按 Ctrl+Enter 或点击确认结束进程");
            return;
        }
        self.confirm = None;
        self.page = Page::List;
        self.error = None;
        #[cfg(windows)]
        if !controls::perform(&entry, action) {
            self.error = Some("操作未执行，窗口已关闭、受保护或权限不足");
        } else {
            self.after_action(&entry, action);
        }
        tx.focus_when_shown("query", false);
    }
    pub fn activate(&mut self, pick: Pick, stay: bool, elevate: bool, reveal: bool, tx: &mut Tx) {
        #[cfg(windows)]
        {
            match self.activate_native(&pick, stay, elevate, reveal) {
                Ok(()) => self.dismiss(tx),
                Err(msg) => {
                    if !matches!(pick, Pick::Item(_)) {
                        self.refresh(tx);
                    }
                    self.error = Some(msg);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (stay, elevate, reveal);
            #[cfg(test)]
            {
                self.selection = match &pick {
                    Pick::Window(e) | Pick::Pair(e, _) => Some(e.hwnd),
                    _ => None,
                };
            }
            if let Pick::Item(item) = pick {
                if reveal {
                    catalog::reveal(&item);
                } else {
                    catalog::open(&item, elevate);
                }
            }
            self.dismiss(tx);
        }
    }
    pub fn submit(&mut self, tx: &mut Tx) {
        if self.page == Page::Settings || self.query.is_composing() {
            return;
        }
        if let Some(pick) = self.selected() {
            self.activate(
                pick,
                tx.mods().shift,
                tx.mods().ctrl && tx.mods().shift,
                false,
                tx,
            );
        }
    }
    pub(super) fn key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.page == Page::Bluetooth {
            return self.bt_key(ev, tx);
        }
        if self.query.preedit().is_some_and(|(s, _)| !s.is_empty()) {
            return false;
        }
        let mods = ev.mods;
        let blank = self.query.text.is_empty();
        match ev.key {
            Key::Command('q') => self.exit(tx),
            Key::Escape => self.escape(tx),
            Key::Command(',') => self.show_settings(tx),
            _ if self.page == Page::Settings => return false,
            Key::Command('b') if !mods.shift => self.toggle_radio(tx),
            Key::Command('c' | 'x' | 'm') if self.file_key(ev, tx) => {}
            Key::Command('e') => self.toggle_folders(tx),
            Key::Command('f') => {
                self.page = Page::List;
                self.query.anchor = 0;
                self.query.focus = self.query.text.len();
                tx.focus("query", false);
            }
            Key::Command('d') if mods.shift => self.toggle_local(tx),
            Key::Command('p') if mods.shift => self.priority(Some(Priority::Pin), tx),
            Key::Command('b') if mods.shift => self.priority(Some(Priority::Rare), tx),
            Key::Command('u') if mods.shift => self.priority(None, tx),
            Key::Command('m') => self.action(
                if mods.shift {
                    Action::Maximize
                } else {
                    Action::Minimize
                },
                tx,
            ),
            Key::Command('r') => self.action(Action::Restore, tx),
            Key::Command(c @ '0'..='9') => {
                let index = (c as usize - '0' as usize + 9) % 10;
                if let Some(pick) = self.pick(index) {
                    self.activate(pick, false, false, false, tx)
                }
            }
            // A held Shift+Delete can auto-repeat. Confirmation requires a
            // different chord or an explicit click and the same HWND and PID.
            Key::Delete if mods.shift => {
                if self.confirm.is_none() {
                    self.action(Action::EndTask, tx);
                }
            }
            Key::Enter if self.confirm.is_some() && mods.ctrl && !mods.shift => {
                self.action(Action::EndTask, tx)
            }
            Key::Delete if blank || self.page == Page::Actions => self.action(Action::Close, tx),
            Key::Enter if mods.shift || mods.ctrl || mods.cmd => {
                if let Some(pick) = self.selected() {
                    self.activate(
                        pick,
                        mods.shift,
                        mods.shift && (mods.ctrl || mods.cmd),
                        false,
                        tx,
                    );
                }
            }
            Key::Enter => self.submit(tx),
            Key::Text(ref s) if s == " " && blank => self.submit(tx),
            Key::Right
                if self.query.anchor == self.query.focus
                    && self.query.focus == self.query.text.len() =>
            {
                self.menu(self.model.index(), tx)
            }
            Key::Left if self.page == Page::Actions => self.escape(tx),
            Key::Up => self.step(-1, false),
            Key::Down => self.step(1, false),
            Key::Tab => self.step(if mods.shift { -1 } else { 1 }, true),
            Key::Home if blank => self.select(0),
            Key::End if blank => self.select(self.count().saturating_sub(1)),
            Key::PageDown => self.step(VISIBLE as i32, false),
            Key::PageUp => self.step(-(VISIBLE as i32), false),
            Key::Function(5) if mods.ctrl || !self.sidebar() || self.shortcuts.len() < 5 => {
                self.refresh(tx)
            }
            Key::Function(n @ 1..=8) if self.sidebar() => {
                if let Some(entry) = self.shortcuts.get(n as usize - 1).cloned() {
                    self.activate(Pick::Window(entry), false, false, false, tx);
                }
            }
            _ => return false,
        }
        true
    }
    pub fn sidebar(&self) -> bool {
        self.scope == Scope::All
            && self.prefs.on(Setting::Sidebar)
            && !self.shortcuts.is_empty()
            && self.page == Page::List
    }
}
