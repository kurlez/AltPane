//! In-memory launch and file indexes. Build and replace each snapshot off the
//! UI thread. Searching a snapshot never touches the shell or file system.
use crate::model::Matcher;
use std::path::{Path, PathBuf};

#[cfg(any(windows, test))]
mod ipc;
#[cfg(windows)]
pub(crate) mod shell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    App,
    File,
    Folder,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub title: String,
    pub path: PathBuf,
    pub kind: Kind,
}

#[derive(Default)]
pub struct Catalog {
    apps: bool,
    rows: Vec<Row>,
}

struct Row {
    item: Item,
    key: Matcher,
    document: bool,
}

// Keep in sync with AltPane.Core.Search.FileSearch.DefaultDocuments.
const DOCUMENTS: &[&str] = &[
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pdf", "txt", "md", "csv", "rtf", "odt", "ods",
    "odp", "wps", "et", "dps", "ofd", "epub",
];

fn has_extension(path: &Path, values: &[&str]) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| values.iter().any(|value| ext.eq_ignore_ascii_case(value)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Apps,
    Documents,
    Files,
    Folders,
}

fn plan(query: &str) -> (Scope, &str) {
    let text = query.trim_start();
    for (prefix, scope) in [("folder:", Scope::Folders), ("file:", Scope::Files)] {
        if let Some((head, tail)) = text.split_at_checked(prefix.len())
            && head.eq_ignore_ascii_case(prefix)
        {
            return (scope, tail.trim());
        }
    }
    if let Some(rest) = text.strip_prefix(['f', 'F'])
        && rest.starts_with(char::is_whitespace)
    {
        return (Scope::Files, rest.trim());
    }
    (Scope::Documents, text.trim_end())
}

impl Catalog {
    fn build(mut items: Vec<Item>, apps: bool) -> Self {
        // The same shortcut can be advertised by both desktop and Start Menu.
        // Stable sorting gives precedence to the earlier Start Menu entry.
        items.sort_by_cached_key(|item| item.title.to_lowercase());
        if apps {
            items.dedup_by(|a, b| a.title.eq_ignore_ascii_case(&b.title));
        }
        let rows = items
            .into_iter()
            .map(|item| Row {
                key: Matcher::new(&item.title),
                document: item.kind == Kind::File && has_extension(&item.path, DOCUMENTS),
                item,
            })
            .collect();
        Self { apps, rows }
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<Item> {
        if limit == 0 {
            return Vec::new();
        }
        let (scope, text) = if self.apps {
            (Scope::Apps, query.trim())
        } else {
            plan(query)
        };
        if text.is_empty() {
            return if self.apps {
                self.rows
                    .iter()
                    .take(limit)
                    .map(|r| r.item.clone())
                    .collect()
            } else {
                Vec::new()
            };
        }

        let lowered = text.to_lowercase();
        let terms: Vec<_> = lowered.split_whitespace().collect();
        let mut hits = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            let eligible = match scope {
                Scope::Apps => true,
                Scope::Folders => row.item.kind == Kind::Folder,
                Scope::Files => row.item.kind == Kind::File,
                Scope::Documents => row.document,
            };
            if !eligible {
                continue;
            }
            if let Some(score) = row.key.rank(&terms) {
                // For hits of equal quality, exact and prefix matches come first.
                let name = &row.item.title;
                let exact = name.eq_ignore_ascii_case(text);
                let prefix = name
                    .get(..text.len())
                    .is_some_and(|p| p.eq_ignore_ascii_case(text));
                hits.push((score, !exact, !prefix, i));
            }
        }
        if hits.len() > limit {
            hits.select_nth_unstable(limit);
            hits.truncate(limit);
        }
        hits.sort_unstable();
        hits.into_iter()
            .map(|(_, _, _, i)| self.rows[i].item.clone())
            .collect()
    }
}

#[cfg(any(windows, test))]
fn excluded(name: &str) -> bool {
    // Dot directories include local developer and AI workspaces.
    name.starts_with(['.', '$'])
        || name.starts_with("~$")
        || ["appdata", "node_modules", "system volume information"]
            .iter()
            .any(|part| name.eq_ignore_ascii_case(part))
}

#[cfg(any(windows, test))]
fn executable_file(path: &Path) -> bool {
    has_extension(
        path,
        &[
            "exe",
            "com",
            "scr",
            "pif",
            "cpl",
            "msi",
            "msp",
            "msix",
            "msixbundle",
            "appx",
            "appxbundle",
            "appinstaller",
            "appref-ms",
            "application",
            "hta",
            "bat",
            "cmd",
            "reg",
            "msc",
            "ps1",
            "psm1",
            "psd1",
            "js",
            "jse",
            "vbs",
            "vbe",
            "wsh",
            "wsf",
            "py",
            "pyw",
            "sh",
            "jar",
            "lnk",
            "url",
            "scf",
            "chm",
        ],
    )
}

#[cfg(windows)]
pub use shell::{open, reveal, scan_apps, scan_files};

#[cfg(windows)]
pub use ipc::everything;

#[cfg(not(windows))]
pub fn everything(_: &str, _: usize) -> Vec<Item> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn scan_apps() -> Catalog {
    Catalog::build(
        [
            "计算器",
            "Visual Studio Code",
            "画图",
            "PowerShell",
            "ChatGPT",
            "飞书",
        ]
        .into_iter()
        .map(|title| Item {
            title: title.into(),
            kind: Kind::App,
            path: PathBuf::from(format!("Start Menu/{title}.lnk")),
        })
        .collect(),
        true,
    )
}

#[cfg(not(windows))]
pub fn scan_files() -> Catalog {
    Catalog::build(
        [
            ("项目计划.pdf", Kind::File),
            ("项目原型.png", Kind::File),
            ("项目备份", Kind::Folder),
        ]
        .into_iter()
        .map(|(title, kind)| Item {
            title: title.into(),
            kind,
            path: Path::new("Documents").join(title),
        })
        .collect(),
        false,
    )
}

#[cfg(not(windows))]
pub fn open(_: &Item, _: bool) -> bool {
    false
}

#[cfg(not(windows))]
pub fn reveal(_: &Item) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str, kind: Kind) -> Item {
        Item {
            title: title.into(),
            path: Path::new("Desktop").join(title),
            kind,
        }
    }

    #[test]
    fn filters_document_and_folder_modes_before_limiting() {
        let files = Catalog::build(
            vec![
                item("notes.png", Kind::File),
                item("meeting notes.PDF", Kind::File),
                item("notes.pdf", Kind::Folder),
                item("notes.txt", Kind::File),
            ],
            false,
        );
        assert_eq!(files.search("NoTeS", 1)[0].title, "notes.txt");
        assert_eq!(files.search("notes", 10).len(), 2);
        assert_eq!(files.search("notes meeting", 10).len(), 1);
        assert_eq!(files.search("f notes", 10).len(), 3);
        assert_eq!(files.search(" F\t notes", 10).len(), 3);
        assert_eq!(files.search("FILE: notes", 10).len(), 3);
        assert_eq!(
            files.search("Folder:notes", 10),
            [item("notes.pdf", Kind::Folder)]
        );
        assert!(files.search("file:", 10).is_empty());
        assert!(files.search(" ", 10).is_empty());
        assert!(files.search("notes", 0).is_empty());
        assert_eq!(plan("文件夹"), (Scope::Documents, "文件夹"));
    }

    #[test]
    fn app_list_is_alphabetical_deduplicated_and_keeps_preferred_shortcut() {
        fn send_sync<T: Send + Sync>() {}
        send_sync::<Catalog>();
        let apps = Catalog::build(
            vec![
                item("Zulu", Kind::App),
                item("Alpha", Kind::App),
                item("alpha", Kind::App),
            ],
            true,
        );
        assert_eq!(
            apps.search("", 20),
            [item("Alpha", Kind::App), item("Zulu", Kind::App)]
        );
        assert_eq!(apps.search("al", 8), [item("Alpha", Kind::App)]);
    }

    #[test]
    fn shared_matcher_finds_acronyms_and_chinese_labels() {
        let apps = Catalog::build(
            vec![
                item("Visual Studio Code", Kind::App),
                item("微信", Kind::App),
            ],
            true,
        );
        assert_eq!(apps.search("vsc", 1)[0].title, "Visual Studio Code");
        assert_eq!(apps.search("wx", 1)[0].title, "微信");
        assert_eq!(apps.search("weixin", 1)[0].title, "微信");
        let files = Catalog::build(vec![item("音乐资料", Kind::Folder)], false);
        assert_eq!(files.search("folder:yinyue", 1)[0].title, "音乐资料");
    }

    #[test]
    fn file_index_exclusions_and_executable_handling() {
        for name in [
            ".codex",
            ".aider123",
            "NODE_modules",
            "AppData",
            "~$notes.docx",
        ] {
            assert!(excluded(name));
        }
        assert!(!excluded("Projects"));
        assert!(executable_file(Path::new("invoice.pdf.LNK")));
        assert!(executable_file(Path::new("setup.EXE")));
        assert!(!executable_file(Path::new("report.pdf")));
    }
}
