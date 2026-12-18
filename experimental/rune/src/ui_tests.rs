use super::*;
use rune::{Env, Mods, Runtime};

fn start() -> Runtime<State> {
    let mut ui = app().headless_runtime(SIZE, Env::new(true, 1.0));
    ui.frame(0.0);
    ui
}

fn press(ui: &mut Runtime<State>, key: Key) {
    ui.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    ui.frame(1.0 / 60.0);
}

#[test]
fn type_search_clear_and_move_selection() {
    let mut ui = start();
    assert_eq!(ui.state.model.index(), 1);
    press(&mut ui, Key::Text("xz explorer".into()));
    assert_eq!(ui.state.model.rows().len(), 1);
    assert_eq!(ui.state.model.selected().unwrap().title, "下载");
    press(&mut ui, Key::Escape);
    assert!(ui.state.query.text.is_empty());
    assert_eq!(ui.state.model.index(), 1);
    press(&mut ui, Key::Tab);
    assert_eq!(ui.state.model.index(), 2);
    ui.key(KeyEvent {
        key: Key::Tab,
        mods: Mods {
            shift: true,
            ..Default::default()
        },
    });
    ui.frame(1.0 / 60.0);
    assert_eq!(ui.state.model.index(), 1);
    press(&mut ui, Key::Up);
    press(&mut ui, Key::Up);
    assert_eq!(ui.state.model.index(), 0);
    press(&mut ui, Key::End);
    assert_eq!(ui.state.model.index(), 7);
    assert!(ui.find("window-8-17").is_some());
    assert!(ui.find("window-1-10").is_none());
    press(&mut ui, Key::Tab);
    assert_eq!(ui.state.model.index(), 0);
    assert!(ui.find("window-1-10").is_some());
}

#[test]
fn alt_tab_promotes_one_window_then_cycles_the_frozen_order() {
    let mut ui = start();
    let original = ui.state.model.entries().to_vec();
    let ids = |s: &State| s.model.rows().map(|e| e.hwnd).collect::<Vec<_>>();
    ui.state.prefer_alt_tab((4, 13));
    assert_eq!(ids(&ui.state), [1, 4, 2, 3, 5, 6, 7, 8]);
    assert_eq!(ui.state.model.selected(), Some(&original[3]));
    press(&mut ui, Key::Tab);
    assert_eq!(ui.state.model.selected(), Some(&original[1]));
    modified(&mut ui, Key::Tab, false, true);
    assert_eq!(ui.state.model.selected(), Some(&original[3]));
    // Clearing search restores the ordinary snapshot, including code order.
    press(&mut ui, Key::Text("edge".into()));
    press(&mut ui, Key::Escape);
    assert_eq!(ids(&ui.state), [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(ui.state.model.selected(), Some(&original[1]));
}

#[test]
fn alt_tab_respects_explicit_choices_and_rechecks_the_window_identity() {
    let mut ui = start();
    let s = &mut ui.state;
    let default = s.selected();
    s.prefer_alt_tab((4, 99));
    s.prefer_alt_tab((99, 13));
    s.prefer_alt_tab((1, 10));
    assert_eq!(s.selected(), default);
    s.prefs.toggle(Setting::SmartTab);
    s.prefer_alt_tab((4, 13));
    assert_eq!(s.selected(), default);
    s.prefs.toggle(Setting::SmartTab);
    s.prefs.sort = preferences::Sort::Focus;
    s.prefer_alt_tab((4, 13));
    assert_eq!(s.selected(), default);
    s.prefs.sort = preferences::Sort::Recent;
    let name = s.model.entries()[3].process.to_lowercase();
    s.prefs.priority.insert(name, preferences::Priority::Rare);
    s.prefer_alt_tab((4, 13));
    assert_eq!(s.selected(), default);
}

#[test]
fn enter_ignores_empty_results_and_commits_selection() {
    let mut ui = start();
    press(&mut ui, Key::Text("no matches here".into()));
    assert_eq!(ui.state.model.rows().len(), 0);
    press(&mut ui, Key::Enter);
    assert_eq!(ui.state.selection, None);
    press(&mut ui, Key::Escape);
    press(&mut ui, Key::PageDown);
    assert_eq!(ui.state.model.index(), 7);
    press(&mut ui, Key::Enter);
    assert_eq!(ui.state.selection, Some(8));
}

#[test]
fn folder_mode_keeps_query_and_focus_after_refresh() {
    let mut ui = start();
    ui.key(KeyEvent {
        key: Key::Command('e'),
        mods: Mods {
            cmd: true,
            ctrl: true,
            ..Default::default()
        },
    });
    ui.frame(1.0 / 60.0);
    assert!(ui.state.model.folders_only);
    assert_eq!(ui.state.model.rows().len(), 2);
    press(&mut ui, Key::Text("wd".into()));
    assert_eq!(ui.state.model.selected().unwrap().title, "文档");
    ui.click("refresh");
    ui.frame(1.0 / 60.0);
    assert_eq!(ui.state.model.rows().len(), 1);
    ui.click("folders");
    ui.frame(1.0 / 60.0);
    assert!(!ui.state.model.folders_only);
    assert_eq!(ui.state.query.text, "wd");
    press(&mut ui, Key::Escape);
    press(&mut ui, Key::Text("Edge".into()));
    assert_eq!(ui.state.model.selected().unwrap().process, "msedge");
}

#[test]
fn mouse_activates_the_visible_row_even_if_another_is_selected() {
    let mut ui = start();
    press(&mut ui, Key::Text("explorer".into()));
    assert_eq!(ui.state.model.rows().len(), 2);
    ui.click("window-7-16");
    ui.frame(1.0 / 60.0);
    assert_eq!(ui.state.selection, Some(7));
}
fn click(ui: &mut Runtime<State>, name: &str) {
    assert!(ui.find(name).is_some(), "missing control {name}");
    ui.click(name);
    ui.frame(1. / 60.);
}
fn modified(ui: &mut Runtime<State>, key: Key, ctrl: bool, shift: bool) {
    ui.key(KeyEvent {
        key,
        mods: Mods {
            cmd: ctrl,
            ctrl,
            shift,
            ..Default::default()
        },
    });
    ui.frame(1. / 60.);
}
#[test]
fn settings_return_to_search_without_stealing_shortcuts_by_default() {
    let mut ui = start();
    assert!(!ui.state.prefs.on(Setting::AltTab));
    assert!(!ui.state.prefs.on(Setting::WinTab));
    press(&mut ui, Key::Text("edge".into()));
    click(&mut ui, "settings");
    assert_eq!(ui.state.page, Page::Settings);
    click(&mut ui, "option-AltTab");
    click(&mut ui, "option-Sidebar");
    assert!(ui.state.prefs.on(Setting::AltTab));
    click(&mut ui, "done");
    assert_eq!(ui.state.page, Page::List);
    assert!(ui.find("quick-0").is_none());
    assert_eq!(ui.state.query.text, "edge");
    press(&mut ui, Key::Escape);
    press(&mut ui, Key::Text("wd".into()));
    assert_eq!(ui.state.model.selected().unwrap().title, "文档");
}
#[test]
fn apps_and_files_reject_stale_results_and_preserve_identity() {
    let mut ui = start();
    click(&mut ui, "apps");
    assert_eq!(ui.state.count(), 6);
    press(&mut ui, Key::Text("jsq".into()));
    assert_eq!(ui.state.items[0].title, "计算器");
    let id = ui.state.revision;
    let late = ui.state.items.clone();
    press(&mut ui, Key::Escape);
    click(&mut ui, "files");
    assert_eq!(ui.state.count(), 0);
    press(&mut ui, Key::Text("项目".into()));
    assert_eq!(ui.state.count(), 2);
    assert!(!ui.state.receive(id, late, true));
    press(&mut ui, Key::Down);
    let selected = ui.state.selected();
    let mut rows = ui.state.items.clone();
    rows.reverse();
    assert!(ui.state.receive(ui.state.revision, rows, true));
    assert_eq!(ui.state.selected(), selected);
    assert_eq!(ui.state.model.index(), 0);
    assert!(ui.state.items.iter().all(|item| item.kind == Kind::File));
}
#[test]
fn action_menu_and_priority_keep_the_same_window() {
    let mut ui = start();
    let target = ui.state.selected();
    press(&mut ui, Key::Right);
    assert_eq!(ui.state.page, Page::Actions);
    assert!(ui.find("action-Minimize").is_some());
    modified(&mut ui, Key::Command('p'), true, true);
    assert_eq!(ui.state.page, Page::List);
    assert_eq!(ui.state.model.index(), 0);
    assert_eq!(ui.state.selected(), target);
    assert_eq!(ui.state.shortcuts[0].process, "explorer");
    click(&mut ui, "sort");
    assert_eq!(ui.state.prefs.sort, preferences::Sort::Focus);
    assert_eq!(ui.state.selected(), target);
    modified(&mut ui, Key::Command('b'), true, true);
    assert!(!ui.state.shortcuts.iter().any(|e| e.folder));
    assert_eq!(ui.state.selected(), target);
    modified(&mut ui, Key::Command('u'), true, true);
    assert!(ui.state.prefs.priority.is_empty());
}
#[test]
fn key_repeat_cannot_confirm_end_task() {
    let mut ui = start();
    modified(&mut ui, Key::Delete, false, true);
    let first = ui.state.confirm;
    assert!(first.is_some());
    modified(&mut ui, Key::Delete, false, true);
    assert_eq!(ui.state.confirm, first);
    press(&mut ui, Key::Escape);
    assert!(ui.state.confirm.is_none());
    assert_eq!(ui.state.page, Page::List);
}
#[test]
fn digit_space_and_function_keys_activate_the_intended_target() {
    let mut ui = start();
    modified(&mut ui, Key::Command('3'), true, false);
    assert_eq!(ui.state.selection, Some(3));
    let mut ui = start();
    press(&mut ui, Key::Text(" ".into()));
    assert_eq!(ui.state.selection, Some(2));
    let mut ui = start();
    press(&mut ui, Key::Function(1));
    assert_eq!(ui.state.selection, Some(1));
}
#[test]
fn hover_does_not_scroll_a_different_target_under_the_pointer() {
    let mut ui = start();
    let rows = ui.state.visible();
    ui.state.hover(5);
    assert_eq!(ui.state.visible(), rows);
    assert_eq!(ui.state.model.index(), 5);
    press(&mut ui, Key::Down);
    assert!(ui.state.visible().contains(&6));
}

fn wheel(ui: &mut Runtime<State>, delta: i32) {
    ui.wheel_event(
        rune::WheelEvent::new(0., -40. * delta as f32)
            .at(320., 230.)
            .precise(false)
            .notch(true),
    );
}

#[test]
fn wheel_reversals_keep_exactly_one_icon_per_visible_row() {
    let mut ui = app().headless_runtime(SIZE, Env::new(true, 1.0));
    ui.set_strict_keys(true);
    ui.set_paint_keep_strict(true);
    for e in &mut ui.state.original {
        e.folder = false;
        let pixels = Pixels::from_rgba(32, 32, [e.pid as u8, 90, 210, 255].repeat(32 * 32));
        ui.state.icons.insert((e.hwnd, e.pid), pixels);
    }
    ui.state.organize();
    ui.frame(0.);
    // Inspect the very next paint. Waiting for springs to settle hides the bug.
    for delta in [1, 1, 1, 1, -1, 1, -1, -1, -1, -1] {
        let previous = ui.state.model.index();
        wheel(&mut ui, delta);
        let frame = ui.frame_snapshot(1. / 120.).snapshot;
        assert_eq!(
            ui.state.model.index(),
            previous.checked_add_signed(delta as isize).unwrap()
        );
        let icons: Vec<_> = frame
            .commands
            .iter()
            .filter_map(|cmd| match cmd {
                rune::PaintCommand::Image { rect, rgba8, .. } if rect[2] == 32. => {
                    Some((*rect, rgba8[0]))
                }
                _ => None,
            })
            .collect();
        assert_eq!(icons.len(), VISIBLE, "{icons:?}");
        let rows: Vec<_> = ui
            .elements()
            .into_iter()
            .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("window-")))
            .collect();
        assert_eq!(rows.len(), VISIBLE);
        for (row, (icon, pid)) in rows.iter().zip(icons) {
            assert!(row.key.as_ref().unwrap().ends_with(&format!("-{pid}")));
            assert!(!row.exiting);
            assert_eq!(row.rect, row.target);
            assert_eq!(icon[1] + icon[3] / 2., row.rect[1] + row.rect[3] / 2.);
        }
    }
}

#[test]
fn switching_settings_replaces_the_entire_list_on_the_first_frame() {
    let mut ui = start();
    ui.set_strict_keys(true);
    for _ in 0..3 {
        wheel(&mut ui, 1);
        ui.frame(1. / 120.);
        click(&mut ui, "settings");
        assert_eq!(ui.state.page, Page::Settings);
        assert!(ui.elements().iter().all(|e| !e.exiting));
        press(&mut ui, Key::Escape);
        assert_eq!(ui.state.page, Page::List);
        assert!(ui.elements().iter().all(|e| !e.exiting));
    }
}

#[test]
fn wheel_after_hover_never_scrolls_the_list_in_reverse() {
    let mut ui = start();
    press(&mut ui, Key::End);
    let first = ui.state.visible().start;
    ui.state.hover(first);
    wheel(&mut ui, 1);
    ui.frame(1. / 60.);
    assert_eq!(ui.state.model.index(), first + 1);
    assert_eq!(ui.state.visible().start, first);
    press(&mut ui, Key::Home);
    ui.state.hover(VISIBLE - 1);
    wheel(&mut ui, -1);
    ui.frame(1. / 60.);
    assert_eq!(ui.state.model.index(), VISIBLE - 2);
    assert_eq!(ui.state.visible().start, 0);
}

#[test]
fn local_screen_can_filter_windows_without_changing_the_query() {
    let mut ui = start();
    ui.state.screen_count = 2;
    ui.state.screens = HashMap::from([(2, 2), (7, 1)]);
    press(&mut ui, Key::Text("explorer".into()));
    click(&mut ui, "local");
    assert_eq!(ui.state.query.text, "explorer");
    assert_eq!(ui.state.window_count(), 1);
    assert_eq!(ui.state.model.selected().unwrap().hwnd, 7);
    modified(&mut ui, Key::Command('d'), true, true);
    assert_eq!(ui.state.window_count(), 2);
}
#[test]
fn jump_accepts_only_folders_and_does_not_expose_normal_actions() {
    let mut ui = start();
    ui.state.scope = Scope::Jump;
    ui.state.recent = vec!["/Projects".into(), "/Work".into(), "/work".into()];
    ui.state.filter();
    press(&mut ui, Key::Text("/Work".into()));
    assert_eq!(ui.state.count(), 1);
    assert_eq!(ui.state.items[0].path, PathBuf::from("/Work"));
    assert!(ui.find("navigate").is_some());
    assert!(ui.find("settings").is_none());
    press(&mut ui, Key::Right);
    assert_eq!(ui.state.page, Page::List);
    modified(&mut ui, Key::Command('e'), true, false);
    assert_eq!(ui.state.scope, Scope::Jump);
    press(&mut ui, Key::Escape);
    assert_eq!(ui.state.count(), 2);
    assert!(ui.state.items.iter().all(|item| item.kind == Kind::Folder));
}
#[test]
fn drag_hit_testing_includes_only_visible_rows_and_sidebar_entries() {
    let ui = start();
    let s = &ui.state;
    assert_eq!(view::drag_row(s, 55., 154.), Some(0));
    assert_eq!(view::drag_row(s, 55., 194.), Some(1));
    assert_eq!(view::drag_row(s, 280., 442.), Some(5));
    assert_eq!(view::drag_row(s, 280., 169.), None);
    assert_eq!(view::drag_row(s, 142., 184.), None);
    assert_eq!(view::drag_row(s, 550., 469.), None);
}

#[test]
fn file_actions_target_the_selected_result_and_preserve_text_shortcuts() {
    use files::Command::*;
    let mut ui = start();
    click(&mut ui, "files");
    press(&mut ui, Key::Text("项目".into()));
    press(&mut ui, Key::Down);
    let target = ui.state.selected().unwrap();
    for action in [Copy, MoveTo] {
        click(&mut ui, &format!("quick-{action:?}"));
        assert_eq!(ui.state.file_feedback, Some(action.feedback()));
        assert_eq!(ui.state.selected().as_ref(), Some(&target));
    }
    for action in [Cut, Copy, Path, CopyTo, MoveTo] {
        click(&mut ui, "more");
        click(&mut ui, &format!("file-{action:?}"));
        assert_eq!(ui.state.page, Page::List);
        assert_eq!(ui.state.file_feedback, Some(action.feedback()));
        assert_eq!(ui.state.selected().as_ref(), Some(&target));
    }
    for (key, shift, action) in [
        ('c', false, Copy),
        ('x', false, Cut),
        ('c', true, Path),
        ('m', true, MoveTo),
    ] {
        modified(&mut ui, Key::Command(key), true, shift);
        assert_eq!(ui.state.file_feedback, Some(action.feedback()));
    }
    press(&mut ui, Key::Up);
    modified(&mut ui, Key::Command('a'), true, false);
    modified(&mut ui, Key::Command('c'), true, false);
    assert_eq!(ui.state.file_feedback, None);
    assert_eq!(ui.state.query.text, "项目");
}

#[test]
fn only_search_results_for_files_and_directories_offer_file_commands() {
    let mut ui = start();
    assert!(ui.find("quick-Copy").is_none());
    click(&mut ui, "apps");
    assert!(ui.find("quick-MoveTo").is_none());
    click(&mut ui, "more");
    assert!(ui.find("file-Cut").is_none());
    press(&mut ui, Key::Escape);
    click(&mut ui, "files");
    press(&mut ui, Key::Text("folder:项目".into()));
    assert_eq!(ui.state.items[0].kind, Kind::Folder);
    click(&mut ui, "quick-Copy");
    assert_eq!(
        ui.state.file_feedback,
        Some(files::Command::Copy.feedback())
    );
    ui.state.scope = Scope::Jump;
    ui.state.recent = vec!["/Projects".into()];
    press(&mut ui, Key::Escape);
    assert!(ui.find("quick-Copy").is_none());
    modified(&mut ui, Key::Command('m'), true, true);
    assert_eq!(ui.state.file_feedback, None);
}

#[test]
fn cancelled_picker_resumes_by_path_unless_the_user_navigates() {
    let mut ui = start();
    click(&mut ui, "files");
    press(&mut ui, Key::Text("项目".into()));
    let rows = ui.state.items.clone();
    let id = ui.state.revision;
    ui.state.resume_file = Some(rows[1].clone());
    assert!(ui.state.receive(id, vec![], false));
    assert!(ui.state.receive(id, rows.clone(), true));
    assert_eq!(ui.state.model.index(), 1);
    ui.state.resume_file = Some(rows[1].clone());
    press(&mut ui, Key::Up);
    assert!(ui.state.receive(id, rows, true));
    assert_eq!(ui.state.model.index(), 0);
}

#[test]
fn bluetooth_search_connection_and_confirmation_are_separate_from_main_search() {
    let mut ui = start();
    press(&mut ui, Key::Text("edge".into()));
    let prior = ui.state.selected();
    click(&mut ui, "bluetooth");
    assert_eq!(ui.state.bt.count(), 5);
    press(&mut ui, Key::Text("Travel".into()));
    assert_eq!(ui.state.bt.count(), 1);
    let id = ui.state.bt.row(0).unwrap().id;
    assert!(!ui.state.bt.row(0).unwrap().connected);
    click(&mut ui, &format!("connect-{id}"));
    assert!(ui.state.bt.row(0).unwrap().connected);
    press(&mut ui, Key::Enter);
    press(&mut ui, Key::Enter);
    assert!(ui.state.bt.row(0).unwrap().connected);
    assert_eq!(ui.state.bt.confirm.map(|p| p.0), Some(id));
    press(&mut ui, Key::Escape);
    assert!(ui.state.bt.confirm.is_none());
    assert_eq!(ui.state.bt.query.text, "Travel");
    press(&mut ui, Key::Enter);
    modified(&mut ui, Key::Enter, true, false);
    assert!(!ui.state.bt.row(0).unwrap().connected);
    press(&mut ui, Key::Escape);
    press(&mut ui, Key::Escape);
    assert_eq!(ui.state.page, Page::List);
    assert_eq!(ui.state.query.text, "edge");
    assert_eq!(ui.state.selected(), prior);
    modified(&mut ui, Key::Command('b'), true, false);
    assert_eq!(ui.state.page, Page::Bluetooth);
    press(&mut ui, Key::End);
    let selected = ui.state.bt.row(ui.state.bt.index).unwrap().id;
    press(&mut ui, Key::Enter);
    let device = ui.state.bt.row(ui.state.bt.index).unwrap();
    assert_eq!(device.id, selected);
    assert!(device.connected);
}

fn search_projects() -> Runtime<State> {
    let mut ui = start();
    click(&mut ui, "files");
    press(&mut ui, Key::Text("项目".into()));
    assert_eq!(ui.state.count(), 2);
    ui
}

#[test]
fn file_click_selects_and_only_double_click_or_enter_opens() {
    let mut ui = search_projects();
    let file = ui.state.items[1].clone();
    let key = view::result_key(ui.state.revision, &file);
    click(&mut ui, &key);
    assert_eq!(ui.state.model.index(), 1);
    assert_eq!(ui.state.opened, None);
    click(&mut ui, &key);
    assert_eq!(ui.state.opened, Some((file.clone(), false)));

    let mut ui = search_projects();
    modified(&mut ui, Key::Command('2'), true, false);
    assert_eq!(ui.state.model.index(), 1);
    assert_eq!(ui.state.opened, None);
    press(&mut ui, Key::Enter);
    assert_eq!(ui.state.opened, Some((file, false)));
}

#[test]
fn menu_keys_stay_on_one_file_and_execute_the_highlight() {
    use files::Command::*;
    let mut ui = search_projects();
    press(&mut ui, Key::Down);
    let target = ui.state.selected();
    for (i, command) in [Copy, Cut, Path, CopyTo, MoveTo].into_iter().enumerate() {
        modified(&mut ui, Key::Function(10), false, true);
        assert!(ui.state.valid_menu());
        assert!(ui.find("query").is_none());
        for _ in 0..=i {
            press(&mut ui, Key::Down);
        }
        assert_eq!(ui.state.actions.cursor, i + 1);
        press(&mut ui, Key::Enter);
        assert_eq!(ui.state.file_feedback, Some(command.feedback()));
        assert_eq!(ui.state.page, Page::List);
        assert_eq!(ui.state.selected(), target);
        assert_eq!(ui.state.opened, None);
    }
    press(&mut ui, Key::ContextMenu);
    press(&mut ui, Key::End);
    press(&mut ui, Key::Tab);
    assert_eq!(ui.state.actions.cursor, 0);
    modified(&mut ui, Key::Tab, false, true);
    press(&mut ui, Key::Up);
    assert_eq!(ui.state.actions.cursor, 5);
    press(&mut ui, Key::Text("other".into()));
    modified(&mut ui, Key::Command('1'), true, false);
    assert_eq!(ui.state.selected(), target);
    assert_eq!(ui.state.query.text, "项目");
    assert_eq!(ui.state.opened, None);
    press(&mut ui, Key::Left);
    assert_eq!(ui.state.page, Page::List);
    assert_eq!(ui.state.selected(), target);
    press(&mut ui, Key::Right);
    press(&mut ui, Key::End);
    press(&mut ui, Key::Enter);
    assert_eq!(ui.state.opened, Some((ui.state.items[1].clone(), true)));
}

#[test]
fn stale_menu_never_acts_on_a_replacement_and_escape_keeps_the_query() {
    let mut ui = search_projects();
    click(&mut ui, "more");
    press(&mut ui, Key::Down);
    let mut rows = ui.state.items.clone();
    rows.reverse();
    assert!(ui.state.receive(ui.state.revision, rows.clone(), true));
    assert!(ui.state.valid_menu());
    rows.pop();
    assert!(ui.state.receive(ui.state.revision, rows, true));
    assert!(!ui.state.valid_menu());
    press(&mut ui, Key::Enter);
    assert_eq!(ui.state.opened, None);
    assert_eq!(ui.state.file_feedback, None);
    press(&mut ui, Key::Escape);
    assert_eq!(ui.state.query.text, "项目");
    assert_eq!(ui.state.page, Page::List);
}

#[test]
fn tab_switches_scopes_and_menu_arrows_only_move_menu_focus() {
    let mut ui = start();
    let selected = ui.state.selected();
    press(&mut ui, Key::Right);
    press(&mut ui, Key::Right);
    assert_eq!(ui.state.actions.cursor, menu::COLUMN);
    press(&mut ui, Key::Left);
    press(&mut ui, Key::End);
    press(&mut ui, Key::Enter);
    assert!(ui.state.confirm.is_some());
    press(&mut ui, Key::Enter);
    assert!(ui.state.confirm.is_some());
    press(&mut ui, Key::Up);
    assert_eq!(ui.state.confirm, None);
    press(&mut ui, Key::Escape);
    assert_eq!(ui.state.selected(), selected);
    modified(&mut ui, Key::Command('s'), true, false);
    assert_eq!(ui.state.prefs.sort, preferences::Sort::Focus);
    ui.state.prefs.toggle(Setting::Apps);
    for expected in [Scope::Folders, Scope::Files, Scope::All] {
        modified(&mut ui, Key::Tab, true, false);
        assert_eq!(ui.state.scope, expected);
    }
    modified(&mut ui, Key::Tab, true, true);
    assert_eq!(ui.state.scope, Scope::Files);
}

fn compose(ui: &mut Runtime<State>, text: &str) {
    ui.ime(rune::Ime::Preedit(
        text.to_owned(),
        Some((text.len(), text.len())),
        vec![],
    ));
    ui.frame(1. / 60.);
}

#[test]
fn marked_pinyin_filters_before_commit_without_executing_or_rewriting_the_edit() {
    let mut ui = start();
    compose(&mut ui, "xia'zai");
    assert_eq!(ui.state.query.text, "");
    assert_eq!(ui.state.search_text(), "xiazai");
    assert_eq!(ui.state.window_count(), 1);
    assert_eq!(ui.state.model.selected().unwrap().title, "下载");
    let id = ui.state.revision;
    compose(&mut ui, "xia'zai");
    assert_eq!(ui.state.revision, id);
    press(&mut ui, Key::Enter);
    assert_eq!(ui.state.selection, None);
    compose(&mut ui, "");
    assert_eq!(ui.state.window_count(), 8);
    assert_eq!(ui.state.search_text(), "");
    click(&mut ui, "apps");
    for marked in ["fei", "fei’shu", "飞shu", "飞书"] {
        compose(&mut ui, marked);
        assert_eq!(ui.state.count(), 1, "{marked}");
        assert_eq!(ui.state.items[0].title, "飞书");
    }
    ui.ime(rune::Ime::Commit("飞书".into()));
    ui.frame(1. / 60.);
    assert_eq!(ui.state.query.text, "飞书");
    assert_eq!(ui.state.search_text(), "飞书");
    assert!(ui.state.preedit.is_none());
    assert_eq!(ui.state.opened, None);
}

#[test]
fn composition_replaces_only_the_selection_and_cancellation_undoes_the_preview() {
    let mut ui = search_projects();
    modified(&mut ui, Key::Command('a'), true, false);
    compose(&mut ui, "yuan'xing");
    assert_eq!(ui.state.query.text, "项目");
    assert_eq!(ui.state.count(), 1);
    assert_eq!(ui.state.items[0].title, "项目原型.png");
    let old = ui.state.revision;
    let late = ui.state.items.clone();
    compose(&mut ui, "");
    assert!(!ui.state.receive(old, late, true));
    assert_eq!(ui.state.count(), 2);
    assert_eq!(ui.state.query.text, "项目");
    click(&mut ui, "bluetooth");
    compose(&mut ui, "yin'xiang");
    assert_eq!(ui.state.bt.count(), 1);
    assert_eq!(ui.state.bt.row(0).unwrap().name, "客厅音箱");
    compose(&mut ui, "");
    assert_eq!(ui.state.bt.count(), 5);
}
