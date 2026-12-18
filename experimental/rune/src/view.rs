mod actions;
mod devices;
mod symbols;
use crate::files::Command;
use crate::preferences::Priority;
use crate::*;
use rune::{Color, Cx, El, SurfaceFit, TextStyle, Tx, col, el, row, spacer, text, text_input};

pub(crate) fn ink() -> Color {
    Color::srgb(0xf1f5fc)
}
fn muted() -> Color {
    Color::srgb(0xa0adc1)
}
pub(crate) fn accent() -> Color {
    Color::srgb(0x70dfc3)
}
fn rule() -> El {
    el().h(1.0).w_full().fill(Color::srgb(0x303948))
}
pub(crate) fn small(label: impl Into<String>) -> El {
    text(label.into())
        .font(TextStyle::new(12.0, 480.0))
        .color(muted())
}

fn cap(label: &str) -> El {
    el().h(22.0)
        .px(6.0)
        .center()
        .radius(5.0)
        .fill(Color::srgb(0x252f40))
        .border(1.0, Color::srgb(0x374357))
        .child(small(label.to_owned()).color(ink()))
}

fn search(s: &State) -> El {
    let count = s.count();
    let pos = if count == 0 { 0 } else { s.model.index() + 1 };
    let lens = el()
        .size(20.0, 20.0)
        .child(el().size(15.0, 15.0).radius(7.5).border(2.0, accent()))
        .child(
            el().pin(Some(12.0), Some(15.0), None, None)
                .size(8.0, 2.0)
                .radius(1.0)
                .fill(accent())
                .rotate(std::f32::consts::FRAC_PI_4),
        );
    let hint = match s.scope {
        Scope::All => "搜索窗口、应用或文档",
        Scope::Folders => "搜索资源管理器窗口或路径",
        Scope::Apps => "搜索已安装应用",
        Scope::Files => "搜索文件，输入 folder: 查找文件夹",
        Scope::Jump => "搜索文件夹，或输入完整路径",
    };
    let field = text_input(&s.query, TextStyle::new(17.0, 450.0).lh(28.0))
        .key("query")
        .label("搜索窗口")
        .single_line()
        .grow(1.0)
        .color(ink())
        .placeholder(hint, muted())
        .on_edit(|s: &mut State| &mut s.query)
        .on_input_key(State::key)
        .on_input_change(State::search)
        .on_submit(State::submit);
    row()
        .w_full()
        .h(62.0)
        .px(22.0)
        .gap(14.0)
        .center_y()
        .window_drag()
        .child(lens)
        .child(field)
        .child(small(format!("{pos} / {count}")))
        .child(
            cap("Esc")
                .key("escape")
                .label("清空或隐藏")
                .hover_fill(Color::srgb(0x394960))
                .on_press(State::escape),
        )
}

// Explorer rows and directory results should never depend on shell image
// loading or a particular GPU backend. Use the same drawing at both sizes.
fn folder_icon(size: f32) -> El {
    let scale = size / 32.;
    let part = |x: f32, y: f32, w: f32, h: f32, radius: f32, color| {
        el().pin(Some(x * scale), Some(y * scale), None, None)
            .size(w * scale, h * scale)
            .radius(radius * scale)
            .fill(Color::srgb(color))
    };
    el().size(size, size)
        .child(part(1., 4., 13., 9., 2.5, 0xf3aa39))
        .child(part(1., 7., 30., 20., 3., 0xf3aa39))
        .child(part(3., 10., 26., 11., 1.5, 0xfff1cf))
        .child(part(1., 13., 30., 15., 3., 0xffcd65))
}

fn window_icon(s: &State, e: &Entry, size: f32) -> El {
    if e.folder {
        return folder_icon(size);
    }
    s.icons.get(&(e.hwnd, e.pid)).map_or_else(
        || symbols::window(e, size),
        |pixels| el().size(size, size).pixels_fit(pixels, SurfaceFit::Fit),
    )
}
fn tile(name: &str) -> El {
    initial(name, 32.)
}
fn initial(name: &str, size: f32) -> El {
    let colors = [0x357bd9, 0x7054be, 0x168374, 0x976135, 0x485fc0, 0x336482];
    let slot = name
        .bytes()
        .fold(0usize, |hash, b| (hash * 31 + b as usize) % colors.len());
    let letter = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    el().size(size, size)
        .radius(size * 0.23)
        .center()
        .fill(Color::srgb(colors[slot]))
        .child(
            text(letter)
                .font(TextStyle::new(size * 0.53, 650.0))
                .color(Color::WHITE),
        )
}

fn button(title: &str, selected: bool) -> El {
    el().h(27.)
        .px(10.)
        .radius(6.)
        .center()
        .fill(if selected {
            Color::srgb(0x234742)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(Color::srgb(0x2b394c))
        .child(small(title.to_string()).color(if selected { accent() } else { muted() }))
}

fn toolbar(s: &State) -> El {
    let mut tabs = row().w_full().center_y().px(12.).gap(4.).h(40.);
    if s.scope == Scope::Jump {
        return tabs
            .child(small("  文件对话框   /   已打开和最近使用的文件夹"))
            .child(spacer())
            .child(
                button("跳转  ↵", true)
                    .key("navigate")
                    .on_press(State::submit),
            )
            .child(
                button("刷新", false)
                    .key("refresh")
                    .on_press(State::refresh),
            );
    }
    for (label, key, scope) in [
        ("全部", "all", Scope::All),
        ("文件夹", "folders", Scope::Folders),
        ("应用", "apps", Scope::Apps),
        ("文件", "files", Scope::Files),
    ] {
        if !s.scope_enabled(scope) {
            continue;
        }
        tabs = tabs.child(button(label, s.scope == scope).key(key).on_press(
            move |s: &mut State, tx: &mut Tx| {
                if scope == Scope::Folders {
                    s.toggle_folders(tx);
                } else {
                    s.set_scope(scope, tx);
                }
            },
        ));
    }
    tabs = tabs.child(spacer());
    if s.screen_count > 1 && matches!(s.scope, Scope::All | Scope::Folders) {
        tabs = tabs.child(
            button("仅此屏", s.local_only)
                .key("local")
                .on_press(State::toggle_local),
        );
    }
    if matches!(s.scope, Scope::All | Scope::Folders) {
        tabs = tabs.child(
            button(&format!("{}  ↓", s.prefs.sort.label()), false)
                .key("sort")
                .on_press(State::next_sort),
        );
    }
    tabs.child(
        button("蓝牙", false)
            .key("bluetooth")
            .on_press(State::toggle_radio),
    )
    .child(
        button("刷新", false)
            .key("refresh")
            .on_press(State::refresh),
    )
    .child(
        button("设置", s.page == Page::Settings)
            .key("settings")
            .on_press(State::show_settings),
    )
}
fn fallback_item(s: &State, item: &Item) -> El {
    match (item.kind, s.item_icons.get(&item.path)) {
        (Kind::Folder, _) => folder_icon(32.),
        (_, Some(icon)) => el().size(32., 32.).pixels_fit(icon, SurfaceFit::Fit),
        (Kind::App, None) => s.running_app(item).map_or_else(
            || symbols::app(&item.title, 32.),
            |e| window_icon(s, e, 32.),
        ),
        (Kind::File, None) => tile(
            item.path
                .extension()
                .and_then(|n| n.to_str())
                .unwrap_or("文"),
        ),
    }
}
fn content(s: &State, pick: &Pick) -> (El, String, String, String) {
    match pick {
        Pick::Window(e) => {
            let name = e.process.to_lowercase();
            let priority = match s.prefs.priority.get(&name) {
                Some(Priority::Pin) => "  ·  已固定",
                Some(Priority::Rare) => "  ·  不常用",
                None => "",
            };
            let state = if e.minimized {
                "  ·  已最小化"
            } else {
                ""
            };
            let mut description = s
                .model
                .paths
                .get(&e.hwnd)
                .map(String::as_str)
                .unwrap_or(e.app_label())
                .to_owned();
            if s.prefs.sort == preferences::Sort::Focus {
                description.push_str(&format!(
                    "  ·  {:.0} 分钟",
                    s.report.minutes.get(&name).unwrap_or(&0.)
                ));
            }
            (
                window_icon(s, e, 32.),
                e.title.clone(),
                format!("{description}{priority}{state}"),
                s.model.codes.get(&e.hwnd).cloned().unwrap_or_default(),
            )
        }
        Pick::Item(item) => {
            let badge = match item.kind {
                Kind::App if s.running_app(item).is_some() => "已打开",
                Kind::App => "启动",
                Kind::File => "文件",
                Kind::Folder
                    if s.model
                        .paths
                        .values()
                        .any(|v| item.path == std::path::Path::new(v)) =>
                {
                    "打开中"
                }
                Kind::Folder => "文件夹",
            };
            (
                fallback_item(s, item),
                item.title.clone(),
                item.path.to_string_lossy().into_owned(),
                badge.to_owned(),
            )
        }
        Pick::Pair(a, b) => (
            window_icon(s, a, 32.),
            format!("{}  +  {}", a.title, b.title),
            format!("{}   ·   {}", a.app_label(), b.app_label()),
            "并排".into(),
        ),
    }
}
// Double-clicks are matched by element path. An index can be reused by a
// different file as the live results arrive, so use the actual file identity.
pub(crate) fn result_key(revision: u64, item: &Item) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    item.path.hash(&mut h);
    format!("result-{revision}-{:x}", h.finish())
}
fn item(s: &State, i: usize, pick: Pick) -> El {
    let selected = i == s.model.index();
    let (icon, title, subtitle, badge) = content(s, &pick);
    let label = col()
        .w(0.)
        .grow(1.)
        .gap(1.)
        .child(
            text(title.clone())
                .font(TextStyle::new(14., 540.).lh(20.))
                .color(ink())
                .truncate_fade(),
        )
        .child(
            small(subtitle)
                .color(if selected { accent() } else { muted() })
                .truncate_fade(),
        );
    let key = match &pick {
        Pick::Window(e) => format!("window-{}-{}", e.hwnd, e.pid),
        Pick::Pair(a, b) => format!("pair-{}-{}", a.hwnd, b.hwnd),
        Pick::Item(item) => result_key(s.revision, item),
    };
    let mut result = row()
        .key(key)
        .label(title)
        .h(54.)
        .w_full()
        .px(9.)
        .gap(10.)
        .radius(8.)
        .center_y()
        .fill(if selected {
            Color::srgb(0x213f43)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected {
            Color::srgb(0x25494a)
        } else {
            Color::srgb(0x222d3c)
        })
        .child(el().size(3., 26.).radius(1.5).fill(if selected {
            accent()
        } else {
            Color::TRANSPARENT
        }))
        .child(
            el().w(12.).center().child(
                small(if i < 10 {
                    ((i + 1) % 10).to_string()
                } else {
                    String::new()
                })
                .color(if selected { accent() } else { muted() }),
            ),
        )
        .child(icon)
        .child(label);
    if selected
        && s.scope != Scope::Jump
        && let Pick::Item(file) = &pick
        && file.kind != Kind::App
    {
        for action in [Command::Copy, Command::MoveTo] {
            let target = file.clone();
            result = result.child(
                button(action.label(), true)
                    .key(format!("quick-{action:?}"))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.do_file(&target, action, tx)),
            );
        }
    } else if !badge.is_empty() {
        result = result.child(small(badge).truncate_fade().color(if selected {
            accent()
        } else {
            muted()
        }));
    }
    if let Pick::Window(e) = &pick {
        if s.screen_count > 1
            && let Some(screen) = s.screens.get(&e.hwnd)
            && *screen != 0
        {
            result = result.child(small(format!("屏 {screen}")));
        }
        if s.prefs.on(Setting::Metrics)
            && let Some(load) = s.report.processes.get(&e.pid)
        {
            let load_color = if load.cpu >= 25.0 {
                Color::srgb(0xffb778)
            } else {
                muted()
            };
            result = result
                .child(
                    el().w(49.)
                        .center()
                        .child(small(format!("{:.1}%", load.cpu)).color(load_color)),
                )
                .child(el().w(63.).center().child(small(format!("{} MB", load.mb))));
        }
        let identity = e.clone();
        result = result.on_middle_press(move |s: &mut State, tx: &mut Tx| {
            if let Some(index) = s.find(&Pick::Window(identity.clone())) {
                s.select(index);
                s.action(Action::Close, tx);
            }
        });
    }
    if s.scope != Scope::Jump {
        let target = pick.clone();
        result = result.on_secondary_press(move |s: &mut State, _, tx| {
            if let Some(n) = s.find(&target) {
                s.menu(n, tx);
            }
        });
        if selected {
            result = result.child(
                el().size(25., 25.)
                    .radius(5.)
                    .center()
                    .hover_fill(Color::srgb(0x36605d))
                    .label("更多操作")
                    .key("more")
                    .child(text("···").font(TextStyle::new(15., 650.)).color(accent()))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.menu(i, tx)),
            );
        } else {
            result = result.child(el().w(25.));
        }
    }
    let result = result.on_hover(move |s: &mut State| {
        if s.prefs.on(Setting::Hover)
            && s.last_key.elapsed().as_millis() > 600
            && i != s.model.index()
            && s.page == Page::List
        {
            s.hover(i);
        }
    });
    if pick.file_result() && s.scope != Scope::Jump {
        let target = pick.clone();
        result
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if s.page == Page::List
                    && let Some(i) = s.find(&target)
                {
                    let first = s.visible().start;
                    s.select(i);
                    s.hover_first = Some(first);
                    tx.focus_when_shown("query", false);
                }
            })
            .on_double_press(move |s: &mut State, tx: &mut Tx| {
                if s.page == Page::List && s.selected().as_ref() == Some(&pick) {
                    s.activate(pick.clone(), false, false, false, tx);
                }
            })
    } else {
        result.on_press(move |s: &mut State, tx: &mut Tx| {
            if s.find(&pick).is_some() {
                s.activate(pick.clone(), tx.mods().shift, false, false, tx);
            }
        })
    }
}

fn sidebar(s: &State) -> El {
    let mut rail = col()
        .w(144.)
        .h_full()
        .padding(10.)
        .gap(3.)
        .fill(Color::srgb(0x161c28))
        .child(el().h(21.).px(7.).child(small("常用应用")));
    for (i, e) in s.shortcuts.iter().enumerate() {
        let entry = e.clone();
        let name = match entry.process.to_ascii_lowercase().as_str() {
            _ if entry.folder => "资源管理器",
            "windowsterminal" => "终端",
            "systemsettings" => "设置",
            "msedge" => "Edge",
            "notepad" => "记事本",
            "excel" => "Excel",
            "code" => "VS Code",
            _ => &entry.process,
        };
        let caption = small(name.to_owned())
            .w(0.)
            .grow(1.)
            .color(ink())
            .truncate_fade();
        rail = rail.child(
            row()
                .h(36.)
                .w_full()
                .center_y()
                .gap(6.)
                .px(4.)
                .radius(6.)
                .key(format!("quick-{i}"))
                .hover_fill(Color::srgb(0x263346))
                .child(window_icon(s, &entry, 18.))
                .child(caption)
                .child(small(format!("F{}", i + 1)).color(accent()))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.activate(Pick::Window(entry.clone()), false, false, false, tx)
                }),
        );
    }
    rail
}

fn results(s: &State) -> El {
    let mut list = col()
        .key("results")
        .w(0.)
        .grow(1.)
        .h_full()
        .padding(11.)
        .gap(2.)
        .on_wheel(|s: &mut State, ev, tx| {
            s.wheel -= ev.dy;
            if s.wheel.abs() >= 20. || (!ev.precise && ev.dy != 0.) {
                // Keep the selection highlight on the current row during rapid reversals.
                tx.color_motion(rune::Spring::NONE);
                s.step(if s.wheel > 0. { 1 } else { -1 }, false);
                s.wheel = 0.;
            }
            true
        });
    if s.count() == 0 {
        let label = if s.pending {
            "正在搜索…"
        } else if s.scope == Scope::Files && s.search_text().is_empty() {
            "输入文件名开始搜索"
        } else if s.scope == Scope::Jump && s.search_text().is_empty() {
            "输入目录名或完整路径"
        } else if s.scope == Scope::Folders && s.search_text().is_empty() {
            "没有打开的文件夹窗口"
        } else {
            "没有匹配的结果"
        };
        list = list
            .center()
            .child(text(label).font(TextStyle::new(16., 550.)).color(ink()))
            .child(small("按 Esc 返回，或点击刷新"));
    }
    for i in s.visible() {
        if let Some(pick) = s.pick(i) {
            list = list.child(item(s, i, pick));
        }
    }
    let mut body = row().h(356.).w_full();
    if s.sidebar() {
        body = body.child(sidebar(s));
    }
    body.child(list)
}

#[cfg(any(windows, test))]
pub fn drag_row(s: &State, x: f32, y: f32) -> Option<usize> {
    if s.sidebar() && (10.0..134.0).contains(&x) && y >= 138. {
        let offset = y - 138.;
        if offset % 39. >= 36. {
            return None;
        }
        let entry = s.shortcuts.get((offset / 39.) as usize)?;
        return s.find(&Pick::Window(entry.clone()));
    }
    let left = if s.sidebar() { 144. } else { 0. };
    if !(left + 11.0..crate::SIZE.0 - 11.).contains(&x)
        || !(115.0..449.).contains(&y)
        || (y - 115.) % 56. >= 54.
    {
        return None;
    }
    s.visible().nth(((y - 115.) / 56.) as usize)
}

fn footer(s: &State) -> El {
    let mark = row()
        .gap(2.)
        .child(el().size(6., 15.).radius(1.5).fill(accent()))
        .child(el().size(9., 15.).radius(1.5).fill(Color::srgb(0x6c9bff)));
    let mut foot = row()
        .w_full()
        .h(49.)
        .px(18.)
        .gap(8.)
        .center_y()
        .fill(Color::srgb(0x151b26))
        .child(mark)
        .child(text("AltPane").font(TextStyle::new(13., 650.)).color(ink()))
        .child(small("Rune"));
    if let Some(message) = s.notice() {
        return foot
            .child(spacer())
            .child(small(message).color(Color::srgb(0xffcb83)));
    }
    if s.page == Page::Actions {
        return foot
            .child(spacer())
            .child(cap("↑ ↓"))
            .child(small("选择操作"))
            .child(cap("Tab"))
            .child(small("下一项"))
            .child(cap("Enter"))
            .child(small("执行"))
            .child(cap("Esc"))
            .child(small("返回"));
    }
    if s.page == Page::Settings {
        return foot
            .child(spacer())
            .child(cap("方向键 / Tab"))
            .child(small("选择"))
            .child(cap("空格 / Enter"))
            .child(small("切换并保存"))
            .child(
                button("完成", true)
                    .key("done")
                    .on_press(State::show_settings),
            );
    }
    #[cfg(windows)]
    if s.desktop.paused {
        return foot
            .child(spacer())
            .child(small("已暂停接管系统快捷键"))
            .child(cap("Ctrl+Shift+H"))
            .child(small("恢复"));
    }
    if let Some(msg) = s.file_feedback {
        return foot.child(spacer()).child(small(msg).color(accent()));
    }
    if let Some(command) = s.file_busy {
        let msg = if command.picker() {
            "正在处理文件…"
        } else {
            "正在写入剪贴板…"
        };
        return foot.child(spacer()).child(small(msg).color(accent()));
    }
    if s.scope != Scope::Jump && s.prefs.on(Setting::Metrics) {
        foot = foot.child(el().w(8.)).child(small(format!(
            "CPU {:.0}%    内存 {:.0}%",
            s.report.cpu, s.report.ram
        )));
    }
    if s.pending {
        foot = foot.child(small("搜索中…").color(accent()));
    }
    foot = foot.child(spacer());
    if s.scope == Scope::Jump {
        return foot
            .child(cap("Enter"))
            .child(small("跳转"))
            .child(cap("Esc"))
            .child(small("返回对话框"));
    }
    if matches!(
        s.selected(),
        Some(Pick::Item(Item {
            kind: Kind::File | Kind::Folder,
            ..
        }))
    ) {
        return foot
            .child(cap("Enter"))
            .child(small("打开"))
            .child(cap("Ctrl+C"))
            .child(small("复制"))
            .child(cap("→"))
            .child(small("操作"));
    }
    foot.child(cap("Ctrl+Tab"))
        .child(small("分类"))
        .child(cap("↑ ↓"))
        .child(small("选择"))
        .child(cap("Enter"))
        .child(small("打开"))
        .child(cap("→"))
        .child(small("操作"))
}

pub fn panel(s: &State, _: &mut Cx<State>) -> El {
    if s.page == Page::Bluetooth {
        return devices::view(s);
    }
    if s.page == Page::Actions {
        return actions::view(s);
    }
    let header = if s.page == Page::Settings {
        row()
            .key("settings-header")
            .w_full()
            .h(62.)
            .center_y()
            .px(20.)
            .child(text("设置").font(TextStyle::new(18., 600.)).color(ink()))
            .child(spacer())
            .child(button("返回   Esc", false).on_press(State::escape))
    } else {
        search(s).key("search-header")
    };
    let tabs = if s.page == Page::Settings {
        row()
            .key("settings-hint")
            .w_full()
            .px(22.)
            .h(40.)
            .center_y()
            .child(small(
                "接管系统快捷键前，请先退出 WPF 版。Ctrl+Shift+H 可暂停或恢复接管。",
            ))
    } else {
        toolbar(s).key("toolbar")
    };
    col()
        .key("panel")
        // Replace the header, toolbar and list together. A wheel notch or a
        // page switch can arrive while the previous rows are still fading.
        .instant_changes()
        .on_key_preview(|s: &mut State, ev, tx| s.page == Page::Settings && s.key(ev, tx))
        .w_full()
        .h_full()
        .fill(Color::srgb(0x191f2c))
        .border(1., Color::srgb(0x414c5e))
        .child(header)
        .child(rule())
        .child(tabs)
        .child(rule())
        .child(match s.page {
            Page::List => results(s).key("list"),
            Page::Settings => settings::view(s).key("settings-page"),
            Page::Actions | Page::Bluetooth => unreachable!(),
        })
        .child(rule())
        .child(footer(s))
}
