use crate::view::{accent, ink, small};
use crate::{Key, KeyEvent, Setting, State, Tx};
use rune::{Color, El, Mods, col, el, row, spacer};

const COLUMNS: usize = 2;

impl State {
    pub fn settings_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let i = self.setting_index;
        let n = Setting::ALL.len();
        let toggle = matches!(ev.key, Key::Enter) || matches!(&ev.key, Key::Text(t) if t == " ");
        if toggle && ev.mods == Mods::NONE && !tx.key_repeat() {
            self.toggle(Setting::ALL[i], tx);
        } else {
            // Tab follows reading order. Arrows stop at the edges of the grid.
            self.setting_index = match ev.key {
                Key::Tab if ev.mods.shift => (i + n - 1) % n,
                Key::Tab => (i + 1) % n,
                Key::Home | Key::PageUp => 0,
                Key::End | Key::PageDown => n - 1,
                Key::Up if i >= COLUMNS => i - COLUMNS,
                // The final row may contain a single full-width option.
                Key::Down if i / COLUMNS < (n - 1) / COLUMNS => (i + COLUMNS).min(n - 1),
                Key::Left if !i.is_multiple_of(COLUMNS) => i - 1,
                Key::Right if i % COLUMNS + 1 < COLUMNS && i + 1 < n => i + 1,
                _ => i,
            };
        }
        true
    }
}

pub fn view(s: &State) -> El {
    let mut body = col().h(356.).w_full().padding(12.).gap(5.);
    for (r, chunk) in Setting::ALL.chunks(COLUMNS).enumerate() {
        let mut band = row().w_full().h(32.).gap(8.);
        for (c, &key) in chunk.iter().enumerate() {
            let i = r * COLUMNS + c;
            let focused = i == s.setting_index;
            let on = s.prefs.on(key);
            let toggle = row()
                .size(34., 19.)
                .radius(10.)
                .center_y()
                .fill(if on {
                    Color::srgb(0x249d85)
                } else {
                    Color::srgb(0x435067)
                })
                .child(
                    el().pin(Some(if on { 17. } else { 2. }), Some(2.), None, None)
                        .size(15., 15.)
                        .radius(8.)
                        .fill(Color::WHITE),
                );
            band = band.child(
                row()
                    .w(0.)
                    .grow(1.)
                    .h_full()
                    .px(12.)
                    .center_y()
                    .radius(6.)
                    .fill(Color::srgb(if focused { 0x213f43 } else { 0x212a39 }))
                    .hover_fill(Color::srgb(if focused { 0x25494a } else { 0x29384b }))
                    .border(
                        1.,
                        if focused {
                            accent()
                        } else {
                            Color::TRANSPARENT
                        },
                    )
                    .key(format!("option-{key:?}"))
                    .role("switch")
                    .checked(on)
                    .label(key.label())
                    .child(small(key.label()).color(ink()))
                    .child(spacer())
                    .child(toggle)
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        s.setting_index = i;
                        s.toggle(key, tx);
                    }),
            );
        }
        body = body.child(band);
    }
    body
}

#[cfg(all(test, not(windows), feature = "preview"))]
mod tests;
