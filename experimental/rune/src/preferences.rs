//! Separate profile for the Rune build. Never migrate or modify WPF settings.
use crate::{model::Entry, usage::Report};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Recent,
    Focus,
    App,
    Cpu,
    Memory,
}
impl Sort {
    pub const ALL: [Self; 5] = [
        Self::Recent,
        Self::Focus,
        Self::App,
        Self::Cpu,
        Self::Memory,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Recent => "最近使用",
            Self::Focus => "使用时长",
            Self::App => "应用名称",
            Self::Cpu => "CPU",
            Self::Memory => "内存",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Pin,
    Rare,
}

macro_rules! options {
    ($($name:ident => $label:literal = $default:expr),* $(,)?) => {
        #[derive(Debug,Copy,Clone,PartialEq,Eq)]
        pub enum OptionKey {$($name,)*}
        impl OptionKey {
            pub const ALL:&'static [Self]=&[$(Self::$name,)*];
            pub fn label(self)->&'static str{match self {$(Self::$name=>$label,)*}}
        }
        #[derive(Clone,Debug,PartialEq,Eq)]
        pub struct Preferences {
            settings: [bool; OptionKey::ALL.len()],
            pub priority:BTreeMap<String,Priority>,
            pub sort:Sort,
        }
        impl Default for Preferences {
            fn default()->Self{Self {settings:[$($default,)*],priority:Default::default(),sort:Sort::default()}}
        }
    };
}

options! {
    AltTab=>"接管 Alt+Tab"=false,
    WinTab=>"接管 Win+Tab"=false,
    Classic=>"松开 Alt 立即切换"=false,
    WinAlone=>"单按 Win 打开应用"=false,
    SmartTab=>"Alt+Tab 短期配对"=true,
    Jump=>"文件对话框 Ctrl+G"=true,
    Mirror=>"在所有屏幕显示面板"=true,
    Move=>"切换时移到鼠标所在屏"=false,
    Pairs=>"组合并排窗口"=true,
    Sidebar=>"显示常用应用"=true,
    Metrics=>"显示 CPU 和内存"=true,
    Apps=>"搜索已安装应用"=true,
    Files=>"搜索本地文件"=true,
    Everything=>"使用 Everything"=true,
    Hover=>"悬停选中窗口"=true,
    Drag=>"拖动文件时悬停切换"=true,
    Autostart=>"登录时启动"=false,
}

impl Preferences {
    pub fn on(&self, key: OptionKey) -> bool {
        self.settings[key as usize]
    }
    pub fn toggle(&mut self, key: OptionKey) {
        self.settings[key as usize] ^= true;
    }

    #[cfg(any(windows, test))]
    fn encode(&self) -> String {
        let mut out = format!("sort={:?}\n", self.sort);
        for &key in OptionKey::ALL {
            out.push_str(&format!("{key:?}={}\n", self.on(key)));
        }
        for (app, priority) in &self.priority {
            if !app.contains(['\n', '\r']) {
                out.push_str(&format!("{priority:?}={app}\n"));
            }
        }
        out
    }

    #[cfg(any(windows, test))]
    fn decode(text: &str) -> Self {
        let mut prefs = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k {
                "sort" => {
                    if let Some(s) = Sort::ALL.into_iter().find(|s| format!("{s:?}") == v) {
                        prefs.sort = s;
                    }
                }
                "Pin" | "Rare" if !v.is_empty() && v.len() <= 1024 => {
                    prefs.priority.insert(
                        v.to_lowercase(),
                        if k == "Pin" {
                            Priority::Pin
                        } else {
                            Priority::Rare
                        },
                    );
                }
                _ => {
                    if let Some(key) = OptionKey::ALL.iter().find(|key| format!("{key:?}") == k)
                        && let Ok(value) = v.parse::<bool>()
                    {
                        prefs.settings[*key as usize] = value;
                    }
                }
            }
        }
        prefs
    }

    #[cfg(windows)]
    fn path() -> std::io::Result<std::path::PathBuf> {
        let dir = std::env::var_os("APPDATA").ok_or(std::io::ErrorKind::NotFound)?;
        Ok(std::path::PathBuf::from(dir)
            .join("AltPaneRune")
            .join("preferences.ini"))
    }
    #[cfg(windows)]
    pub fn load() -> Self {
        Self::path()
            .and_then(std::fs::read_to_string)
            .map(|s| Self::decode(&s))
            .unwrap_or_default()
    }
    #[cfg(windows)]
    pub fn save(&self) -> std::io::Result<()> {
        let file = Self::path()?;
        std::fs::create_dir_all(file.parent().unwrap())?;
        let tmp = file.with_extension("tmp");
        std::fs::write(&tmp, self.encode())?;
        std::fs::rename(tmp, file)
    }

    pub fn ordered(&self, rows: &[Entry], report: &Report) -> Vec<Entry> {
        let mut rows = rows.to_vec();
        let mode = self.sort;
        // One stable sort per explicit resort/open, never on a sampling tick.
        rows.sort_by_cached_key(|e| {
            let process = e.process.to_lowercase();
            let load = report.processes.get(&e.pid).copied().unwrap_or_default();
            let rank = match self.priority.get(&process) {
                Some(Priority::Pin) => 0,
                None => 1,
                Some(Priority::Rare) => 2,
            };
            let weight = match mode {
                Sort::Focus => (report.minutes.get(&process).copied().unwrap_or(0.) * 60.) as u64,
                Sort::Cpu => (load.cpu * 100.) as u64,
                Sort::Memory => load.mb,
                _ => 0,
            };
            (
                rank,
                std::cmp::Reverse(weight),
                if mode == Sort::App {
                    process
                } else {
                    String::new()
                },
            )
        });
        rows
    }

    pub fn frequent(&self, rows: &[Entry], minutes: &HashMap<String, f64>) -> Vec<Entry> {
        let mut seen = std::collections::HashSet::new();
        let mut items: Vec<_> = rows
            .iter()
            .filter(|e| {
                let name = e.process.to_lowercase();
                self.priority.get(&name) != Some(&Priority::Rare) && seen.insert(name)
            })
            .collect();
        items.sort_by_cached_key(|e| {
            let name = e.process.to_lowercase();
            let pin = self.priority.get(&name) == Some(&Priority::Pin);
            (
                !pin,
                std::cmp::Reverse((minutes.get(&name).copied().unwrap_or_default() * 60.) as u64),
            )
        });
        items.into_iter().take(8).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_roundtrips_and_bad_keys_do_not_capture_shortcuts() {
        let mut p = Preferences::decode("WinTab=1\nAltTab=huh\nPin=Code\nsort=Cpu\nUnknown=true");
        assert!(!p.on(OptionKey::WinTab));
        assert!(!p.on(OptionKey::AltTab));
        p.toggle(OptionKey::Mirror);
        assert_eq!(p, Preferences::decode(&p.encode()));
        assert_eq!(p.sort, Sort::Cpu);
        assert_eq!(p.priority["code"], Priority::Pin);
    }

    #[test]
    fn existing_profiles_keep_shortcut_ownership_and_can_disable_smart_tab() {
        for enabled in [false, true] {
            let mut p = Preferences::decode(&format!("AltTab={enabled}"));
            assert!(p.on(OptionKey::SmartTab));
            p.toggle(OptionKey::SmartTab);
            let saved = Preferences::decode(&p.encode());
            assert!(!saved.on(OptionKey::SmartTab));
            assert_eq!(saved.on(OptionKey::AltTab), enabled);
        }
    }
}
