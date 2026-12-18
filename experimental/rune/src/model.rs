use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub process: String,
    pub minimized: bool,
    pub folder: bool,
}

impl Entry {
    pub fn app_label(&self) -> &str {
        if self.folder {
            "文件资源管理器  ·  explorer"
        } else {
            &self.process
        }
    }
}

pub struct Model {
    pub folders_only: bool,
    entries: Vec<Entry>,
    keys: OnceLock<Vec<(SearchKey, SearchKey)>>,
    // Lower scores rank first. Snapshot indices break ties in desktop Z order.
    order: Vec<(u8, usize)>,
    default_index: usize,
    index: usize,
}

impl Model {
    pub fn new(entries: Vec<Entry>, foreground: isize) -> Self {
        let default_index = entries
            .iter()
            .position(|entry| entry.hwnd == foreground)
            .map_or(0, |i| (i + 1) % entries.len());
        Self {
            order: (0..entries.len()).map(|i| (0, i)).collect(),
            entries,
            folders_only: false,
            keys: OnceLock::new(),
            default_index,
            index: default_index,
        }
    }

    pub fn filter(&mut self, query: &str) {
        let query = query.to_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        self.order.clear();
        if terms.is_empty() {
            for (i, e) in self.entries.iter().enumerate() {
                if !self.folders_only || e.folder {
                    self.order.push((0, i));
                }
            }
            // Select the first included window after the original foreground.
            self.index = self
                .order
                .iter()
                .position(|&(_, i)| i >= self.default_index)
                .unwrap_or(0);
            return;
        }

        // Opening the panel never needs to build search keys or copy the window list.
        let keys = self.keys.get_or_init(|| {
            self.entries
                .iter()
                .map(|e| (SearchKey::new(&e.title), SearchKey::new(e.app_label())))
                .collect()
        });
        for (i, (title, process)) in keys.iter().enumerate() {
            if self.folders_only && !self.entries[i].folder {
                continue;
            }
            if let Some(score) = rank(title, process, &terms) {
                self.order.push((score, i));
            }
        }
        self.order.sort_unstable();
        self.index = 0;
    }

    pub fn step(&mut self, delta: i32) {
        let count = self.order.len();
        if count > 0 {
            self.index = (self.index as i64 + i64::from(delta)).rem_euclid(count as i64) as usize;
        }
    }

    pub fn rows(&self) -> impl ExactSizeIterator<Item = &Entry> + Clone {
        self.order.iter().map(|&(_, i)| &self.entries[i])
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn selected(&self) -> Option<&Entry> {
        self.order.get(self.index).map(|&(_, i)| &self.entries[i])
    }
}

// Like AltPane.Core's SearchMatcher, the weakest term determines the rank.
fn rank(title: &SearchKey, process: &SearchKey, terms: &[&str]) -> Option<u8> {
    let mut worst = 0;
    for &term in terms {
        let score = if title.text.contains(term) {
            0
        } else if process.text.contains(term) {
            1
        } else if title.matches_initials(term) {
            2
        } else if process.matches_initials(term) {
            3
        } else {
            return None;
        };
        worst = worst.max(score);
    }
    Some(worst)
}

struct SearchKey {
    text: String,
    // One bit per possible initial, so a polyphonic character takes one slot.
    initials: Vec<u32>,
}

impl SearchKey {
    fn new(value: &str) -> Self {
        let text = value.to_lowercase();
        let mut initials = Vec::new();
        let mut in_word = false;
        for ch in text.chars() {
            if ('\u{4e00}'..='\u{9fff}').contains(&ch) {
                initials.push(pinyin_mask(ch));
                in_word = false;
            } else {
                if !in_word && ch.is_ascii_lowercase() {
                    initials.push(1 << (ch as u8 - b'a'));
                }
                in_word = ch.is_alphanumeric();
            }
        }
        Self { text, initials }
    }

    fn matches_initials(&self, term: &str) -> bool {
        term.len() >= 2
            && term.bytes().all(|b| b.is_ascii_lowercase())
            && self.initials.windows(term.len()).any(|window| {
                window
                    .iter()
                    .zip(term.bytes())
                    .all(|(mask, b)| mask & (1 << (b - b'a')) != 0)
            })
    }
}

fn pinyin_mask(ch: char) -> u32 {
    static TABLE: OnceLock<Vec<u32>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let bytes = include_bytes!("../../../src/AltPane.Core/Search/pinyin.bin");
            parse_pinyin(bytes).unwrap_or_default()
        })
        .get(ch as usize - 0x4e00)
        .copied()
        .unwrap_or_default()
}

// Reuse AltPane.Core's PY01 table, derived from mozillazg/pinyin-data (MIT).
// The final block holds one little-endian reading ID per CJK code point.
fn parse_pinyin(bytes: &[u8]) -> Option<Vec<u32>> {
    let (count, mut data) = bytes.strip_prefix(b"PY01")?.split_first_chunk::<2>()?;
    let mut masks = vec![0u32]; // ID zero means no reading.
    for _ in 0..u16::from_le_bytes(*count) {
        let (&len, rest) = data.split_first()?;
        let variants = rest.get(..usize::from(len))?;
        data = rest.get(usize::from(len)..)?;
        let mut mask = 0;
        for reading in variants.split(|&b| b == b',') {
            let initial = *reading.first()?;
            if !initial.is_ascii_lowercase() {
                return None;
            }
            mask |= 1 << (initial - b'a');
        }
        masks.push(mask);
    }
    if data.len() != 2 * (0xa000 - 0x4e00) {
        return None;
    }
    data.as_chunks::<2>()
        .0
        .iter()
        .map(|pair| masks.get(usize::from(u16::from_le_bytes(*pair))).copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(hwnd: isize, title: &str, process: &str) -> Entry {
        Entry {
            hwnd,
            pid: hwnd as u32,
            title: title.into(),
            process: process.into(),
            minimized: false,
            folder: false,
        }
    }

    #[test]
    fn selection_follows_foreground_and_wraps_in_both_directions() {
        let entries = vec![
            entry(1, "A", "app"),
            entry(2, "B", "app"),
            entry(3, "C", "app"),
        ];
        let mut model = Model::new(entries.clone(), 2);
        assert_eq!(model.selected(), Some(&entries[2]));
        model.step(1);
        assert_eq!(model.index(), 0);
        model.step(-4);
        assert_eq!(model.index(), 2);
        assert_eq!(Model::new(entries.clone(), 3).index(), 0);
        assert_eq!(Model::new(entries, 99).index(), 0);
    }

    #[test]
    fn folder_scope_checks_window_kind_and_prefers_the_other_folder() {
        let mut first = entry(1, "下载", "explorer");
        first.folder = true;
        let mut other = entry(3, "文档", "explorer");
        other.folder = true;
        let mut list = Model::new(vec![first, entry(2, "下载", "explorer"), other], 1);
        list.folders_only = true;
        list.filter("");
        assert_eq!(list.rows().len(), 2);
        assert_eq!(list.selected().unwrap().hwnd, 3);
        list.filter("xz");
        assert_eq!(list.rows().len(), 1);
        list.folders_only = false;
        list.filter("资源管理器 文档");
        assert_eq!(list.selected().unwrap().hwnd, 3);
    }

    #[test]
    fn empty_lists_have_no_selection() {
        let mut model = Model::new(vec![], 1);
        model.step(i32::MIN);
        assert_eq!(model.index(), 0);
        assert_eq!(model.selected(), None);
        model.filter("test");
        assert_eq!(model.selected(), None);
    }

    #[test]
    fn search_ranks_titles_first_and_keeps_ties_in_z_order() {
        let entries = vec![
            entry(1, "New Tab", "Chrome.exe"),
            entry(2, "Chrome news", "Browser"),
            entry(3, "Google Chrome", "Chrome.exe"),
        ];
        let mut model = Model::new(entries.clone(), 1);
        model.filter("CHR");
        assert_eq!(model.rows().map(|e| e.hwnd).collect::<Vec<_>>(), [2, 3, 1]);
        model.step(-1);
        assert_eq!(model.selected(), Some(&entries[0]));
        model.filter("new \t ChRoMe.ExE");
        assert!(model.rows().eq(&entries[..1]));
        model.filter("New missing");
        model.step(1);
        assert_eq!(model.selected(), None);
        model.filter("   ");
        assert!(model.rows().eq(&entries));
        assert_eq!(model.index(), 1);
    }

    #[test]
    fn search_supports_acronyms_and_alternate_pinyin_readings() {
        let mut model = Model::new(
            vec![
                entry(1, "网易云音乐", "播放器"),
                entry(2, "Visual Studio Code", "Code"),
            ],
            1,
        );
        for query in ["音乐", "WYYYY", "yy BFQ", "yl"] {
            model.filter(query);
            assert_eq!(model.selected().map(|e| e.hwnd), Some(1), "{query}");
        }
        model.filter("vsc");
        assert_eq!(model.selected().map(|e| e.hwnd), Some(2));
    }

    #[test]
    fn invalid_pinyin_data_is_rejected() {
        assert!(parse_pinyin(b"").is_none());
        assert!(parse_pinyin(b"PY01\x01\x00\xff").is_none());
        assert!(parse_pinyin(b"PY01\x01\x00\x01!").is_none());
        assert!(parse_pinyin(b"PY01\x00\x00").is_none());
    }
}
