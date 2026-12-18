//! File actions are available only for actual file/folder results. Preserve
//! normal text editing in the search field, especially Ctrl+A followed by Ctrl+C.
use crate::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Copy,
    Cut,
    Path,
    CopyTo,
    MoveTo,
}

impl Command {
    pub fn label(self) -> &'static str {
        match self {
            Self::Copy => "复制",
            Self::Cut => "剪切",
            Self::Path => "复制路径",
            Self::CopyTo => "复制到…",
            Self::MoveTo => "移动到…",
        }
    }
    pub fn shortcut(self) -> &'static str {
        match self {
            Self::Copy => "Ctrl+C",
            Self::Cut => "Ctrl+X",
            Self::Path => "Ctrl+Shift+C",
            Self::CopyTo => "",
            Self::MoveTo => "Ctrl+Shift+M",
        }
    }
    pub fn feedback(self) -> &'static str {
        match self {
            Self::Copy => "已复制，可在资源管理器中按 Ctrl+V 粘贴",
            Self::Cut => "已剪切，粘贴到目标文件夹后才会移动",
            Self::Path => "已复制完整路径",
            Self::CopyTo => "文件复制操作已完成",
            Self::MoveTo => "文件移动操作已完成",
        }
    }
    pub fn picker(self) -> bool {
        matches!(self, Self::CopyTo | Self::MoveTo)
    }
}

impl State {
    fn selected_file(&self) -> Option<Item> {
        if !matches!(self.scope, Scope::All | Scope::Files)
            || !matches!(self.page, Page::List | Page::Actions)
        {
            return None;
        }
        match self.selected()? {
            Pick::Item(item) if item.kind != Kind::App => Some(item),
            _ => None,
        }
    }

    pub fn file_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let command = match ev.key {
            Key::Command('m') if ev.mods.shift => Command::MoveTo,
            _ if self.page == Page::List && self.query.anchor != self.query.focus => return false,
            Key::Command('c') if ev.mods.shift => Command::Path,
            Key::Command('c') => Command::Copy,
            Key::Command('x') if !ev.mods.shift => Command::Cut,
            _ => return false,
        };
        let Some(item) = self.selected_file() else {
            return false;
        };
        self.do_file(&item, command, tx);
        true
    }

    pub fn do_file(&mut self, item: &Item, command: Command, tx: &mut Tx) {
        if self.file_busy.is_some() || self.selected_file().as_ref() != Some(item) {
            return;
        }
        self.file_feedback = None;
        self.error = None;
        self.page = Page::List;
        self.file_busy = Some(command);
        #[cfg(windows)]
        self.start_file(item.clone(), command, tx);
        #[cfg(not(windows))]
        {
            // Portable harness has neither a Windows clipboard nor a Shell.
            self.file_feedback = Some(command.feedback());
            self.file_busy = None;
            tx.focus_when_shown("query", false);
        }
    }
}
