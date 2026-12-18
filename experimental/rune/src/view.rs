use crate::{State, model::Entry, visible};
use rune::{Color, Cx, El, SurfaceFit, TextStyle, Tx, col, el, row, spacer, text, text_input};

fn ink() -> Color {
    Color::srgb(0xf1f5fc)
}
fn muted() -> Color {
    Color::srgb(0xa0adc1)
}
fn accent() -> Color {
    Color::srgb(0x70dfc3)
}
fn rule() -> El {
    el().h(1.0).w_full().fill(Color::srgb(0x303948))
}
fn small(label: impl Into<String>) -> El {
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
    let count = s.model.rows().len();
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
    let hint = if s.model.folders_only {
        "搜索资源管理器窗口"
    } else {
        "搜索窗口、应用或拼音首字母"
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
        .h(64.0)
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

fn image(s: &State, e: &Entry) -> El {
    if let Some(pixels) = s.icons.get(&(e.hwnd, e.pid)) {
        return el().size(32.0, 32.0).pixels_fit(pixels, SurfaceFit::Fit);
    }
    if e.folder {
        return el()
            .size(32.0, 32.0)
            .child(
                el().pin(Some(1.0), Some(4.0), None, None)
                    .size(13.0, 9.0)
                    .radius(2.5)
                    .fill(Color::srgb(0xf3aa39)),
            )
            .child(
                el().pin(Some(1.0), Some(7.0), None, None)
                    .size(30.0, 20.0)
                    .radius(3.0)
                    .fill(Color::srgb(0xf3aa39)),
            )
            .child(
                el().pin(Some(3.0), Some(10.0), None, None)
                    .size(26.0, 11.0)
                    .radius(1.5)
                    .fill(Color::srgb(0xfff1cf)),
            )
            .child(
                el().pin(Some(1.0), Some(13.0), None, None)
                    .size(30.0, 15.0)
                    .radius(3.0)
                    .fill(Color::srgb(0xffcd65)),
            );
    }
    let colors = [0x357bd9, 0x7054be, 0x168374, 0x976135, 0x485fc0, 0x336482];
    let slot = e
        .process
        .bytes()
        .fold(0usize, |hash, b| (hash * 31 + b as usize) % colors.len());
    let letter = e
        .process
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    el().size(32.0, 32.0)
        .radius(8.0)
        .center()
        .fill(Color::srgb(colors[slot]))
        .child(
            text(letter)
                .font(TextStyle::new(17.0, 650.0))
                .color(Color::WHITE),
        )
}

fn item(s: &State, i: usize, entry: &Entry) -> El {
    let selected = s.model.index() == i;
    let title_color = if selected { Color::WHITE } else { ink() };
    let subtitle = entry.app_label().to_owned();
    let label = col()
        .w(0.0)
        .grow(1.0)
        .gap(2.0)
        .child(
            text(entry.title.clone())
                .font(TextStyle::new(14.5, 540.0).lh(20.0))
                .color(title_color)
                .truncate_fade(),
        )
        .child(
            small(subtitle)
                .color(if selected { accent() } else { muted() })
                .truncate_fade(),
        );
    let mut tile = row()
        .key(format!("window-{}-{}", entry.hwnd, entry.pid))
        .h(54.0)
        .w_full()
        .center_y()
        .gap(12.0)
        .px(10.0)
        .radius(9.0)
        .fill(if selected {
            Color::srgb(0x213f43)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected {
            Color::srgb(0x23484b)
        } else {
            Color::srgb(0x232d3c)
        })
        .child(el().size(3.0, 26.0).radius(1.5).fill(if selected {
            accent()
        } else {
            Color::TRANSPARENT
        }))
        .child(image(s, entry))
        .child(label);
    if entry.minimized {
        tile = tile.child(small("已最小化"));
    }
    if selected {
        tile = tile.child(small("切换  ↵").color(accent()));
    }
    let target = entry.clone();
    tile.label(entry.title.clone())
        .on_press(move |s: &mut State, tx: &mut Tx| s.switch_to(&target, tx))
}

fn results(s: &State) -> El {
    let mut list = col()
        .key("results")
        .w_full()
        .grow(1.0)
        .padding(10.0)
        .gap(2.0)
        .on_wheel(|s: &mut State, ev, _| {
            s.wheel -= ev.dy;
            if s.wheel.abs() >= 20.0 || (!ev.precise && ev.dy != 0.0) {
                s.step(if s.wheel > 0.0 { 1 } else { -1 });
                s.wheel = 0.0;
            }
            true
        });
    if s.model.selected().is_none() {
        let message = if s.query.text.is_empty() && s.model.folders_only {
            "没有打开的资源管理器窗口"
        } else if s.query.text.is_empty() {
            "没有可切换的窗口"
        } else {
            "没有匹配的窗口"
        };
        return list
            .center()
            .child(text(message).font(TextStyle::new(16.0, 550.0)).color(ink()))
            .child(small("按 F5 刷新窗口列表，按 Esc 返回"));
    }
    for (i, entry) in visible(&s.model) {
        list = list.child(item(s, i, entry));
    }
    list
}

fn footer(s: &State) -> El {
    let mark = row()
        .gap(2.0)
        .center_y()
        .child(el().size(6.0, 15.0).radius(1.5).fill(accent()))
        .child(el().size(9.0, 15.0).radius(1.5).fill(Color::srgb(0x6c9bff)));
    let footer = row()
        .w_full()
        .h(46.0)
        .px(20.0)
        .gap(8.0)
        .center_y()
        .fill(Color::srgb(0x151b26))
        .child(mark)
        .child(
            text("AltPane")
                .font(TextStyle::new(13.0, 650.0))
                .color(ink()),
        )
        .child(small("Rune"))
        .child(spacer());
    if let Some(message) = s.notice() {
        return footer.child(small(message).color(Color::srgb(0xffc577)));
    }
    let folder_toggle = row()
        .key("folders")
        .label("仅显示资源管理器窗口")
        .gap(7.0)
        .center_y()
        .radius(5.0)
        .hover_fill(Color::srgb(0x253447))
        .child(cap("Ctrl+E").fill(if s.model.folders_only {
            Color::srgb(0x166451)
        } else {
            Color::srgb(0x252f40)
        }))
        .child(
            small(if s.model.folders_only {
                "所有窗口"
            } else {
                "仅文件夹"
            })
            .color(if s.model.folders_only {
                accent()
            } else {
                muted()
            }),
        )
        .on_press(State::toggle_folders);
    footer
        .child(folder_toggle)
        .child(cap("↑ ↓"))
        .child(small("选择"))
        .child(cap("Enter"))
        .child(small("切换"))
        .child(
            cap("F5")
                .key("refresh")
                .label("刷新窗口")
                .hover_fill(Color::srgb(0x394960))
                .on_press(State::refresh),
        )
        .child(small("刷新"))
}

pub fn panel(s: &State, _: &mut Cx<State>) -> El {
    col()
        .key("panel")
        .w_full()
        .h_full()
        .fill(Color::srgb(0x191f2c))
        .border(1.0, Color::srgb(0x414c5e))
        .child(search(s))
        .child(rule())
        .child(results(s))
        .child(rule())
        .child(footer(s))
}
