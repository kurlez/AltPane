//! Search providers deliberately run off the UI thread. A query owns a generation
//! so a late response cannot replace what the user is typing or about to launch.
use crate::{
    Scope,
    catalog::{self, Catalog, Item, Kind},
};
use std::{collections::HashSet, path::PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub scope: Scope,
    pub query: String,
    pub apps: bool,
    pub files: bool,
    pub everything: bool,
}

impl Request {
    pub fn files_query(&self) -> Option<String> {
        let query = self.query.trim();
        if !self.files || query.is_empty() {
            return None;
        }
        let lower = query.to_lowercase();
        let explicit =
            lower.starts_with("f ") || lower.starts_with("file:") || lower.starts_with("folder:");
        match self.scope {
            Scope::All => Some(query.to_string()),
            Scope::Files if explicit => Some(query.to_string()),
            Scope::Files => Some(format!("file:{query}")),
            Scope::Jump if std::path::Path::new(query.trim_matches('"')).is_absolute() => None,
            Scope::Jump => Some(format!("folder:{query}")),
            _ => None,
        }
    }
    pub fn wants_apps(&self) -> bool {
        self.apps
            && (self.scope == Scope::Apps
                || (self.scope == Scope::All && !self.query.trim().is_empty()))
    }
}

pub fn folder(path: PathBuf) -> Item {
    let title = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();
    Item {
        title,
        path,
        kind: Kind::Folder,
    }
}

pub fn combine(mut first: Vec<Item>, others: Vec<Item>) -> Vec<Item> {
    let mut seen = HashSet::new();
    first.extend(others);
    first.retain(|item| seen.insert(item.path.to_string_lossy().to_lowercase()));
    first
}

#[derive(Default)]
struct Index {
    apps: Option<Catalog>,
    files: Option<Catalog>,
}
impl Index {
    fn apps(&mut self, r: &Request) -> Vec<Item> {
        if r.wants_apps() {
            self.apps
                .get_or_insert_with(catalog::scan_apps)
                .search(&r.query, if r.scope == Scope::Apps { 200 } else { 10 })
        } else {
            vec![]
        }
    }

    fn files(&mut self, r: &Request) -> Vec<Item> {
        let Some(q) = r.files_query() else {
            return vec![];
        };
        let limit = if r.scope == Scope::All { 16 } else { 80 };
        let mut items = if r.everything {
            catalog::everything(&q, limit)
        } else {
            vec![]
        };
        if items.is_empty() {
            items = self
                .files
                .get_or_insert_with(catalog::scan_files)
                .search(&q, limit);
        }
        if r.scope == Scope::Jump {
            items.retain(|i| i.kind == Kind::Folder);
        }
        items
    }
}
#[cfg(not(windows))]
pub fn preview(r: &Request) -> Vec<Item> {
    let mut source = Index::default();
    combine(source.apps(r), source.files(r))
}

#[cfg(windows)]
pub use worker::Worker;

#[cfg(windows)]
mod worker {
    use super::*;
    use crate::State;
    use std::{
        sync::{Arc, Mutex, mpsc},
        time::{Duration, Instant},
    };
    struct Job {
        id: u64,
        request: Request,
    }
    #[derive(Default)]
    struct Queue {
        pending: Option<Job>,
        revision: u64,
        refresh: bool,
    }
    pub struct Worker {
        next: Arc<Mutex<Queue>>,
        wake: mpsc::SyncSender<()>,
    }
    impl Worker {
        pub fn new(me: rune::AppHandle<State>) -> Self {
            let next = Arc::new(Mutex::new(Queue::default()));
            let shared = next.clone();
            let (wake, rx) = mpsc::sync_channel(1);
            let _ = std::thread::Builder::new()
                .name("search".into())
                .spawn(move || {
                    let mut index = Index::default();
                    let mut built = Instant::now();
                    while rx.recv().is_ok() {
                        let (refresh, job) = {
                            let mut slot = shared.lock().unwrap();
                            (std::mem::take(&mut slot.refresh), slot.pending.take())
                        };
                        if refresh || built.elapsed() > Duration::from_secs(1800) {
                            index = Index::default();
                            built = Instant::now();
                        }
                        if let Some(job) = job {
                            process_latest(&shared, &me, &mut index, job);
                        }
                    }
                });
            Self { next, wake }
        }
        pub fn submit(&self, id: u64, r: Option<Request>, refresh: bool) -> bool {
            let mut slot = self.next.lock().unwrap();
            slot.revision = id;
            slot.pending = r.map(|request| Job { id, request });
            slot.refresh |= refresh;
            drop(slot);
            !matches!(
                self.wake.try_send(()),
                Err(mpsc::TrySendError::Disconnected(_))
            )
        }
    }

    fn process_latest(
        shared: &Mutex<Queue>,
        me: &rune::AppHandle<State>,
        index: &mut Index,
        job: Job,
    ) {
        let Job { id, request } = job;
        let apps = index.apps(&request);
        if request.files_query().is_some() {
            let early = apps.clone();
            me.update_if(move |s, _| s.receive(id, early, false));
            std::thread::sleep(Duration::from_millis(115));
            if shared.lock().unwrap().revision != id {
                return;
            }
        }
        let rows = combine(apps, index.files(&request));
        me.update_if(move |s, _| s.receive(id, rows, true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_request_empty_files_or_mix_folders_and_apps() {
        let mut req = Request {
            scope: Scope::All,
            query: String::new(),
            apps: true,
            files: true,
            everything: true,
        };
        assert!(!req.wants_apps() && req.files_query().is_none());
        req.query = "项目".into();
        req.scope = Scope::Files;
        assert_eq!(req.files_query().as_deref(), Some("file:项目"));
        req.scope = Scope::Jump;
        assert_eq!(req.files_query().as_deref(), Some("folder:项目"));
        assert!(!req.wants_apps());
        req.scope = Scope::Folders;
        assert!(req.files_query().is_none());
    }
}
