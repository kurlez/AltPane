//! Visible launcher entries get their own app icons. Untrusted file and
//! folder queries use stock icons without ever probing a result's path.

mod link;
mod packaged;
mod probe;
pub(crate) use probe::{Probe, helper};

use crate::catalog::{Item, Kind};
use rune::{AppHandle, Pixels};
use std::collections::HashMap;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    UI::{
        Shell::{
            SHGSI_ICON, SHGSI_LARGEICON, SHGetStockIconInfo, SHSTOCKICONID, SHSTOCKICONINFO,
            SIID_APPLICATION, SIID_AUDIOFILES, SIID_DOCASSOC, SIID_DOCNOASSOC, SIID_FOLDER,
            SIID_IMAGEFILES, SIID_VIDEOFILES, SIID_ZIPFILE,
        },
        WindowsAndMessaging::DestroyIcon,
    },
};

fn category(item: &Item) -> SHSTOCKICONID {
    match item.kind {
        Kind::App => SIID_APPLICATION,
        Kind::Folder => SIID_FOLDER,
        Kind::File => {
            let ext = item
                .path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            match ext.to_ascii_lowercase().as_str() {
                "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "heic" | "svg" | "tiff" => {
                    SIID_IMAGEFILES
                }
                "mp3" | "m4a" | "wav" | "ogg" | "flac" | "aac" => SIID_AUDIOFILES,
                "mp4" | "avi" | "mov" | "mkv" | "wmv" | "webm" => SIID_VIDEOFILES,
                "zip" | "rar" | "gz" | "7z" | "tar" | "xz" => SIID_ZIPFILE,
                "" => SIID_DOCNOASSOC,
                _ => SIID_DOCASSOC,
            }
        }
    }
}

fn stock_icon(id: SHSTOCKICONID) -> Option<Vec<u8>> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SHGSI_ICON hands us an owned HICON even for a stock image.
    unsafe {
        if SHGetStockIconInfo(id, SHGSI_ICON | SHGSI_LARGEICON, &mut info) < 0
            || info.hIcon.is_null()
        {
            return None;
        }
        let bytes = crate::icons::native::render(info.hIcon);
        DestroyIcon(info.hIcon);
        bytes
    }
}

const APP_CAPACITY: usize = 192;
const SUCCESS_TTL: Duration = Duration::from_secs(900);
const FAILURE_TTL: Duration = Duration::from_secs(15);

struct Cached {
    pixels: Option<Pixels>,
    expires: Instant,
    touched: Instant,
}

#[derive(Default)]
struct AppCache(HashMap<PathBuf, Cached>);

impl AppCache {
    fn hit(&mut self, path: &Path, now: Instant) -> Option<&Option<Pixels>> {
        let cached = self.0.get_mut(path)?;
        if cached.expires <= now {
            return None;
        }
        cached.touched = now;
        Some(&cached.pixels)
    }

    fn store(&mut self, path: PathBuf, pixels: Option<Pixels>, now: Instant) {
        if self.0.len() >= APP_CAPACITY
            && !self.0.contains_key(&path)
            && let Some(key) = self
                .0
                .iter()
                .min_by_key(|(_, c)| c.touched)
                .map(|(key, _)| key.clone())
        {
            self.0.remove(&key);
        }
        let ttl = if pixels.is_some() {
            SUCCESS_TTL
        } else {
            FAILURE_TTL
        };
        self.0.insert(
            path,
            Cached {
                pixels,
                expires: now + ttl,
                touched: now,
            },
        );
    }
}

#[derive(Default, Clone)]
struct Batch {
    generation: u64,
    jobs: Vec<(PathBuf, SHSTOCKICONID)>,
}

fn publish(
    me: &AppHandle<crate::State>,
    queue: &Arc<Mutex<Batch>>,
    generation: u64,
    icons: &HashMap<PathBuf, Pixels>,
) {
    let icons = icons.clone();
    let source = queue.clone();
    me.update_if(move |s, _| {
        if !Arc::ptr_eq(&source, &s.desktop.item_loader.latest)
            || source.lock().unwrap().generation != generation
        {
            return false;
        }
        s.item_icons = icons;
        true
    });
}

pub struct Loader {
    latest: Arc<Mutex<Batch>>,
    wake: mpsc::SyncSender<()>,
}

impl Loader {
    pub fn new(me: AppHandle<crate::State>) -> Self {
        let latest = Arc::new(Mutex::new(Batch::default()));
        let queue = latest.clone();
        let (wake, rx) = mpsc::sync_channel(1);
        let _ = std::thread::Builder::new()
            .name("item-icons".into())
            .spawn(move || {
                let com = unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) } >= 0;
                let mut stock = HashMap::new();
                let mut apps = AppCache::default();
                let mut probe = Probe::default();
                let mut last = 0;
                while rx.recv().is_ok() {
                    let batch = queue.lock().unwrap().clone();
                    if last == batch.generation || batch.jobs.is_empty() {
                        continue;
                    }
                    last = batch.generation;
                    let mut icons = HashMap::new();
                    let mut missing = Vec::new();
                    for (path, id) in batch.jobs {
                        if id == SIID_APPLICATION {
                            // Only Kind::App maps to this ID. A file result with
                            // the same extension always takes the stock path.
                            match apps.hit(&path, Instant::now()) {
                                Some(Some(image)) => {
                                    icons.insert(path, image.clone());
                                }
                                Some(None) => {}
                                None => missing.push(path),
                            }
                        } else if com
                            && let Some(image) = stock.entry(id).or_insert_with(|| {
                                stock_icon(id).map(|data| Pixels::from_rgba(32, 32, data))
                            })
                        {
                            icons.insert(path, image.clone());
                        }
                    }
                    // Cached icons are ready before the first expensive lookup.
                    publish(&me, &queue, last, &icons);
                    for path in missing {
                        if queue.lock().unwrap().generation != last {
                            break;
                        }
                        let image = probe.app_icon(&path).map(|data| {
                            Pixels::from_rgba(32, 32, crate::icons::native::for_panel(data))
                        });
                        apps.store(path.clone(), image.clone(), Instant::now());
                        if let Some(image) = image {
                            icons.insert(path, image);
                            publish(&me, &queue, last, &icons);
                        }
                    }
                }
                if com {
                    unsafe { CoUninitialize() };
                }
            });
        Self { latest, wake }
    }

    pub fn request(&mut self, items: &[Item]) {
        let jobs = items
            .iter()
            .take(64)
            .map(|item| (item.path.clone(), category(item)))
            .collect::<Vec<_>>();
        let mut batch = self.latest.lock().unwrap();
        if batch.jobs == jobs {
            return;
        }
        batch.generation = batch.generation.wrapping_add(1);
        batch.jobs = jobs;
        drop(batch);
        let _ = self.wake.try_send(());
    }

    pub fn reset(&mut self) {
        let mut batch = self.latest.lock().unwrap();
        batch.generation = batch.generation.wrapping_add(1);
        batch.jobs.clear();
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_ids_are_independent_of_location_and_actual_associations() {
        let item = |kind, path: &str| Item {
            kind,
            path: path.into(),
            title: String::new(),
        };
        assert_eq!(category(&item(Kind::App, "shortcut.lnk")), SIID_APPLICATION);
        for name in [
            "fake.exe",
            "app.lnk",
            "appref-ms",
            r"shell:AppsFolder\org_abc!App",
        ] {
            assert_ne!(category(&item(Kind::File, name)), SIID_APPLICATION);
        }
        assert_eq!(category(&item(Kind::Folder, "folder.zip")), SIID_FOLDER);
        assert_eq!(category(&item(Kind::File, "archive.ZIP")), SIID_ZIPFILE);
        assert_eq!(
            category(&item(Kind::File, r"\\offline\share\x.png")),
            SIID_IMAGEFILES
        );
        assert_eq!(category(&item(Kind::File, "thing.custom")), SIID_DOCASSOC);
    }

    #[test]
    fn app_cache_bounds_memory_and_retries_failed_icons() {
        let mut cache = AppCache::default();
        let now = Instant::now();
        for n in 0..APP_CAPACITY {
            cache.store(
                format!("app{n}").into(),
                None,
                now + Duration::from_millis(n as u64),
            );
        }
        let key = Path::new("app0");
        assert!(matches!(
            cache.hit(key, now + Duration::from_secs(1)),
            Some(None)
        ));
        cache.store("new".into(), None, now + Duration::from_secs(2));
        assert_eq!(cache.0.len(), APP_CAPACITY);
        assert!(cache.0.contains_key(key));
        assert!(!cache.0.contains_key(Path::new("app1")));
        assert!(cache.hit(key, now + FAILURE_TTL).is_none());
    }
}
