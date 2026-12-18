use crate::{State, icons, model::Model, native, search_field};
use rune::{
    Align, App, AppHandle, CloseResponse, DisplayTarget, OverlayPlacement, ScreenEdge, Tray,
    TrayEvent, TrayIcon, TrayItem, TraySpec, Tx, WindowOptions,
};

const APP_ID: &str = "io.github.kurlez.AltPaneRune";

fn place(window: &AppHandle<State>) {
    window.place(
        DisplayTarget::UnderPointer,
        OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: 120.0,
            align: Align::Center,
            inset: 0.0,
        },
    );
}

impl State {
    fn summon(&mut self, tx: &mut Tx) {
        if self.me.is_visible() && self.me.is_minimized() != Some(true) {
            self.step(1);
        } else {
            let foreground = native::foreground();
            self.loader.reset();
            self.icons.clear();
            self.query = search_field();
            self.wheel = 0.0;
            self.model = Model::new(native::snapshot(), foreground);
            self.update_list();
            place(&self.me);
        }
        self.me.open();
        tx.focus_when_shown("query", false);
    }
}

fn tray_icon() -> TrayIcon {
    let mut pixels = vec![0; 32 * 32 * 4];
    for y in 4..28 {
        for x in 1..31 {
            let offset = (y * 32 + x) * 4;
            let color = match x {
                1..=11 => [88, 213, 185, 255],
                15..=30 => [108, 155, 255, 255],
                _ => continue,
            };
            pixels[offset..offset + 4].copy_from_slice(&color);
        }
    }
    TrayIcon::rgba(32, 32, pixels)
}

fn make_tray(me: AppHandle<State>) -> Option<Tray> {
    let spec = TraySpec::new(APP_ID, "AltPane Rune", tray_icon())
        .tooltip("AltPane Rune  ·  Ctrl+Alt+Space")
        .menu(vec![
            TrayItem::action("open", "切换窗口"),
            TrayItem::Separator,
            TrayItem::action("quit", "退出 AltPane Rune"),
        ]);
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => me.update(State::summon),
        TrayEvent::Menu(id) if id == "open" => me.update(State::summon),
        TrayEvent::Menu(id) if id == "quit" => me.quit(),
        _ => {}
    })
    .ok()
}

pub fn run(app: App<State>) {
    rune::set_app_id(APP_ID);
    if !rune::single_instance(APP_ID) {
        return;
    }
    let me = app.handle();
    let tray = make_tray(me.clone());
    let resident = tray.is_some();
    let foreground = native::foreground();
    place(&me);
    let ready = me.clone();
    app.keep_running()
        .window_options(
            // Transparent HWNDs require a working GPU in Rune. Opaque windows
            // can present immediately on the CPU and switch to a GPU when ready.
            WindowOptions::launcher_panel()
                .transparent(false)
                .visible(true)
                .always_on_top(true)
                .windows(|w| w.tool_window(true).undecorated_shadow(true)),
        )
        .init(move || {
            let mut state = State {
                model: Model::new(native::snapshot(), foreground),
                query: search_field(),
                icons: Default::default(),
                error: None,
                wheel: 0.0,
                loader: icons::Loader::new(me.clone()),
                me,
                resident,
                shortcut_failed: false,
            };
            state.update_list();
            state
        })
        .global_shortcut("ctrl+alt+space", State::summon)
        .on_ready(move |_| {
            ready.update(|s, tx| {
                s.shortcut_failed = !s.me.take_shortcut_errors().is_empty();
                tx.focus_when_shown("query", false);
            })
        })
        .on_reopen(|s, _, tx| {
            s.summon(tx);
            true
        })
        .on_focus(|s, focused, tx| {
            if !focused && s.me.is_visible() {
                s.dismiss(tx);
            }
        })
        .on_close_request(|s, tx| {
            s.dismiss(tx);
            CloseResponse::Defer
        })
        .run();
    drop(tray);
}
