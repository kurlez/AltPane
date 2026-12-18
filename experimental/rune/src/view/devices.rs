use super::*;
use bluetooth::{DeviceType, Request};

fn device_row(s: &State, i: usize) -> El {
    let bt = &s.bt;
    let d = bt.row(i).unwrap();
    let id = d.id;
    let selected = i == bt.index;
    let connected = d.connected;
    let pending = matches!(bt.busy,Some(Request::Set{id:target,..}) if target==id);
    let confirm = bt.confirm.is_some_and(|(target, _)| target == id);
    let tint = if connected {
        accent()
    } else {
        Color::srgb(0x96baff)
    };
    let mut row_el = row()
        .key(format!("device-{id}"))
        .label(d.name.clone())
        .h(54.)
        .w_full()
        .px(14.)
        .gap(13.)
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
        .child(el().size(3., 24.).radius(2.).fill(if selected {
            accent()
        } else {
            Color::TRANSPARENT
        }))
        .child(
            el().size(34., 34.)
                .radius(9.)
                .center()
                .fill(Color::srgb(if connected { 0x1c504c } else { 0x293851 }))
                .child(symbols::device(d.kind(), 21., tint)),
        )
        .child(
            col()
                .w(0.)
                .grow(1.)
                .gap(1.)
                .child(
                    text(d.name.clone())
                        .font(TextStyle::new(14., 550.).lh(20.))
                        .color(ink())
                        .truncate_fade(),
                )
                .child(small(format!("{}  ·  {:04X}", d.label(), d.id & 0xffff))),
        )
        .on_press(move |s: &mut State, _: &mut Tx| s.bt.select(i));
    if let Some(battery) = d.battery {
        let color = if battery <= 20 {
            Color::srgb(0xffb275)
        } else {
            muted()
        };
        let gauge = row()
            .center_y()
            .gap(1.)
            .child(
                el().size(20., 10.)
                    .radius(2.5)
                    .border(1., color)
                    .padding(2.)
                    .child(
                        el().size(16. * battery as f32 / 100., 6.)
                            .fill(color)
                            .radius(1.),
                    ),
            )
            .child(el().size(2., 4.).fill(color).radius(1.));
        row_el = row_el.child(
            row()
                .center_y()
                .gap(6.)
                .child(gauge)
                .child(small(format!("{battery}%")).color(color)),
        );
    }
    let state = match (pending, connected) {
        (true, true) => "断开中…",
        (true, false) => "连接中…",
        (false, true) => "已连接",
        (false, false) => "未连接",
    };
    let label = if confirm {
        "确认断开"
    } else if connected {
        "断开"
    } else {
        "连接"
    };
    let can_press = bt.busy.is_none();
    let mut control = el()
        .size(84., 30.)
        .radius(6.)
        .center()
        .key(format!("connect-{id}"))
        .label(format!("{label} {}", d.name))
        .fill(Color::srgb(if confirm {
            0x663b34
        } else if connected || !can_press {
            0x314154
        } else {
            0x25534c
        }))
        .child(small(label).color(if confirm {
            Color::srgb(0xffc599)
        } else if !can_press {
            muted()
        } else if connected {
            ink()
        } else {
            accent()
        }));
    if can_press {
        control = control
            .hover_fill(Color::srgb(if connected { 0x563938 } else { 0x306960 }))
            .on_press(move |s: &mut State, _: &mut Tx| s.bt_choose(id, !connected));
    }
    row_el
        .child(
            el().w(70.)
                .center()
                .child(small(state).color(if connected || pending {
                    accent()
                } else {
                    muted()
                })),
        )
        .child(control)
}

pub(super) fn view(s: &State) -> El {
    let bt = &s.bt;
    let header = row()
        .h(62.)
        .w_full()
        .center_y()
        .gap(12.)
        .px(22.)
        .child(symbols::device(DeviceType::Other, 25., accent()))
        .child(
            text("蓝牙设备")
                .font(TextStyle::new(18., 600.))
                .color(ink()),
        )
        .child(spacer())
        .child(
            button("Windows 蓝牙设置  Ctrl+O", false)
                .key("bt-settings")
                .on_press(State::bt_settings),
        )
        .child(
            button("返回  Esc", false)
                .key("bt-back")
                .on_press(State::toggle_radio),
        );
    let filter = row()
        .h(40.)
        .w_full()
        .px(22.)
        .gap(12.)
        .center_y()
        .child(
            text_input(&bt.query, TextStyle::new(14., 450.))
                .key("bt-search")
                .single_line()
                .label("搜索已配对的设备")
                .grow(1.)
                .color(ink())
                .placeholder("搜索已配对的设备", muted())
                .on_edit(|s: &mut State| &mut s.bt.query)
                .on_input_key(State::key)
                .on_input_change(|s: &mut State, _: &mut Tx| s.bt.filter())
                .on_submit(State::bt_submit),
        )
        .child(small(format!("{} 台设备", bt.count())))
        .child(
            button("刷新  F5", false)
                .key("bt-refresh")
                .on_press(|s: &mut State, _: &mut Tx| s.bt_request(Request::List)),
        );
    let mut list = col()
        .h(356.)
        .w_full()
        .padding(11.)
        .gap(2.)
        .key("device-list")
        .instant_changes()
        .on_wheel(|s: &mut State, ev, tx| {
            if ev.dy != 0. {
                tx.color_motion(rune::Spring::NONE);
                s.bt.step(if ev.dy < 0. { 1 } else { -1 })
            }
            true
        });
    if bt.count() == 0 {
        let label = if bt.busy.is_some() {
            "正在读取设备…"
        } else if bt.failed {
            "蓝牙不可用"
        } else if bt.query.text.is_empty() && bt.preedit.is_none() {
            "没有已配对的经典蓝牙设备"
        } else {
            "没有匹配的设备"
        };
        list = list
            .center()
            .gap(12.)
            .child(symbols::device(DeviceType::Other, 38., muted()))
            .child(text(label).font(TextStyle::new(16., 540.)).color(ink()))
            .child(button("打开 Windows 蓝牙设置", true).on_press(State::bt_settings));
    }
    for i in bt.visible() {
        list = list.child(device_row(s, i));
    }
    let color = if bt.failed || bt.confirm.is_some() {
        Color::srgb(0xffc78d)
    } else if bt.busy.is_some() || !bt.status.is_empty() {
        accent()
    } else {
        muted()
    };
    let foot = row()
        .h(49.)
        .w_full()
        .center_y()
        .gap(8.)
        .px(20.)
        .fill(Color::srgb(0x151b26))
        .child(
            small(bt.status_line().to_owned())
                .w(0.)
                .grow(1.)
                .truncate_fade()
                .color(color),
        )
        .child(cap("↑ ↓"))
        .child(small("选择"))
        .child(cap("Enter"))
        .child(small("操作"));
    col()
        .key("bluetooth-page")
        .w_full()
        .h_full()
        .fill(Color::srgb(0x191f2c))
        .border(1., Color::srgb(0x414c5e))
        .child(header)
        .child(rule())
        .child(filter)
        .child(rule())
        .child(list)
        .child(rule())
        .child(foot)
}
