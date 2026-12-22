//! docs/spec/mobile-scheme.md: key scheme 3, typing Zhuyin the way a phone does. The first item of the row is preselected, Space confirms it and
//! sends it, Tab goes to the next one, and the first tone has a key of its own. Only the Zhuyin layouts come here; schemes 0 to 2 never do.
//!
//! The row is `Engine::pred` and the highlighted item `Engine::pred_sel`, as in the other schemes, so the output, the mouse and the learner need no
//! second path. What is new is the whole-composition item in front of it (`mobile_row`) and `Engine::mob_expanded`.
use super::*;
use crate::abbr_lattice;
use crate::predict::{predict_capped, FIRST_TONE};

/// The `key` of the row item that stands for the composition as decoded: choosing it changes nothing, so nothing is learned from it.
pub(super) const DECODED: &str = "\u{1}decoded";
/// The `key` of a sentence put together from several words begins with this; the syllables of each word follow, with commas. It goes in word by word
/// (the decoder drops a fixed word the lexicon lacks), and it is nothing to learn.
const SENTENCE: &str = "\u{1}sentence";
/// docs/spec/mobile-scheme.md §3: the most items of an expanded list, and the weight Space gives the preselected item of an abbreviation.
const LIST_MAX: usize = PAGE_SIZE * GRID_ROWS;
const PRESELECTED_WEIGHT: f64 = 0.3;
/// The most cuts of the unfinished symbols looked up as whole words (the likeliest come first, docs/spec/prediction.md §6).
pub(super) const CUTS: usize = 4;
/// How many finished syllables before the unfinished units a word may start in.
const MIXED_BACK: usize = 2;
const USER_WORDS_MAX: usize = 2000;
/// The most sentences in a list.
const SENTENCES: usize = 3;
/// `mobile_rank`: how many items the small model orders, and how many characters in front it reads.
const RANK_MAX: usize = PAGE_SIZE;
/// The characters after the first of all those items together: what its time grows with.
const RANK_CHARS: usize = 16;
const FRONT_MAX: usize = 10;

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

/// The keys that move a selection (S2, S3), the same for Zhuyin, Pinyin and English: the new selection (`None`: back to S1) and whether the list is
/// expanded. `None` for every other key. `len` is not 0.
pub(super) fn phone_step(k: Key, sel: usize, len: usize, expanded: bool, vertical: bool) -> Option<(Option<usize>, bool)> {
    let shift = k.modifiers & MOD_SHIFT != 0;
    let to = match k.kind {
        KeyKind::Tab if shift && sel == 0 => return Some((None, false)),
        KeyKind::Tab if shift => sel - 1,
        KeyKind::Tab => (sel + 1) % len,
        KeyKind::Right => (sel + 1).min(len - 1),
        KeyKind::Left => sel.saturating_sub(1),
        // The vertical list (docs/spec/mobile-scheme.md §4) has no grid: the arrows go item by item.
        KeyKind::Down if vertical => (sel + 1).min(len - 1),
        KeyKind::Up if vertical => sel.saturating_sub(1),
        KeyKind::Down if !expanded => return Some((Some(sel), true)),
        KeyKind::Down if sel / PAGE_SIZE * PAGE_SIZE + PAGE_SIZE < len => (sel + PAGE_SIZE).min(len - 1),
        KeyKind::Up if expanded && sel < PAGE_SIZE => return Some((Some(sel), false)),
        KeyKind::Up if expanded => sel - PAGE_SIZE,
        KeyKind::PageDown if expanded => (sel + LIST_MAX).min(len - 1),
        KeyKind::PageUp if expanded => sel.saturating_sub(LIST_MAX),
        KeyKind::Down | KeyKind::Up | KeyKind::PageDown | KeyKind::PageUp => sel,
        KeyKind::Esc if expanded => return Some((Some(sel), false)),
        KeyKind::Esc | KeyKind::Backspace => return Some((None, false)),
        _ => return None,
    };
    Some((Some(to), expanded))
}

/// The part of a list an output carries: (first item, items, columns).
pub(super) fn phone_window(len: usize, sel: Option<usize>, expanded: bool) -> (usize, usize, u32) {
    let size = if expanded { LIST_MAX } else { PAGE_SIZE };
    let first = sel.unwrap_or(0) / size * size;
    (first, (len - first).min(size), if expanded && sel.is_some() { PAGE_SIZE as u32 } else { 0 })
}

/// The wheel and the page buttons: the first item of the page on or back, the last page followed by the first.
pub(super) fn phone_page(sel: usize, len: usize, expanded: bool, delta: i32) -> usize {
    let size = if expanded { LIST_MAX } else { PAGE_SIZE };
    let pages = len.div_ceil(size);
    (sel / size + if delta > 0 { 1 } else { pages - 1 }) % pages * size
}

impl Engine {
    pub(super) fn mobile_on(&self) -> bool {
        self.key_scheme == 3 && matches!(self.layout, Layout::Standard | Layout::Eten)
    }

    pub fn mobile_state(&self) -> MobileState {
        if self.composition_empty() {
            MobileState::Idle
        } else if !self.eng.is_empty() {
            self.eng.state()
        } else if self.pinyin_mobile() {
            self.pinyin_mobile_state()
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
        if self.mobile_on() || self.pinyin_mobile() || !self.eng.is_empty() { self.mobile_state() as u32 } else { 0 }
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
        if !self.mobile_on() {
            return;
        }
        if self.mobile_unfinished() {
            self.mobile_unfinished_row();
            self.mobile_rank();
            // More sentences were asked for than are listed, for the model to choose from.
            let mut sentences = 0;
            self.pred.retain(|p| {
                sentences += usize::from(p.key.starts_with(SENTENCE));
                !p.key.starts_with(SENTENCE) || sentences <= SENTENCES
            });
            return self.mobile_user_words(0);
        }
        if self.syls.is_empty() {
            return;
        }
        let word = self.display.clone();
        self.pred.retain(|p| !(p.start == 0 && p.word == word));
        self.pred.insert(0, Pred { word, reading: self.syls.clone(), start: 0, key: DECODED.to_string(), weight: 0.0, from_next: false });
        if self.syls.len() == 1 && self.cursor == 1 && self.predict_on {
            if let Some(st) = self.lm.clone() {
                self.mobile_characters_first(&st, 0, &[]);
            }
        }
        self.mobile_user_words(1);
    }

    /// Puts item `i` into the composition; with `send`, the whole composition then goes to the app.
    pub(super) fn mobile_choose(&mut self, i: usize, send: bool) -> Result<Output, EngineError> {
        self.mob_expanded = false;
        let soft = send && self.pred_sel.is_none() && i == 0 && self.mobile_unfinished();
        let p = self.pred.remove(i);
        let mut commit = String::new();
        // A prefix covers the first units only: the rest stays unfinished and is looked up again.
        let units: Vec<[Option<char>; 3]> = self.pend_prev.iter().chain([&self.pend]).filter(|u| u.iter().any(Option::is_some)).copied().collect();
        let rest = if p.start == self.syls.len() && p.reading.len() < units.len() { units[p.reading.len()..].to_vec() } else { Vec::new() };
        let tones: Vec<Option<char>> = self.mob_tones.iter().skip(p.reading.len()).copied().collect();
        if p.key == DECODED {
            self.clear_pred();
        } else if let Some(parts) = p.key.strip_prefix(SENTENCE) {
            let learning = std::mem::replace(&mut self.learning, false);
            let r = self.mobile_sentence(&p, parts);
            self.learning = learning;
            commit = r?;
        } else if soft {
            let (key, reading, word) = (p.key.clone(), p.reading.clone(), p.word.clone());
            let learning = std::mem::replace(&mut self.learning, false);
            let r = self.apply_pred(p, false);
            self.learning = learning;
            commit = r?.commit;
            if learning && !self.paused {
                let touched: Vec<Record> = self.learner.teach_soft(&record_key(key, None), &reading, &word, self.today(), PRESELECTED_WEIGHT).into_iter().collect();
                if !touched.is_empty() {
                    self.persist(&touched);
                }
            }
        } else {
            commit = self.apply_pred(p, false)?.commit;
        }
        if let Some((last, before)) = rest.split_last() {
            self.pend_prev = before.to_vec();
            self.pend = *last;
            self.mob_tones = tones;
            self.pred_dirty = true;
            return Ok(self.view(true, commit));
        }
        if send {
            commit.push_str(&self.take_commit());
        } else {
            self.pred_dirty = true;
        }
        Ok(self.view(true, commit))
    }

    /// Puts a sentence in as the words it was made of. One character is one syllable in every word of the lattice's spans.
    fn mobile_sentence(&mut self, p: &Pred, parts: &str) -> Result<String, EngineError> {
        let (mut commit, mut at) = (String::new(), 0);
        let chars: Vec<char> = p.word.chars().collect();
        for n in parts.split(',').filter_map(|n| n.parse::<usize>().ok()) {
            let word = Pred { word: chars[at..at + n].iter().collect(), reading: p.reading[at..at + n].to_vec(), start: self.syls.len(), key: String::new(), weight: 0.0, from_next: false };
            commit.push_str(&self.apply_pred(word, false)?.commit);
            at += n;
        }
        Ok(commit)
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
            // The marks of Microsoft Bopomofo, which people and key remapping programs send (docs/spec/mobile-scheme.md §4).
            m => ms_ctrl_punct_of(k.ch, m),
        }
    }

    pub(super) fn mobile_key(&mut self, k: Key) -> Result<Output, EngineError> {
        if k.modifiers & !MOD_SHIFT != 0 && self.mobile_punct(k).is_none() {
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
                self.mobile_warm();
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
        match k.kind {
            KeyKind::Char | KeyKind::Keypad if !shift && ('1'..='9').contains(&k.ch) => {
                let i = row + (k.ch as usize - '1' as usize);
                return if i < len { self.mobile_choose(i, true).map(Some) } else { self.mobile_noop().map(Some) };
            }
            KeyKind::Enter => return self.mobile_choose(sel, false).map(Some),
            KeyKind::Space => return self.mobile_composing(k).map(Some),
            _ if self.mobile_punct(k).is_some() && !(k.modifiers == 0 && k.ch == self.mobile_first_tone_key()) => return self.mobile_composing(k).map(Some),
            _ => {}
        }
        let Some((to, expanded)) = phone_step(k, sel, len, self.mob_expanded, self.cand_vertical) else { return Ok(None) };
        if expanded && !self.mob_expanded {
            self.mobile_extend();
        }
        (self.pred_sel, self.mob_expanded) = (to, expanded);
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
                if !unfinished {
                    return self.mobile_noop();
                }
                return self.mobile_tone(t);
            }
        }
        // A program that gives the keyboard Mac punctuation sends both the first-tone key and the key of 、 as Ctrl+': after a syllable typed in full
        // it is the first tone, and the mark when pressed again.
        if k.kind == KeyKind::Char && k.ch == '\'' && k.modifiers == MOD_CONTROL && self.mobile_first_tone_key() == '\'' && self.pred_sel.is_none() && self.mobile_last_is_syllable() {
            return self.mobile_tone(0);
        }
        if k.kind == KeyKind::Space && plain {
            // docs/spec/mobile-scheme.md §4, the Space setting (`set_space_behavior`): 1 the first Space is the first tone, 2 a choice stays in.
            if self.space_behavior == 1 && self.pred_sel.is_none() && unfinished && self.pend_prev.is_empty() && self.mob_tones.is_empty() {
                let syl: String = self.pend.iter().flatten().collect();
                if self.mobile_syllable(&syl) {
                    return self.mobile_tone(0);
                }
            }
            if self.space_behavior == 2 && (self.pred_sel.is_some() || unfinished) {
                let i = self.pred_sel.unwrap_or(0);
                return if i < self.pred.len() { self.mobile_choose(i, false) } else { self.mobile_noop() };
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
                self.mobile_extend();
                self.pred_sel = Some(0);
                self.mob_expanded = !self.cand_vertical;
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
            KeyKind::Backspace if unfinished && self.mob_tones.get(self.pend_prev.len()).is_some_and(Option::is_some) => {
                self.mob_tones.pop(); // the tone goes first
                self.pred_dirty = true;
                self.handled()
            }
            KeyKind::Backspace if unfinished => {
                if let Some(c) = self.pend.iter().rposition(Option::is_some) {
                    self.pend[c] = None;
                }
                if self.pend.iter().all(Option::is_none) {
                    self.pend = self.pend_prev.pop().unwrap_or_default();
                    self.mob_tones.truncate(self.pend_prev.len() + 1);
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
        let closed = self.mob_tones.get(self.pend_prev.len()).is_some_and(Option::is_some);
        if closed && !self.abbr_composer() {
            return self.mobile_noop();
        }
        if closed || (self.abbr_composer() && self.pend[col..].iter().any(Option::is_some)) {
            let units = self.pend_prev.len() + 1;
            if units >= ABBR_MAX_UNITS || self.syls.len() + units >= self.unit_cap() {
                return self.mobile_noop();
            }
            self.pend_prev.push(std::mem::take(&mut self.pend));
        }
        self.start_syllable(ch, col, sym);
        self.handled()
    }

    /// A tone key on unfinished symbols: it ends the only unit when that is a syllable, else the last unit keeps the tone (`ㄇˊ`).
    fn mobile_tone(&mut self, t: usize) -> Result<Output, EngineError> {
        let at = self.pend_prev.len();
        if at == 0 && self.mob_tones.is_empty() {
            let syl = format!("{}{}", self.pend.iter().flatten().collect::<String>(), TONE_MARKS[t]);
            if self.mobile_syllable(&syl) {
                let old = std::mem::take(&mut self.pred);
                return self.finish_syllable(t, old, false);
            }
        }
        self.mob_tones.resize(at + 1, None);
        self.mob_tones[at] = Some(TONE_MARKS[t].chars().next().unwrap_or(FIRST_TONE));
        self.pred_dirty = true;
        self.handled()
    }

    /// Whether some Han character is read `syl` (the lexicon also lists each symbol under itself: `ㄇ` is no syllable).
    /// The unit being typed is a whole syllable, not only its first symbol.
    fn mobile_last_is_syllable(&self) -> bool {
        self.pend.iter().flatten().count() > 1 && self.mobile_syllable(&self.pend.iter().flatten().collect())
    }

    fn mobile_syllable(&self, syl: &String) -> bool {
        self.lex.entries(std::slice::from_ref(syl)).iter().any(|(w, _)| w.chars().all(is_han))
    }

    /// The unfinished symbols with the tones they were closed with.
    pub(super) fn mobile_pending(&self) -> String {
        let mut s = String::new();
        for (i, u) in self.pend_prev.iter().chain([&self.pend]).enumerate() {
            s.extend(u.iter().flatten());
            s.extend(self.mob_tones.get(i).copied().flatten());
        }
        s
    }

    /// The part of the row an output carries: (first item, items, columns).
    pub(super) fn mobile_window(&self) -> (usize, usize, u32) {
        phone_window(self.pred.len(), self.pred_sel, self.mob_expanded)
    }

    fn mobile_units(&self) -> Vec<Unit> {
        self.pend_prev
            .iter()
            .chain([&self.pend])
            .enumerate()
            .filter(|(_, u)| u.iter().any(Option::is_some))
            .map(|(i, u)| Unit { chars: u.iter().flatten().copied().collect(), done: false, tone: self.mob_tones.get(i).copied().flatten() })
            .collect()
    }

    /// The context in front of syllable `s`: the learner's key and the model's history word.
    fn mobile_context(&self, s: usize, st: &LmState) -> (String, String) {
        let disp: Vec<char> = self.display.chars().collect();
        let end = (0..s).map(|j| self.token_width(j)).sum::<usize>().min(disp.len());
        let key = context_key(&format!("{}{}", self.left, disp[..end].iter().collect::<String>()));
        let v = history(if key == crate::learn::SENTINEL { "" } else { &key }, &st.lm).to_string();
        (key, v)
    }

    /// The words from syllable `s` on over the finished syllables and `units`, each unit matched on its own.
    fn mobile_query(&self, st: &LmState, s: usize, units: &[Unit], mode: Mode, limit: usize) -> Vec<Pred> {
        if (s..self.syls.len()).any(|i| self.is_punct(i)) {
            return Vec::new();
        }
        let mut all: Vec<Unit> = self.syls[s..].iter().filter_map(|y| unit_of_syllable(y)).collect();
        if all.len() != self.syls.len() - s {
            return Vec::new();
        }
        all.extend_from_slice(units);
        let (key, v) = self.mobile_context(s, st);
        let today = self.today();
        let mut out: Vec<Pred> = predict_capped(st.capped.predict_index(&st.lm), &st.lm, st.lm.scoring(self.profile), &v, &all, mode, limit, None)
            .into_iter()
            .map(|(word, _, _, reading)| {
                let weight = self.learned_weight(&key, None, &reading, &word, today);
                Pred { word, reading, start: s, key: key.clone(), weight, from_next: false }
            })
            .collect();
        out.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        out
    }

    fn mobile_push(&mut self, items: impl IntoIterator<Item = Pred>) {
        for p in items {
            if self.pred.len() < LIST_MAX && self.pred.iter().all(|o| o.word != p.word) {
                self.pred.push(p);
            }
        }
    }

    /// docs/spec/mobile-scheme.md §3: with one character typed since syllable `s`, the characters it can be come first, and the words that go on
    /// past what is typed follow them, chosen before or not.
    fn mobile_characters_first(&mut self, st: &LmState, s: usize, units: &[Unit]) {
        let typed = self.syls.len() + units.len();
        let more = self.mobile_query(st, s, units, Mode::MX, PREDICT_MAX);
        self.mobile_push(more);
        self.pred.sort_by_key(|p| p.start + p.reading.len() > typed);
    }

    /// docs/spec/mobile-scheme.md §3: the words over every unit (the row as computed, or the toned lookup), words that start in the finished
    /// syllables, sentences, then words over the first units only.
    fn mobile_unfinished_row(&mut self) {
        let n = self.syls.len();
        let Some(st) = self.lm.clone().filter(|_| self.predict_on && self.cursor == n) else { return };
        let units = self.mobile_units();
        let toned = units.iter().any(|u| u.tone.is_some());
        if toned {
            self.pred = self.mobile_query(&st, n, &units, Mode::MX, PREDICT_MAX);
        }
        if toned || units.len() > 1 {
            for s in (n.saturating_sub(MIXED_BACK)..n).rev() {
                let items = self.mobile_query(&st, s, &units, Mode::MX, 3);
                self.mobile_push(items);
            }
        }
        if units.len() < 2 {
            self.mobile_characters_first(&st, n, &units);
            return;
        }
        let (key, v) = self.mobile_context(n, &st);
        let mut spans = std::mem::take(&mut self.mob_spans);
        let (sentences, prefixes) =
            abbr_lattice::search(st.capped.predict_index(&st.lm), &st.lm, st.lm.scoring(self.profile), st.lm.word_id(&v), &units, &mut spans, if self.mobile_model().is_some() { RANK_MAX } else { SENTENCES });
        self.mob_spans = spans;
        let item = |s: abbr_lattice::Sentence, key: &str| Pred { word: s.word, reading: s.reading, start: n, key: key.to_string(), weight: 0.0, from_next: false };
        self.mobile_push(sentences.into_iter().map(|s| {
            let parts: Vec<String> = s.parts.iter().map(usize::to_string).collect();
            item(s, &format!("{SENTENCE}{}", parts.join(",")))
        }));
        self.mobile_push(prefixes.into_iter().map(|s| item(s, &key)));
    }

    /// The small model, when the semantic correction is on.
    fn mobile_model(&self) -> Option<Arc<TinyLm>> {
        self.tinylm.clone().filter(|_| self.rerank_on)
    }

    /// What the small model reads in front of the words it compares. More changes nothing (docs/spec/mobile-scheme.md §5) and takes longer to read.
    fn mobile_front(&self, m: &TinyLm, shown: &str, n: usize) -> String {
        let left = if m.left_len().is_some() { &self.left_full } else { &self.left };
        m.key_for_pred(&last_chars(&format!("{left}{shown}"), FRONT_MAX), n)
    }

    /// Reads the text in front while the first key is answered: the keys after it find it read.
    fn mobile_warm(&mut self) {
        let Some(m) = self.mobile_model().filter(|_| self.predict_on) else { return };
        let (key, epoch, pool) = (self.mobile_front(&m, "", 1), m.pred_epoch(), self.rerank_pool);
        // The one before may still hold the model, and a key that finds it held leaves the row unordered: this one waits for it, and the key waits for
        // this one.
        let before = self.mob_warm.take();
        // A thread that does not start leaves the work to the key that needs it.
        self.mob_warm = std::thread::Builder::new().spawn(move || {
            if let Some(t) = before {
                let _ = t.join();
            }
            let _ = crate::tinylm::rowpool::scope(pool, || m.ll_pred_at(&["\u{7684}"], &key, epoch));
        }).ok();
    }

    /// docs/spec/mobile-scheme.md §5: the words and sentences over every unfinished unit that nobody chose before, at most `RANK_MAX`, are ordered by
    /// the small model, which reads more of the text in front than the word in front. They keep the places they have between them. One symbol alone
    /// says too little.
    fn mobile_rank(&mut self) {
        let units = self.mobile_units();
        if units.iter().map(|u| u.chars.len()).sum::<usize>() < 2 {
            return;
        }
        let Some(m) = self.mobile_model() else { return };
        let (n, len) = (self.syls.len(), units.len());
        let at: Vec<usize> = self.pred.iter().enumerate()
            .filter(|(_, p)| p.weight <= 0.0 && p.start == n && p.word.chars().count() == len && p.word.chars().all(is_han))
            .map(|(i, _)| i).take(RANK_MAX.min(RANK_CHARS / (len - 1).max(1))).collect();
        if at.len() < 2 {
            return;
        }
        if let Some(t) = self.mob_warm.take() {
            let _ = t.join();
        }
        let key = self.mobile_front(&m, &self.display, len);
        if self.mob_scores.0 != key {
            self.mob_scores = (key.clone(), HashMap::new());
        }
        // A word's score does not depend on the words it is asked with, and most of them were on the row of the key before.
        let known = &mut self.mob_scores.1;
        let words: Vec<&str> = at.iter().map(|&i| self.pred[i].word.as_str()).filter(|w| !known.contains_key(*w)).collect();
        if !words.is_empty() {
            let Some(Ok(ll)) = crate::tinylm::rowpool::scope(self.rerank_pool, || m.ll_pred(&words, &key)) else { return };
            known.extend(words.iter().map(|w| w.to_string()).zip(ll));
        }
        let ll: Vec<f64> = at.iter().map(|&i| known[&self.pred[i].word]).collect();
        let mut order: Vec<usize> = (0..at.len()).collect();
        order.sort_by(|&a, &b| ll[b].total_cmp(&ll[a]));
        let mut from: Vec<usize> = (0..self.pred.len()).collect();
        at.iter().zip(&order).for_each(|(&i, &j)| from[i] = at[j]);
        let mut items: Vec<Option<Pred>> = std::mem::take(&mut self.pred).into_iter().map(Some).collect();
        self.pred = from.into_iter().filter_map(|i| items[i].take()).collect();
    }

    /// S3 lists up to `LIST_MAX` items: more words over the units, or the other words read as the last one is.
    fn mobile_extend(&mut self) {
        let Some(st) = self.lm.clone() else { return };
        let n = self.syls.len();
        let units = self.mobile_units();
        let items = if units.is_empty() {
            let s = n.saturating_sub(self.path.last().map_or(1, |p| p.syllables));
            self.mobile_query(&st, s, &[], Mode::MX, LIST_MAX)
        } else {
            self.mobile_query(&st, n, &units, Mode::MX, LIST_MAX)
        };
        self.mobile_push(items);
    }

    /// The wheel and the page buttons: a page on or back, the selection on its first item; nothing while no item is highlighted.
    pub(super) fn mobile_page(&mut self, delta: i32) -> Output {
        let Some(sel) = self.pred_sel else { return self.view(false, String::new()) };
        self.pred_sel = Some(phone_page(sel, self.pred.len(), self.mob_expanded, delta));
        self.view(true, String::new())
    }

    /// The reading of item `i` of the last output's candidates, its syllables apart; only for the vertical list, which shows it.
    pub fn mobile_reading(&self, i: usize) -> Option<String> {
        if !self.mobile_on() || !self.cand_vertical || !self.eng.is_empty() {
            return None;
        }
        let (first, n, _) = self.mobile_window();
        let p = self.pred[first..first + n].get(i)?;
        Some(p.reading.iter().map(|y| y.strip_prefix(PUNCT_PREFIX).unwrap_or(y)).collect::<Vec<_>>().join(" "))
    }

    /// docs/spec/mobile-scheme.md §9: replaces the user's words. One per line: the word, a tab, its reading with the syllables apart, and anything after
    /// another tab. Lines that are empty, begin with `#`, or do not have one Zhuyin syllable per character are passed over. Returns how many were taken.
    pub fn set_user_words(&mut self, text: &str) -> usize {
        self.user_words = text
            .trim_start_matches('\u{feff}')
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut f = l.split('\t');
                let (word, reading) = (f.next()?.trim(), f.next()?);
                let reading: Vec<String> = reading.split_whitespace().map(str::to_string).collect();
                let ok = word.chars().count() == reading.len() && (1..=ABBR_MAX_UNITS).contains(&reading.len()) && word.chars().all(is_han);
                (ok && reading.iter().all(|y| self.lex.has_syllable(y))).then(|| (word.to_string(), reading))
            })
            .take(USER_WORDS_MAX)
            .collect();
        self.user_words.len()
    }

    /// Puts the user's words that match what is typed at `at`: the longest first, each over everything from where it starts.
    fn mobile_user_words(&mut self, at: usize) {
        let n = self.syls.len();
        let Some(st) = self.lm.clone().filter(|_| !self.user_words.is_empty() && self.predict_on && self.cursor == n) else { return };
        let units = self.mobile_units();
        let mut found: Vec<Pred> = Vec::new();
        for s in n.saturating_sub(ABBR_MAX_UNITS)..=n {
            let mut all: Vec<Unit> = self.syls[s..].iter().filter_map(|y| unit_of_syllable(y)).collect();
            if all.len() != n - s || (s..n).any(|i| self.is_punct(i)) {
                continue;
            }
            all.extend_from_slice(&units);
            if all.is_empty() {
                continue;
            }
            let hits: Vec<(String, Vec<String>)> = self.user_words.iter().filter(|(_, r)| crate::predict::reading_matches_in(&all, r, Mode::MX)).cloned().collect();
            if !hits.is_empty() {
                let (key, _) = self.mobile_context(s, &st);
                found.extend(hits.into_iter().map(|(word, reading)| Pred { word, reading, start: s, key: key.clone(), weight: 0.0, from_next: false }));
            }
        }
        for p in found.into_iter().rev() {
            // The decoded composition stays item 0; the same word from another source goes.
            if at > 0 && self.pred.first().is_some_and(|d| d.word == p.word) {
                continue;
            }
            self.pred.retain(|o| o.key == DECODED || o.word != p.word);
            self.pred.insert(at.min(self.pred.len()), p);
        }
        self.pred.truncate(LIST_MAX);
    }
}
