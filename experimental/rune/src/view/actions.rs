use super::*;
use crate::menu::{COLUMN, Choice};

fn option(s: &State, i: usize, choice: Choice) -> El {
    let focused = s.actions.cursor == i;
    let (label, shortcut) = choice.label(s.confirm.is_some());
    let file_open =
        choice == Choice::Open && s.actions.target.as_ref().is_some_and(Pick::file_result);
    let dangerous = matches!(choice, Choice::Window(Action::EndTask | Action::Close));
    let tint = if dangerous {
        Color::srgb(0xffb798)
    } else {
        accent()
    };
    let mut item = row()
        .key(choice.key())
        .label(label)
        .role("menuitem")
        .w_full()
        .h(44.)
        .center_y()
        .px(12.)
        .gap(12.)
        .radius(7.)
        .fill(Color::srgb(if focused {
            if dangerous { 0x49342f } else { 0x213f43 }
        } else {
            0x222c3c
        }))
        .border(1., if focused { tint } else { Color::TRANSPARENT })
        .hover_fill(Color::srgb(if focused { 0x294249 } else { 0x2a394e }))
        .child(
            el().size(3., 18.)
                .radius(1.5)
                .fill(if focused { tint } else { Color::TRANSPARENT }),
        )
        .child(
            text(label)
                .font(TextStyle::new(14., 530.))
                .color(if focused || dangerous { tint } else { ink() }),
        )
        .child(spacer());
    if file_open {
        item = item.child(small("双击或回车"));
    } else if !shortcut.is_empty() {
        item = item.child(small(shortcut));
    }
    if focused && s.confirm.is_none() {
        item = item.child(small("↵").color(tint));
    }
    if file_open {
        item.on_press(move |s: &mut State, _: &mut Tx| s.focus_action(i))
            .on_double_press(move |s: &mut State, tx: &mut Tx| s.run_choice(choice, tx))
    } else {
        item.on_press(move |s: &mut State, tx: &mut Tx| s.run_choice(choice, tx))
    }
}

pub fn view(s: &State) -> El {
    let mut header = row().h(78.).w_full().center_y().gap(14.).px(20.);
    let mut body = row().grow(1.).w_full().padding(16.).gap(12.).role("menu");
    if let Some(pick) = &s.actions.target {
        let (icon, title, subtitle, _) = content(s, pick);
        header = header.child(icon).child(
            col()
                .w(0.)
                .grow(1.)
                .gap(2.)
                .child(
                    text(title)
                        .font(TextStyle::new(16., 580.))
                        .color(ink())
                        .truncate_fade(),
                )
                .child(small(subtitle).truncate_fade()),
        );
    }
    header = header.child(
        button("‹  返回  Esc", false)
            .key("menu-back")
            .on_press(State::escape),
    );
    if s.valid_menu() {
        let columns = if s.actions.split() {
            COLUMN
        } else {
            s.actions.items().len()
        };
        for (j, choices) in s.actions.items().chunks(columns).enumerate() {
            let mut column = col().w(0.).grow(1.).gap(6.);
            for (k, &choice) in choices.iter().enumerate() {
                column = column.child(option(s, j * columns + k, choice));
            }
            body = body.child(column);
        }
    } else {
        body = body
            .center()
            .child(small("所选项目已变化，请按 Esc 返回后重新选择"));
    }
    col()
        .key("actions-page")
        .focusable(true)
        .on_key_preview(State::key)
        .w_full()
        .h_full()
        .fill(Color::srgb(0x191f2c))
        .border(1., Color::srgb(0x414c5e))
        .child(header)
        .child(rule())
        .child(body)
        .child(rule())
        .child(footer(s))
}
