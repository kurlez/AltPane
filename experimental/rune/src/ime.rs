//! Filter on the marked text the IME is displaying, without committing it or
//! changing its caret, clause boundaries, candidate selection or undo history.
use crate::{Page, State, TextEdit, Tx};

pub fn preview(edit: &TextEdit) -> Option<String> {
    let (marked, _) = edit.preedit()?;
    if marked.is_empty() {
        return None;
    }
    let (start, end) = edit.range();
    let mut value = String::with_capacity(edit.text.len() + marked.len());
    value.push_str(&edit.text[..start]);
    let mut prev = value.chars().next_back();
    let mut chars = marked.chars().peekable();
    while let Some(ch) = chars.next() {
        // Microsoft Pinyin can supply "fei'shu". Only normalize separators
        // *inside this composition*, never apostrophes in saved file names.
        if matches!(ch, '\'' | '’' | '＇')
            && prev.is_some_and(|p| p.is_ascii_alphabetic())
            && chars.peek().is_none_or(|c| c.is_ascii_alphabetic())
        {
            continue;
        }
        // A partially converted phrase (飞shu) needs two match terms.
        if let Some(last) = prev
            && (han(last) && ch.is_ascii_alphabetic() || last.is_ascii_alphabetic() && han(ch))
        {
            value.push(' ');
        }
        value.push(ch);
        prev = Some(ch);
    }
    value.push_str(&edit.text[end..]);
    Some(value)
}

fn han(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

impl State {
    pub fn search_text(&self) -> &str {
        self.preedit.as_deref().unwrap_or(&self.query.text)
    }

    // Rune invokes poll after handling IME events, even when the committed
    // text hasn't changed. It doesn't schedule a timer or wake a hidden panel.
    pub fn poll_preedit(&mut self, _: f64, tx: &mut Tx) -> bool {
        match self.page {
            Page::List if preview(&self.query) != self.preedit => {
                self.search(tx);
                true
            }
            Page::Bluetooth if preview(&self.bt.query) != self.bt.preedit => {
                self.bt.filter();
                true
            }
            _ => false,
        }
    }
}
