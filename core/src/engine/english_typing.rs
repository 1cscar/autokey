//! docs/spec/mobile-scheme.md §11: English words with candidates, the way a phone shows them. A composition of its own beside the Zhuyin and Pinyin ones:
//! the shell opens it by sending a letter with `MOD_ENGLISH`, and from then on every key comes here until the word is sent.
//!
//! What was typed is always item 0 and preselected, so Space never changes a word the user did not choose to change.
use super::mobile_scheme::{phone_page, phone_row, phone_step, phone_window, MobileState, EXTEND_MAX};
use super::*;
use crate::english_words::english_words;

/// The most letters of one word; the next one sends it and begins another.
const WORD_MAX: usize = 48;
const LIST_MAX: usize = PAGE_SIZE * GRID_ROWS;

/// Holds input text: no `Debug`.
#[derive(Default)]
pub(super) struct EnglishTyping {
    typed: String,
    /// The word in front, in lower case.
    prev: String,
    /// Item 0 is `typed`.
    list: Vec<String>,
    sel: Option<usize>,
    expanded: bool,
}

impl EnglishTyping {
    pub(super) fn is_empty(&self) -> bool {
        self.typed.is_empty()
    }

    pub(super) fn state(&self) -> MobileState {
        match self.sel {
            Some(_) if self.expanded => MobileState::Expanded,
            Some(_) => MobileState::Selecting,
            None => MobileState::Composing,
        }
    }

    fn set(&mut self, typed: String) {
        self.list = vec![typed.clone()];
        self.list.extend(english_words().row(&typed, &self.prev, LIST_MAX - 1));
        (self.typed, self.sel, self.expanded) = (typed, None, false);
    }

    /// S3 lists more words behind the ones that are there.
    fn extend(&mut self) {
        let mut have: std::collections::HashSet<String> = self.list.iter().cloned().collect();
        for w in english_words().row(&self.typed, &self.prev, EXTEND_MAX - 1) {
            if self.list.len() < EXTEND_MAX && have.insert(w.clone()) {
                self.list.push(w);
            }
        }
    }

    fn chosen(&self) -> &str {
        self.list.get(self.sel.unwrap_or(0)).map_or("", String::as_str)
    }
}

/// The word that ends `text` before a space, in lower case: what the next word follows.
pub(super) fn word_before(text: &str) -> String {
    let Some(body) = text.strip_suffix([' ', '\u{a0}']) else { return String::new() };
    let at = body.rfind(|c: char| !(c.is_ascii_alphabetic() || c == '\'')).map_or(0, |i| i + body[i..].chars().next().map_or(1, char::len_utf8));
    body[at..].to_ascii_lowercase()
}

/// The character a US key gives with Shift.
fn shifted(c: char) -> char {
    const PLAIN: &str = "1234567890-=[]\\;',./`";
    const SHIFT: &str = "!@#$%^&*()_+{}|:\"<>?~";
    match PLAIN.find(c) {
        Some(i) => SHIFT.as_bytes()[i] as char,
        None => c.to_ascii_uppercase(),
    }
}

impl Engine {
    /// Parses the word table before the first key needs it.
    pub(super) fn warm_english(&self) {
        english_words();
    }

    /// Ends the word: `text` goes to the app. `handled` false: the key goes on to it as well.
    fn english_end(&mut self, handled: bool, text: String) -> Output {
        self.eng = EnglishTyping::default();
        self.clear_left();
        self.view(handled, text)
    }

    /// The word as shown, for everything that ends a composition from outside (a reset, the switch to Chinese).
    pub(super) fn english_settle(&mut self, keep: bool) -> Output {
        let text = if keep { self.eng.chosen().to_string() } else { String::new() };
        self.english_end(true, text)
    }

    /// A choice by digit, mouse or Enter replaces the letters and stays in: Space then ends the word, and punctuation follows it directly.
    pub(super) fn english_choose(&mut self, i: usize) -> Option<Output> {
        let word = self.eng.list.get(i)?.clone();
        self.eng.set(word);
        Some(self.view(true, String::new()))
    }

    pub(super) fn english_pick(&mut self, index: usize) -> Option<Output> {
        let (first, n, _) = self.english_window();
        if index >= n { None } else { self.english_choose(first + index) }
    }

    fn english_window(&self) -> (usize, usize, u32) {
        phone_window(self.eng.list.len(), self.eng.sel, self.eng.expanded, self.mob_scroll)
    }

    pub(super) fn english_page(&mut self, delta: i32) -> Output {
        let w = &mut self.eng;
        let Some(to) = phone_page(w.sel, w.list.len(), w.expanded, self.cand_vertical, delta, self.mob_scroll) else { return self.view(false, String::new()) };
        w.sel = to;
        self.view(true, String::new())
    }

    pub(super) fn english_view(&self, handled: bool, commit: String) -> Output {
        let w = &self.eng;
        // docs/spec/mobile-scheme.md §4: the highlighted word stands in the composition.
        let shown_word = w.chosen().to_string();
        let len = shown_word.encode_utf16().count() as u32;
        let (first, n, columns) = self.english_window();
        // The typed word alone is no choice.
        let shown = if w.list.len() > 1 { n } else { 0 };
        Output {
            handled,
            commit,
            preedit: shown_word,
            cursor_utf16: len,
            candidates: w.list[first..first + shown].to_vec(),
            selected: w.sel.map(|s| s - first),
            columns,
            first: first as u32,
            total: if w.sel.is_some() || (self.mob_scroll && shown > 0) { w.list.len() } else { shown } as u32,
            vertical: if self.cand_vertical && shown > 0 { 2 } else { 0 },
            english_run_utf16_start: 0,
            english_run_utf16_len: 0,
            active_span_utf16_start: 0,
            active_span_utf16_len: len,
        }
    }

    /// A key with `MOD_ENGLISH` on an empty composition, or any key while a word is open.
    pub(super) fn english_key(&mut self, k: Key) -> Output {
        let k = Key { modifiers: k.modifiers & !MOD_ENGLISH, ..k };
        let shift = k.modifiers & MOD_SHIFT != 0;
        if k.modifiers & !MOD_SHIFT != 0 {
            return self.view(false, String::new());
        }
        let ch = match k.kind {
            KeyKind::Char if shift => shifted(k.ch),
            KeyKind::Char | KeyKind::Keypad => k.ch,
            _ => '\0',
        };
        let letter = k.kind == KeyKind::Char && ch.is_ascii_alphabetic();
        if self.eng.is_empty() {
            if !letter {
                self.clear_left();
                return self.view(false, String::new());
            }
            self.eng.prev = std::mem::take(&mut self.word_left);
            self.eng.set(ch.to_string());
            return self.view(true, String::new());
        }
        let len = self.eng.list.len();
        if let Some(sel) = self.eng.sel {
            if !shift && ('1'..='9').contains(&ch) {
                return self.english_choose(phone_row(len, sel, self.eng.expanded, self.mob_scroll) + (ch as usize - '1' as usize)).unwrap_or_else(|| self.view(true, String::new()));
            }
            if k.kind == KeyKind::Enter {
                return self.english_choose(sel).unwrap_or_else(|| self.view(true, String::new()));
            }
            if let Some((to, expanded)) = phone_step(k, sel, len, self.eng.expanded, self.cand_vertical, false) {
                if expanded && !self.eng.expanded {
                    self.eng.extend();
                }
                (self.eng.sel, self.eng.expanded) = (to, expanded);
                return self.view(true, String::new());
            }
        }
        if letter || (k.kind == KeyKind::Char && ch == '\'') {
            // A letter goes on after the word shown, a highlighted one too.
            let word = self.eng.chosen().to_string();
            if word.len() >= WORD_MAX {
                self.eng.prev.clear();
                self.eng.set(ch.to_string());
                return self.view(true, word);
            }
            let typed = format!("{word}{ch}");
            self.eng.set(typed);
            return self.view(true, String::new());
        }
        let word = self.eng.chosen().to_string();
        match k.kind {
            KeyKind::Space => self.english_end(true, word + " "),
            KeyKind::Char | KeyKind::Keypad => self.english_end(true, format!("{word}{ch}")),
            KeyKind::Tab | KeyKind::Right if len > 1 && !shift => {
                self.eng.sel = Some(1);
                self.view(true, String::new())
            }
            KeyKind::Down if len > 1 => {
                (self.eng.sel, self.eng.expanded) = (Some(0), !self.cand_vertical);
                if self.eng.expanded {
                    self.eng.extend();
                }
                self.view(true, String::new())
            }
            KeyKind::Backspace => {
                let mut typed = std::mem::take(&mut self.eng.typed);
                typed.pop();
                if typed.is_empty() {
                    return self.english_end(true, String::new());
                }
                self.eng.set(typed);
                self.view(true, String::new())
            }
            // The word stays as it is and the row goes.
            KeyKind::Esc => self.english_end(true, word),
            // Enter, Tab with nothing to choose, and the keys that move the caret do what they do in the app.
            _ => self.english_end(false, word),
        }
    }
}
