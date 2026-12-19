//! docs/spec/mobile-scheme.md: key scheme 3, typing Zhuyin the way a phone does. The first item of the row is preselected, Space confirms it and
//! sends it, Tab goes to the next one, and the first tone has a key of its own. Only the Zhuyin layouts come here; schemes 0 to 2 never do.
//!
//! The row is `Engine::pred` and the highlighted item `Engine::pred_sel`, as in the other schemes, so the output, the mouse and the learner need no
//! second path. What is new is the whole-composition item in front of it (`mobile_row`) and `Engine::mob_expanded`.
use super::*;

/// The `key` of the row item that stands for the composition as decoded: choosing it changes nothing, so nothing is learned from it.
pub(super) const DECODED: &str = "\u{1}decoded";

/// docs/spec/mobile-scheme.md §2. `Assoc` (S4) is not entered yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MobileState {
    Idle = 0,
    Composing = 1,
    Selecting = 2,
    Expanded = 3,
    Assoc = 4,
}

impl Engine {
    pub(super) fn mobile_on(&self) -> bool {
        self.key_scheme == 3 && matches!(self.layout, Layout::Standard | Layout::Eten)
    }

    pub fn mobile_state(&self) -> MobileState {
        if self.composition_empty() {
            MobileState::Idle
        } else if self.mob_expanded {
            MobileState::Expanded
        } else if self.pred_sel.is_some() {
            MobileState::Selecting
        } else {
            MobileState::Composing
        }
    }

    /// `mobile_state` for the C ABI; 0 under the other schemes.
    pub fn mobile_ui_state(&self) -> u32 {
        if self.mobile_on() { self.mobile_state() as u32 } else { 0 }
    }

    /// The item Space would send while nothing is highlighted.
    pub fn mobile_preselected(&self) -> Option<usize> {
        (self.mobile_on() && self.mobile_state() == MobileState::Composing && !self.pred.is_empty()).then_some(0)
    }

    fn mobile_first_tone_key(&self) -> char {
        if self.layout == Layout::Eten { '5' } else { '\'' }
    }

    fn mobile_unfinished(&self) -> bool {
        self.pend.iter().any(Option::is_some) || !self.pend_prev.is_empty()
    }

    /// Runs after every computed row. With nothing unfinished the decoded composition is item 0, and the same text is not listed twice.
    pub(super) fn mobile_row(&mut self) {
        if !self.mobile_on() || self.mobile_unfinished() || self.syls.is_empty() {
            return;
        }
        let word = self.display.clone();
        self.pred.retain(|p| !(p.start == 0 && p.word == word));
        self.pred.insert(0, Pred { word, reading: self.syls.clone(), start: 0, key: DECODED.to_string(), weight: 0.0, from_next: false });
    }

    /// Puts item `i` into the composition; with `send`, the whole composition then goes to the app.
    pub(super) fn mobile_choose(&mut self, i: usize, send: bool) -> Result<Output, EngineError> {
        self.mob_expanded = false;
        let p = self.pred.remove(i);
        let mut commit = String::new();
        if p.key == DECODED {
            self.clear_pred();
        } else {
            commit = self.apply_pred(p, false)?.commit;
        }
        if send {
            commit.push_str(&self.take_commit());
        } else {
            self.pred_dirty = true;
        }
        Ok(self.view(true, commit))
    }

    /// What Space and a punctuation key send: the highlighted item, else item 0. `None`: something is unfinished and nothing matches it.
    fn mobile_confirm(&mut self) -> Result<Option<String>, EngineError> {
        let i = self.pred_sel.unwrap_or(0);
        if i < self.pred.len() {
            return Ok(Some(self.mobile_choose(i, true)?.commit));
        }
        if self.mobile_unfinished() {
            return Ok(None);
        }
        Ok(Some(self.take_commit())) // no row: no model, or the cursor is not at the end
    }

    fn mobile_noop(&mut self) -> Result<Output, EngineError> {
        self.mark_noop();
        self.handled()
    }

    fn mobile_punct(&self, k: Key) -> Option<char> {
        if k.kind != KeyKind::Char {
            return None;
        }
        match k.modifiers {
            MOD_SHIFT => self.punct_of(&SHIFT_PUNCT_2, &SHIFT_PUNCT_1, &SHIFT_PUNCT, k.ch),
            0 if !self.is_zhuyin_or_tone(k.ch) => self.punct_of(&PLAIN_PUNCT_2, &PLAIN_PUNCT_1, &PLAIN_PUNCT, k.ch),
            _ => None,
        }
    }

    pub(super) fn mobile_key(&mut self, k: Key) -> Result<Output, EngineError> {
        if k.modifiers & !MOD_SHIFT != 0 {
            return self.passthrough(String::new());
        }
        if self.composition_empty() {
            return self.mobile_idle(k);
        }
        self.catch_up_pred();
        if let Some(sel) = self.pred_sel {
            if let Some(o) = self.mobile_selecting(k, sel)? {
                return Ok(o);
            }
            self.pred_sel = None; // the key goes on as it would in S1
            self.mob_expanded = false;
        }
        self.mobile_composing(k)
    }

    fn mobile_idle(&mut self, k: Key) -> Result<Output, EngineError> {
        self.clear_pred();
        self.mob_expanded = false;
        if k.kind == KeyKind::Char && k.modifiers == 0 {
            if let Some((col, sym)) = self.layout.symbol_of(k.ch) {
                self.start_syllable(k.ch, col, sym);
                return self.handled();
            }
            if let Some(t) = self.layout.tone_of(k.ch) {
                self.clear_left();
                return Ok(self.view(true, TONE_MARKS[t].to_string()));
            }
        }
        self.clear_left();
        match self.mobile_punct(k) {
            Some(p) => Ok(self.view(true, p.to_string())),
            None => self.passthrough(String::new()),
        }
    }

    /// S2 and S3. `None`: the key leaves the selection and is handled as in S1.
    fn mobile_selecting(&mut self, k: Key, sel: usize) -> Result<Option<Output>, EngineError> {
        let (len, shift, row) = (self.pred.len(), k.modifiers & MOD_SHIFT != 0, sel / PAGE_SIZE * PAGE_SIZE);
        let to = match k.kind {
            KeyKind::Char | KeyKind::Keypad if !shift && ('1'..='9').contains(&k.ch) => {
                let i = row + (k.ch as usize - '1' as usize);
                return if i < len { self.mobile_choose(i, true).map(Some) } else { self.mobile_noop().map(Some) };
            }
            KeyKind::Tab if shift && sel == 0 => None,
            KeyKind::Tab if shift => Some(sel - 1),
            KeyKind::Tab => Some((sel + 1) % len),
            KeyKind::Right => Some((sel + 1).min(len - 1)),
            KeyKind::Left => Some(sel.saturating_sub(1)),
            KeyKind::Down if !self.mob_expanded => {
                self.mob_expanded = true;
                Some(sel)
            }
            KeyKind::Down => Some(if row + PAGE_SIZE < len { (sel + PAGE_SIZE).min(len - 1) } else { sel }),
            KeyKind::Up if !self.mob_expanded => Some(sel),
            KeyKind::Up if row == 0 => {
                self.mob_expanded = false;
                Some(sel)
            }
            KeyKind::Up => Some(sel - PAGE_SIZE),
            KeyKind::PageDown if self.mob_expanded => Some((sel + PAGE_SIZE * GRID_ROWS).min(len - 1)),
            KeyKind::PageUp if self.mob_expanded => Some(sel.saturating_sub(PAGE_SIZE * GRID_ROWS)),
            KeyKind::PageDown | KeyKind::PageUp => Some(sel),
            KeyKind::Enter => return self.mobile_choose(sel, false).map(Some),
            KeyKind::Esc if self.mob_expanded => {
                self.mob_expanded = false;
                Some(sel)
            }
            KeyKind::Esc | KeyKind::Backspace => None,
            KeyKind::Space => return self.mobile_composing(k).map(Some),
            _ if self.mobile_punct(k).is_some() && !(k.modifiers == 0 && k.ch == self.mobile_first_tone_key()) => return self.mobile_composing(k).map(Some),
            _ => return Ok(None),
        };
        self.pred_sel = to;
        self.mob_expanded &= to.is_some();
        self.mark_noop();
        self.handled().map(Some)
    }

    fn mobile_composing(&mut self, k: Key) -> Result<Output, EngineError> {
        let (plain, n) = (k.modifiers == 0, self.syls.len());
        let unfinished = self.mobile_unfinished();
        if k.kind == KeyKind::Char && plain {
            if let Some((col, sym)) = self.layout.symbol_of(k.ch) {
                return self.mobile_symbol(k.ch, col, sym);
            }
            let tone = if k.ch == self.mobile_first_tone_key() && unfinished { Some(0) } else { self.layout.tone_of(k.ch) };
            if let Some(t) = tone {
                if !unfinished || !self.pend_prev.is_empty() {
                    return self.mobile_noop();
                }
                let old = std::mem::take(&mut self.pred);
                return self.finish_syllable(t, old, false);
            }
        }
        if k.kind == KeyKind::Space || self.mobile_punct(k).is_some() {
            let mark = self.mobile_punct(k);
            return match self.mobile_confirm()? {
                Some(mut commit) => {
                    commit.extend(mark);
                    Ok(self.view(true, commit))
                }
                None => self.mobile_noop(),
            };
        }
        match k.kind {
            KeyKind::Tab if plain && !self.pred.is_empty() => {
                self.pred_sel = Some(1.min(self.pred.len() - 1));
                self.handled()
            }
            KeyKind::Down if !self.pred.is_empty() => {
                self.pred_sel = Some(0);
                self.mob_expanded = true;
                self.handled()
            }
            KeyKind::Enter => {
                let commit = self.take_commit();
                Ok(self.view(true, commit))
            }
            KeyKind::Esc if unfinished && n > 0 => {
                self.clear_pend();
                self.pred_dirty = true;
                self.handled()
            }
            KeyKind::Esc => {
                self.clear_all();
                self.handled()
            }
            KeyKind::Backspace if unfinished => {
                if let Some(c) = self.pend.iter().rposition(Option::is_some) {
                    self.pend[c] = None;
                }
                if self.pend.iter().all(Option::is_none) {
                    self.pend = self.pend_prev.pop().unwrap_or_default();
                }
                self.pred_dirty = true;
                self.handled()
            }
            KeyKind::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.remove_syllable(self.cursor)?;
                self.pred_dirty = true;
                self.handled()
            }
            KeyKind::Delete if !unfinished && self.cursor < n => {
                self.remove_syllable(self.cursor)?;
                self.pred_dirty = true;
                self.handled()
            }
            KeyKind::Left | KeyKind::Right | KeyKind::Home | KeyKind::End if !unfinished => {
                self.cursor = match k.kind {
                    KeyKind::Left => self.cursor.saturating_sub(1),
                    KeyKind::Right => (self.cursor + 1).min(n),
                    KeyKind::Home => 0,
                    _ => n,
                };
                self.pred_dirty = true;
                self.handled()
            }
            _ => self.mobile_noop(),
        }
    }

    /// docs/spec/prediction.md §6's unit rule: a symbol that does not go forward in its unit opens the next one.
    fn mobile_symbol(&mut self, ch: char, col: usize, sym: char) -> Result<Output, EngineError> {
        if self.abbr_composer() && self.pend[col..].iter().any(Option::is_some) {
            let units = self.pend_prev.len() + 1;
            if units >= ABBR_MAX_UNITS || self.syls.len() + units >= self.unit_cap() {
                return self.mobile_noop();
            }
            self.pend_prev.push(std::mem::take(&mut self.pend));
        }
        self.start_syllable(ch, col, sym);
        self.handled()
    }
}
