use super::*;
use crate::{clipboard::Mode, files::Command};

fn perform(item: &Item, command: Command) -> Result<bool, &'static str> {
    let mode = match command {
        Command::Copy => Mode::Copy,
        Command::Cut => Mode::Cut,
        Command::Path => Mode::Path,
        Command::MoveTo | Command::CopyTo => {
            return fileops::transfer(
                &item.path,
                item.kind == Kind::Folder,
                command == Command::MoveTo,
            )
            .map(|destination| destination.is_some());
        }
    };
    clipboard::put(&item.path, mode)?;
    Ok(true)
}

impl State {
    pub fn start_file(&mut self, item: Item, command: Command, tx: &mut Tx) {
        let me = self.desktop.me.clone();
        let session = self.desktop.session;
        let scope = self.scope;
        let resume = command
            .picker()
            .then(|| (item.clone(), self.query.text.clone()));
        let revision = self.revision;
        self.desktop.pending_opens += 1;
        // Release the foreground before presenting the native destination
        // picker. Keep the UI loop responsive even if Shell waits on a drive.
        if resume.is_some() {
            self.hide();
        } else {
            tx.focus_when_shown("query", false);
        }
        let picker_query = resume.as_ref().map(|(_, query)| query.clone());
        let worker = thread::Builder::new()
            .name("file-action".into())
            .spawn(move || {
                let result = perform(&item, command);
                me.update(move |s, tx| {
                    s.desktop.pending_opens = s.desktop.pending_opens.saturating_sub(1);
                    s.file_busy = None;
                    if s.desktop.exit_after_file {
                        tx.quit();
                        return;
                    }
                    let same_session = s.desktop.session == session;
                    let completed = result == Ok(true);
                    if (command.picker() && result != Ok(false))
                        || command == Command::Cut && completed
                    {
                        s.desktop.refresh_files = true;
                        if command.picker()
                            && s.desktop.active
                            && matches!(s.scope, Scope::All | Scope::Files)
                            && s.page == Page::List
                        {
                            s.search(tx);
                        }
                    }
                    // Cancel or error returns to the original search unless the
                    // user has already started a new switcher session meanwhile.
                    if let Some(query) = picker_query && same_session && !s.desktop.active && !completed {
                        s.resume_search(scope, item, query, tx);
                        if let Err(msg) = result {
                            s.error = Some(msg);
                        }
                    } else if command.picker() && completed {
                        if s.desktop.active {
                            s.file_feedback = Some(command.feedback());
                        } else {
                            s.desktop.file_complete = Some(command.feedback());
                        }
                    } else if same_session && s.desktop.active && s.revision == revision
                        && matches!(s.selected(), Some(Pick::Item(ref selected)) if selected == &item) {
                        match result {
                            Ok(true) => s.file_feedback = Some(command.feedback()),
                            Err(msg) => s.error = Some(msg),
                            _ => {}
                        }
                    } else if let Err(msg) = result
                        && !s.desktop.active
                    {
                        s.desktop.deferred_error = Some(msg);
                    }
                    if !s.desktop.active && s.desktop.tray.is_none() && s.desktop.pending_opens == 0
                    {
                        tx.quit();
                    }
                });
            });
        if worker.is_err() {
            self.file_busy = None;
            self.desktop.pending_opens -= 1;
            if let Some((target, query)) = resume {
                self.resume_search(scope, target, query, tx);
            }
            self.error = Some("无法启动文件操作");
        }
    }
    fn resume_search(&mut self, scope: Scope, item: Item, query: String, tx: &mut Tx) {
        self.show(scope, tx);
        self.query = TextEdit::new(query);
        self.query.focused = true;
        self.query.anchor = self.query.text.len();
        self.query.focus = self.query.anchor;
        self.search(tx);
        if self.pending {
            self.resume_file = Some(item);
        }
    }
}
