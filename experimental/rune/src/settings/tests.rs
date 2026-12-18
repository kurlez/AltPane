use crate::{Key, KeyEvent, Page, SIZE, Setting, app};
use rune::{Env, Mods};

#[test]
fn settings_own_navigation_and_toggling_even_after_a_click_or_rebuild() {
    let mut ui = app().headless_runtime(SIZE, Env::new(true, 1.0));
    ui.frame(0.);
    let press = |ui: &mut rune::Runtime<crate::State>, key: Key, mods: Mods| {
        ui.key(KeyEvent { key, mods });
        ui.frame(1. / 60.);
    };
    press(&mut ui, Key::Text("edge".into()), Mods::NONE);
    ui.click("settings");
    ui.frame(1. / 60.);
    press(&mut ui, Key::Tab, Mods::SHIFT);
    assert_eq!(ui.state.setting_index, Setting::ALL.len() - 1);
    press(&mut ui, Key::Tab, Mods::NONE);
    assert_eq!(ui.state.setting_index, 0);
    for key in [Key::Left, Key::Up, Key::Right, Key::Right, Key::Down] {
        press(&mut ui, key, Mods::NONE);
    }
    assert_eq!(Setting::ALL[ui.state.setting_index], Setting::WinAlone);
    press(&mut ui, Key::Enter, Mods::NONE);
    assert!(ui.state.prefs.on(Setting::WinAlone));
    press(&mut ui, Key::Left, Mods::NONE);
    press(&mut ui, Key::Down, Mods::NONE);
    assert_eq!(Setting::ALL[ui.state.setting_index], Setting::SmartTab);
    assert!(ui.state.prefs.on(Setting::SmartTab));
    press(&mut ui, Key::Text(" ".into()), Mods::NONE);
    assert!(!ui.state.prefs.on(Setting::SmartTab));
    assert!(!ui.state.prefs.on(Setting::AltTab));
    ui.click("option-Sidebar");
    ui.frame(1. / 60.);
    assert!(!ui.state.prefs.on(Setting::Sidebar));
    press(&mut ui, Key::Text(" ".into()), Mods::NONE);
    assert!(ui.state.prefs.on(Setting::Sidebar));
    press(&mut ui, Key::End, Mods::NONE);
    assert_eq!(ui.state.setting_index, Setting::ALL.len() - 1);
    press(&mut ui, Key::Up, Mods::NONE);
    press(&mut ui, Key::Right, Mods::NONE);
    press(&mut ui, Key::Down, Mods::NONE);
    assert_eq!(ui.state.setting_index, Setting::ALL.len() - 1);
    press(&mut ui, Key::Home, Mods::NONE);
    assert_eq!(ui.state.setting_index, 0);
    press(&mut ui, Key::Text("x".into()), Mods::NONE);
    assert_eq!(ui.state.page, Page::Settings);
    press(&mut ui, Key::Escape, Mods::NONE);
    assert_eq!(ui.state.page, Page::List);
    assert_eq!(ui.state.query.text, "edge");
}
