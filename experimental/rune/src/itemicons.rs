//! Shell stock icons only. Never give Shell a path, extension, shortcut or
//! PIDL from a search result: even "just" asking for its icon could touch a
//! remote share or load a third-party icon handler.
use crate::catalog::{Item, Kind};
use rune::{AppHandle, Pixels};
use std::collections::HashMap;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::null;
use std::sync::{Arc, Mutex, mpsc};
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

fn icon(id: SHSTOCKICONID) -> Option<Pixels> {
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
        bytes.map(|data| Pixels::from_rgba(32, 32, data))
    }
}

#[derive(Default, Clone)]
struct Batch {
    generation: u64,
    jobs: Vec<(PathBuf, SHSTOCKICONID)>,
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
                if unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) } < 0 {
                    return;
                }
                // Only the finite set of IDs returned by category() is cached.
                let mut cache = HashMap::new();
                let mut last = 0;
                'batches: while rx.recv().is_ok() {
                    let batch = queue.lock().unwrap().clone();
                    if last == batch.generation || batch.jobs.is_empty() {
                        continue;
                    }
                    last = batch.generation;
                    let mut icons = HashMap::new();
                    for (path, id) in batch.jobs {
                        if queue.lock().unwrap().generation != batch.generation {
                            continue 'batches;
                        }
                        if let Some(image) = cache.entry(id).or_insert_with(|| icon(id)) {
                            icons.insert(path, image.clone());
                        }
                    }
                    let source = queue.clone();
                    me.update_if(move |s, _| {
                        if !Arc::ptr_eq(&source, &s.desktop.item_loader.latest)
                            || source.lock().unwrap().generation != batch.generation
                        {
                            return false;
                        }
                        s.item_icons = icons;
                        true
                    });
                }
                unsafe { CoUninitialize() };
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
        assert_eq!(category(&item(Kind::Folder, "folder.zip")), SIID_FOLDER);
        assert_eq!(category(&item(Kind::File, "archive.ZIP")), SIID_ZIPFILE);
        assert_eq!(
            category(&item(Kind::File, r"\\offline\share\x.png")),
            SIID_IMAGEFILES
        );
        assert_eq!(category(&item(Kind::File, "thing.custom")), SIID_DOCASSOC);
    }
}
