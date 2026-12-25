//! docs/spec/mobile-scheme.md: key scheme 3, typing Zhuyin the way a phone does. The first item of the row is preselected, Space confirms it and
//! sends it, Tab goes to the next one, and the first tone has a key of its own. Only the Zhuyin layouts come here; schemes 0 to 2 never do.
//!
//! The row is `Engine::pred` and the highlighted item `Engine::pred_sel`, as in the other schemes, so the output, the mouse and the learner need no
//! second path. What is new is the whole-composition item in front of it (`mobile_row`) and `Engine::mob_expanded`.
use super::*;
use crate::abbr_lattice;
use crate::predict::{predict_capped, Index, FIRST_TONE};

/// The `key` of the row item that stands for the composition as decoded: choosing it changes nothing, so nothing is learned from it.
pub(super) const DECODED: &str = "\u{1}decoded";
/// The `key` of a sentence put together from several words begins with this; the syllables of each word follow, with commas. It goes in word by word
/// (the decoder drops a fixed word the lexicon lacks), and it is nothing to learn.
const SENTENCE: &str = "\u{1}sentence";
/// The `key` of an English word or an emoji: it goes in as it is, in place of everything from its start on, and it is nothing to learn.
const LITERAL: &str = "\u{1}literal";
/// Before the learner's key of a word a slip explains: how many units it stands for, and a comma.
const SLIP: &str = "\u{1}slip";
/// The most items after `↓`: rare characters too (§3).
pub(super) const EXTEND_MAX: usize = LIST_MAX * 10;
/// With a rolling row (`set_mobile_scroll`), the items kept in sight after the highlighted one.
const LOOKAHEAD: usize = 2;
/// A front part offered over the finished syllables is at most this long.
const PART_MAX: usize = 6;
/// How far behind the likeliest character of a syllable, in the model's logarithm, one is still offered early.
const RARE: f64 = 4.0;
/// `mobile_slips`: how many other spellings are looked up, how many words come of them, and for how many units.
const SLIP_LOOKUPS: usize = 12;
const SLIP_WORDS: usize = 2;
const SLIP_MARGIN: f64 = 1.0;
const SLIP_UNITS: usize = 4;
/// How much likelier the text has to be, in the model's logarithm, for a syllable to be taken apart (`mobile_apart`).
const APART_MARGIN: f64 = 1.5;
/// `short_cost`, natural logarithm: for a syllable of several symbols, and for a single symbol. From 4 to 8 the first gives the same hits (§7).
const SHORT_COST: f64 = 4.0;
const SHORT_SINGLE: f64 = 2.0;
/// The least letters of an English word offered between Chinese ones.
pub(super) const ENGLISH_MIN: usize = 3;
/// Where an English word goes when the keys make sense in Chinese too, and an emoji: late in the first nine.
pub(super) const ENGLISH_AT: usize = 5;
pub(super) const EMOJI_AT: usize = 7;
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

/// What a Space that marked the first tone changed: the symbols it ended, the syllable they became, and the choices as they were.
pub(super) struct Marked {
    pend: [Option<char>; 3],
    syllable: String,
    fixed: Vec<Fixed>,
}

/// `mobile_ui_state`: composing, and Space marks the first tone instead of confirming item 0.
const UI_SPACE_MARKS: u32 = 5;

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
/// expanded. `None` for every other key. `len` is not 0. In a row that is not expanded the first item highlighted is S1, where it is the preselected
/// one: the digits and Backspace then mean what they mean there. The vertical list keeps its highlight on the first item, and so does every list with
/// `apart`: S1 does not stand for the first item there, because Space marks the first tone.
pub(super) fn phone_step(k: Key, sel: usize, len: usize, expanded: bool, vertical: bool, apart: bool) -> Option<(Option<usize>, bool)> {
    let shift = k.modifiers & MOD_SHIFT != 0;
    let to = match k.kind {
        KeyKind::Tab if shift && (sel == 0 || (sel == 1 && !expanded && !apart)) => return Some((None, false)),
        KeyKind::Tab if shift => sel - 1,
        KeyKind::Tab => (sel + 1) % len,
        KeyKind::Right => (sel + 1).min(len - 1),
        KeyKind::Left => sel.saturating_sub(1),
        // The vertical list (docs/spec/mobile-scheme.md §4) has no grid: the arrows go item by item.
        KeyKind::Down if vertical => (sel + 1).min(len - 1),
        KeyKind::Up if vertical => sel.saturating_sub(1),
        KeyKind::Down if !expanded => return Some((Some(sel), true)),
        KeyKind::Down if sel / PAGE_SIZE * PAGE_SIZE + PAGE_SIZE < len => (sel + PAGE_SIZE).min(len - 1),
        KeyKind::Up if expanded && sel < PAGE_SIZE => return Some(phone_at(sel, false, vertical || apart)),
        KeyKind::Up if expanded => sel - PAGE_SIZE,
        KeyKind::PageDown if expanded => (sel + LIST_MAX).min(len - 1),
        KeyKind::PageUp if expanded => sel.saturating_sub(LIST_MAX),
        KeyKind::Down | KeyKind::Up | KeyKind::PageDown | KeyKind::PageUp => sel,
        KeyKind::Esc if expanded => return Some(phone_at(sel, false, vertical || apart)),
        KeyKind::Esc | KeyKind::Backspace => return Some((None, false)),
        _ => return None,
    };
    Some(phone_at(to, expanded, vertical || apart))
}

/// The highlight on item `to`, or S1 (see `phone_step`).
fn phone_at(to: usize, expanded: bool, stays: bool) -> (Option<usize>, bool) {
    ((to > 0 || expanded || stays).then_some(to), expanded)
}

/// The first item of a rolling row: the highlighted one always has `LOOKAHEAD` more to its right, until the list ends.
fn rolled(len: usize, sel: usize) -> usize {
    (sel + LOOKAHEAD + 1).saturating_sub(PAGE_SIZE).min(len.saturating_sub(PAGE_SIZE))
}

/// The part of a list an output carries: (first item, items, columns).
pub(super) fn phone_window(len: usize, sel: Option<usize>, expanded: bool, scroll: bool) -> (usize, usize, u32) {
    let size = if expanded { LIST_MAX } else { PAGE_SIZE };
    let sel_at = sel.unwrap_or(0);
    let first = if scroll && !expanded { rolled(len, sel_at) } else { sel_at / size * size };
    (first, (len - first).min(size), if expanded && sel.is_some() { PAGE_SIZE as u32 } else { 0 })
}

/// The item digit 1 stands for: the first of the row the highlight is in.
pub(super) fn phone_row(len: usize, sel: usize, expanded: bool, scroll: bool) -> usize {
    if scroll && !expanded { rolled(len, sel) } else { sel / PAGE_SIZE * PAGE_SIZE }
}

/// The wheel and the page buttons, also before anything is highlighted: the first item of the page on or back, the last page followed by the first.
/// A rolling row goes nine items on or back and stops at both ends. `None`: nothing to turn to; else as `phone_step`.
pub(super) fn phone_page(sel: Option<usize>, len: usize, expanded: bool, stays: bool, delta: i32, scroll: bool) -> Option<Option<usize>> {
    let size = if expanded { LIST_MAX } else { PAGE_SIZE };
    let at = sel.unwrap_or(0);
    if len == 0 || (sel.is_none() && (delta < 0 || len <= size)) {
        return None;
    }
    let to = if scroll && !expanded {
        if delta > 0 { (at + size).min(len - 1) } else { at.saturating_sub(size) }
    } else {
        let pages = len.div_ceil(size);
        (at / size + if delta > 0 { 1 } else { pages - 1 }) % pages * size
    };
    Some(phone_at(to, expanded, stays).0)
}

/// A choice that was not the first item, by what was typed for it. Holds input text: no `Debug`.
pub(super) struct Recent {
    typed: String,
    word: String,
    reading: Vec<String>,
}

/// The most choices remembered this way.
const RECENT_MAX: usize = 300;

/// docs/spec/mobile-scheme.md §3: the emoji of a word, from data/emoji.tsv.
pub(super) fn emoji_of(word: &str) -> Option<&'static str> {
    static EMOJI: std::sync::OnceLock<HashMap<&'static str, &'static str>> = std::sync::OnceLock::new();
    let table = EMOJI.get_or_init(|| {
        let lines = include_str!("../../../data/emoji.tsv").lines().filter(|l| !l.starts_with('#'));
        lines.filter_map(|l| l.split_once('\t')).flat_map(|(e, words)| words.split(' ').map(move |w| (w, e))).collect()
    });
    table.get(word).copied()
}

/// Whether `chars` are a syllable in some tone. The lexicon also lists every symbol under itself, and an initial alone is none, but for ㄓ to ㄙ.
fn toneless(idx: &Index, chars: &[char]) -> bool {
    !matches!(chars, ['ㄅ'..='ㄒ']) && idx.has_toneless_syllable(chars)
}

/// docs/spec/mobile-scheme.md §5: what it costs (natural log) that `reading` goes on past what was typed: a unit that is a whole syllable as typed
/// (`ㄊㄧ`) was most likely meant as that one, not as the beginning of a longer one (`ㄊㄧㄢ`). A single symbol counts for less, and for nothing while
/// all units are single symbols, a way of typing of its own. `full`: some unit of the whole line has more than one. `last`: the units end with the
/// one still being typed.
pub(crate) fn short_cost(idx: &Index, units: &[Unit], reading: &[String], full: bool, last: bool) -> f64 {
    if units.len() != reading.len() {
        return 0.0;
    }
    let one = |(i, (u, r)): (usize, (&Unit, &String))| {
        if u.done || r.chars().filter(|c| !crate::predict::TONES.contains(c)).count() <= u.chars.len() || !toneless(idx, &u.chars) {
            return 0.0;
        }
        let cost = if u.chars.len() > 1 { SHORT_COST } else if full { SHORT_SINGLE } else { 0.0 };
        if last && i + 1 == units.len() { cost / 2.0 } else { cost }
    };
    units.iter().zip(reading).enumerate().map(one).sum()
}

/// Whether some unit has more than one symbol (`short_cost`).
pub(crate) fn typed_full(units: &[Unit]) -> bool {
    units.iter().any(|u| u.chars.len() > 1)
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
        if self.mobile_space_marks() {
            UI_SPACE_MARKS
        } else if self.mobile_on() || self.pinyin_mobile() || !self.eng.is_empty() {
            self.mobile_state() as u32
        } else {
            0
        }
    }

    /// docs/spec/mobile-scheme.md §4, the Space setting 1: Space is the first tone of the last unit. That unit has no tone and is a syllable some
    /// character has in the first tone; and it is the only one, or an earlier one has a tone (units typed without any are a phone's way of typing).
    fn mobile_space_marks(&self) -> bool {
        self.mobile_state() == MobileState::Composing && self.mobile_tone_open()
    }

    /// The same whatever is highlighted: S1 is then not the first item.
    fn mobile_tone_open(&self) -> bool {
        self.space_behavior == 1
            && self.mobile_on()
            && self.mob_tones.get(self.pend_prev.len()).copied().flatten().is_none()
            && (0..self.pend_prev.len()).all(|i| self.mob_tones.get(i).copied().flatten().is_some())
            && self.pend.iter().any(Option::is_some)
            && self.mobile_syllable(&self.pend.iter().flatten().collect())
    }

    /// The tones end with the last unit that has one: a unit without a tone is the same as one never closed.
    fn mobile_trim_tones(&mut self) {
        while self.mob_tones.last() == Some(&None) {
            self.mob_tones.pop();
        }
    }

    /// The item Space would send while nothing is highlighted.
    pub fn mobile_preselected(&self) -> Option<usize> {
        (self.mobile_on() && self.mobile_state() == MobileState::Composing && !self.pred.is_empty() && !self.mobile_space_marks()).then_some(0)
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
            let split = self.mobile_unfinished_row();
            self.mobile_rank();
            // More sentences were asked for than are listed, for the model to choose from.
            let mut sentences = 0;
            self.pred.retain(|p| {
                sentences += usize::from(p.key.starts_with(SENTENCE));
                !p.key.starts_with(SENTENCE) || sentences <= SENTENCES
            });
            self.mobile_other_cuts(split);
            self.mobile_slots();
            self.mobile_slips();
            self.mobile_chosen_first(usize::from(!self.pred.is_empty()));
            self.mobile_english();
            self.mobile_user_words(0);
            self.mobile_recent();
            return self.mobile_emoji(self.syls.len());
        }
        if self.syls.is_empty() {
            return;
        }
        let (n, base) = (self.syls.len(), self.mobile_base());
        let word = self.span_text(base, n);
        self.pred.retain(|p| p.start >= base && !(p.start == base && p.word == word));
        self.pred.insert(0, Pred { word, reading: self.syls[base..].to_vec(), start: base, key: DECODED.to_string(), weight: 0.0, from_next: false });
        if self.cursor == n && self.predict_on {
            if let Some(st) = self.lm.clone() {
                if n - base == 1 {
                    self.mobile_characters_first(&st, base, &[]);
                } else {
                    self.mobile_parts(&st, base);
                }
            }
        }
        self.mobile_user_words(1);
        self.mobile_recent();
        if self.cursor == n {
            self.mobile_emoji(base);
        }
    }

    /// docs/spec/mobile-scheme.md §6: the same keys give the last choice for them as the second item at the latest, also one the learner does not keep (a
    /// single character on its own, a word it has no context for). In memory only.
    pub(super) fn recent_add(&mut self, typed: String, word: String, reading: Vec<String>) {
        if !self.learning || self.paused || typed.is_empty() {
            return;
        }
        self.mob_recent.retain(|r| r.typed != typed);
        if self.mob_recent.len() == RECENT_MAX {
            self.mob_recent.remove(0);
        }
        self.mob_recent.push(Recent { typed, word, reading });
    }

    pub(super) fn recent(&self, typed: &str) -> Option<(String, Vec<String>)> {
        self.mob_recent.iter().find(|r| self.learning_read && r.typed == typed).map(|r| (r.word.clone(), r.reading.clone()))
    }

    /// What the list is about, and where it starts: the unfinished symbols, else the finished syllables not chosen yet.
    fn mobile_typed(&self) -> (usize, String) {
        if self.mobile_unfinished() {
            return (self.syls.len(), self.mobile_pending());
        }
        let base = self.mobile_base();
        (base, self.syls[base..].join(" "))
    }

    fn mobile_recent(&mut self) {
        let (start, typed) = self.mobile_typed();
        // Without a reading it is one of the kinds made only for these keys, or starts elsewhere: it is moved, not made.
        let Some((word, reading)) = self.recent(&typed) else { return };
        match self.pred.iter().position(|p| p.word == word) {
            Some(i) if i > 1 => self.pred[1..=i].rotate_right(1),
            Some(_) => {}
            // It came from the expanded list.
            None if !reading.is_empty() && self.cursor == self.syls.len() => {
                let Some(st) = self.lm.clone() else { return };
                let key = self.mobile_context(start, &st).0;
                self.pred.insert(self.pred.len().min(1), Pred { word, reading, start, key, weight: 0.0, from_next: false });
                self.pred.truncate(LIST_MAX);
            }
            None => {}
        }
    }

    /// The syllables in front of this one are chosen already (`mob_from`): the list is about the rest. With nothing left it is about all of them.
    fn mobile_base(&self) -> usize {
        if self.mob_from < self.syls.len() { self.mob_from } else { 0 }
    }

    /// docs/spec/mobile-scheme.md §3, several finished syllables: after the text as decoded come the parts of it that can be chosen alone, the way they
    /// are read in it: the front without its last word, the first word, the first character; then other words over the front.
    fn mobile_parts(&mut self, st: &LmState, base: usize) {
        let n = self.syls.len();
        if (base..n).any(|i| self.is_punct(i)) {
            return;
        }
        let mut row = std::mem::take(&mut self.pred).into_iter();
        let decoded = row.next();
        let later: Vec<Pred> = row.collect();
        // The words of the decoded text from `base` on, when they fall on it.
        let (mut at, mut ends) = (0, Vec::new());
        for w in &self.path {
            at += w.syllables;
            if at > base {
                ends.push(at);
            }
        }
        if at != n {
            ends.clear();
        }
        self.pred.extend(decoded);
        let whole = self.mobile_query(st, base, n, &[], Mode::MX, PREDICT_MAX);
        let singles = self.mobile_scored(st, base, base + 1, &[], Mode::MX, PREDICT_MAX);
        let two = n - base == 2;
        let mut whole = whole.into_iter();
        self.mobile_push(whole.by_ref().take(if two { 3 } else { 1 }));
        let mut later = later.into_iter();
        if two {
            self.mobile_push(later.by_ref().take(2));
        } else if ends.len() > 1 {
            let (key, _) = self.mobile_context(base, st);
            let mut from = base;
            let parts: Vec<String> = ends[..ends.len() - 1].iter().map(|&e| (e - std::mem::replace(&mut from, e)).to_string()).collect();
            let long = ends[ends.len() - 2];
            let part = |to: usize, key: String| Pred { word: self.span_text(base, to), reading: self.syls[base..to].to_vec(), start: base, key, weight: 0.0, from_next: false };
            let front = (parts.len() > 1).then(|| part(long, format!("{SENTENCE}{}", parts.join(","))));
            let first = part(ends[0], key);
            self.mobile_push(front.into_iter().chain([first]));
        }
        let first = self.span_text(base, base + 1);
        // A character far behind the best one is rare: it waits for the end of the list.
        let least = singles.iter().map(|x| x.0).fold(f64::MIN, f64::max) - RARE;
        let (common, rare): (Vec<_>, Vec<_>) = singles.into_iter().partition(|(s, p)| *s >= least || p.weight > 0.0);
        let (same, mut other): (Vec<Pred>, Vec<Pred>) = common.into_iter().map(|x| x.1).partition(|p| p.word == first);
        let few = other.split_off(other.len().min(if two { 2 } else { 0 }));
        self.mobile_push(same.into_iter().chain(other));
        for to in (base + 2..n.min(base + PART_MAX + 1)).rev() {
            let words = self.mobile_query(st, base, to, &[], Mode::MX, 2);
            self.mobile_push(words);
        }
        self.mobile_push(whole);
        self.mobile_push(few);
        self.mobile_push(later);
        self.mobile_push(rare.into_iter().map(|x| x.1));
        self.mobile_chosen_first(1);
    }

    /// What was chosen before goes to place `at` and after it, when it covers no more than what is typed: two items at most.
    fn mobile_chosen_first(&mut self, at: usize) {
        let typed = self.syls.len() + self.mobile_units().len();
        let mut to = at;
        for i in at..self.pred.len() {
            if to == at + 2 {
                break;
            }
            let p = &self.pred[i];
            if p.weight > 0.0 && p.start + p.reading.len() <= typed {
                self.pred[to..=i].rotate_right(1);
                to += 1;
            }
        }
    }

    /// Every unit is a whole syllable: nothing is abbreviated.
    fn mobile_whole(&self, idx: &Index, units: &[Unit]) -> bool {
        units.iter().all(|u| u.done || (u.tone.is_none() && toneless(idx, &u.chars)))
    }

    /// docs/spec/mobile-scheme.md §3: where every unit is a whole syllable, a word that takes one for two initials (`ㄗㄨㄛ` `ㄊ` `ㄧ` `ㄇㄨ`) goes behind the
    /// best item over the units, unless it was chosen before. `split`: the place of the text that is ahead of it as the likelier one.
    fn mobile_other_cuts(&mut self, split: Option<usize>) {
        let (n, units) = (self.syls.len(), self.mobile_units());
        let Some(st) = self.lm.as_ref() else { return };
        if !self.mobile_whole(st.capped.predict_index(&st.lm), &units) {
            return;
        }
        let Some(best) = self.pred.iter().position(|p| p.start == n && p.reading.len() == units.len()) else { return };
        let from = split.map_or(0, |i| i + 1).min(best);
        self.pred[from..=best].sort_by_key(|p| p.start == n && p.reading.len() > units.len() && p.weight <= 0.0);
    }

    /// docs/spec/mobile-scheme.md §3, three unfinished units or more: right after the best item come its own front parts and one character, so that the
    /// first places are not all readings of the same length.
    fn mobile_slots(&mut self) {
        let (n, units) = (self.syls.len(), self.mobile_units().len());
        let Some(best) = self.pred.first().filter(|p| p.start == n && p.reading.len() == units) else { return };
        if units < 3 {
            return;
        }
        let mut front: Vec<Pred> = Vec::new();
        if let Some(parts) = best.key.strip_prefix(SENTENCE) {
            let parts: Vec<usize> = parts.split(',').filter_map(|x| x.parse().ok()).collect();
            let chars: Vec<char> = best.word.chars().collect();
            let part = |k: usize, key: String| Pred { word: chars[..k].iter().collect(), reading: best.reading[..k].to_vec(), start: n, key, weight: 0.0, from_next: false };
            let before = &parts[..parts.len().saturating_sub(1)];
            if before.len() > 1 {
                let names: Vec<String> = before.iter().map(usize::to_string).collect();
                front.push(part(before.iter().sum(), format!("{SENTENCE}{}", names.join(","))));
            }
            if let (Some(&first), Some(st)) = (before.first(), self.lm.clone()) {
                front.push(part(first, self.mobile_context(n, &st).0));
            }
        }
        let one = |p: &&Pred| p.start == n && p.reading.len() == 1;
        if !front.iter().any(|p| one(&p)) {
            // The character the best item begins with, when it can stand alone.
            let same = self.pred.iter().filter(one).find(|p| best.word.starts_with(&p.word));
            front.extend(same.or_else(|| self.pred.iter().find(one)).cloned());
        }
        for p in front.into_iter().rev() {
            // The one on the list knows whether it was chosen before.
            let p = match self.pred.iter().position(|o| o.word == p.word) {
                Some(i) => self.pred.remove(i),
                None => p,
            };
            self.pred.insert(1, p);
        }
    }

    /// docs/spec/mobile-scheme.md §3: the words over everything unfinished that a slip explains: a sound taken for its neighbour (ㄣ/ㄥ, ㄓ/ㄗ, ㄔ/ㄘ, ㄕ/ㄙ),
    /// two keys in the wrong order, or the key beside the right one. Never in front of the best of what was typed. When a word on the list is what was
    /// typed, only a sound that makes a likelier one counts, and that one comes after the first few.
    fn mobile_slips(&mut self) {
        let (n, units) = (self.syls.len(), self.mobile_units());
        if !(2..=SLIP_UNITS).contains(&units.len()) || self.cursor != n || !self.predict_on {
            return;
        }
        let Some(st) = self.lm.clone() else { return };
        let typed = self.mobile_scored(&st, n, n, &units, Mode::MX, 1).into_iter().find(|(_, p)| p.reading.len() == units.len()).map(|x| x.0);
        let mut spelled: Vec<Vec<Unit>> = Vec::new();
        let with = |i: usize, chars: Vec<char>| {
            let mut v = units.clone();
            v[i].chars = chars;
            v
        };
        for (i, u) in units.iter().enumerate() {
            spelled.extend(crate::fuzzy::confused_spellings(&u.chars).into_iter().map(|c| with(i, c)));
        }
        if typed.is_none() {
            // `ㄧ` `ㄊㄢ` was `ㄊㄧㄢ` with two keys the wrong way round.
            let column = |c: char| self.layout.key_of_symbol(c).and_then(|k| self.layout.symbol_of(k)).map_or(0, |x| x.0);
            for (i, w) in units.windows(2).enumerate() {
                if !w[0].done && w[0].tone.is_none() && w[1].chars.iter().all(|&c| w[0].chars.iter().all(|&d| column(c) != column(d))) {
                    let mut chars: Vec<char> = w[0].chars.iter().chain(&w[1].chars).copied().collect();
                    chars.sort_by_key(|&c| column(c));
                    let mut v = with(i + 1, chars);
                    v.remove(i);
                    spelled.push(v);
                }
            }
            for (i, u) in units.iter().enumerate() {
                spelled.extend(crate::fuzzy::neighbour_spellings(&u.chars, self.layout).into_iter().map(|c| with(i, c)));
            }
        }
        let least = typed.map_or(f64::MIN, |s| s + SLIP_MARGIN);
        let mut found: Vec<(f64, Pred)> = Vec::new();
        for v in spelled.iter().take(SLIP_LOOKUPS) {
            found.extend(self.mobile_scored(&st, n, n, v, Mode::MX, 1).into_iter().filter(|(s, p)| p.reading.len() == v.len() && p.reading.len() > 1 && *s >= least).map(|(s, mut p)| {
                // It stands for every unit typed, whatever its own number of syllables.
                p.key = format!("{SLIP}{},{}", units.len(), p.key);
                (s, p)
            }));
        }
        found.sort_by(|a, b| b.1.weight.total_cmp(&a.1.weight).then(b.0.total_cmp(&a.0)));
        // A sentence with a word in it makes sense as typed, too.
        let sentence = self.pred.first().and_then(|p| Some((p.key.strip_prefix(SENTENCE)?, p.reading.len()))).is_some_and(|(parts, n)| parts.split(',').count() < n);
        let (from, words) = if typed.is_none() && !sentence { (1, SLIP_WORDS) } else { (3, 1) };
        let from = from.min(self.pred.len());
        let mut at = from;
        for (_, p) in found {
            if at == from + words {
                break;
            }
            if self.pred.iter().all(|o| o.word != p.word) {
                self.pred.insert(at, p);
                at += 1;
            }
        }
    }

    /// An English word typed on the Chinese keyboard: near the front when the keys make no Chinese word.
    fn mobile_english(&mut self) {
        let units = self.mobile_units();
        let n = self.syls.len();
        // Every key is still an unfinished symbol: nothing of the word was chosen or finished in between.
        if self.mob_raw.len() < ENGLISH_MIN || self.cursor != n || self.mob_raw.len() != units.iter().map(|u| u.chars.len()).sum::<usize>() {
            return;
        }
        let Some(word) = crate::english_words::english_words().known(&self.mob_raw) else { return };
        let chinese = self.pred.iter().any(|p| p.start == n && p.reading.len() == units.len() && !p.key.starts_with('\u{1}'));
        self.mobile_literal(if chinese { ENGLISH_AT } else { 1 }, word, n, units.len());
    }

    /// The emoji of the first of the leading items that has one and covers everything since `base`.
    fn mobile_emoji(&mut self, base: usize) {
        let all = self.syls.len() + self.mobile_units().len() - base;
        let found = self.pred.iter().take(3).filter(|p| p.start == base && p.reading.len() == all).find_map(|p| emoji_of(&p.word));
        if let Some(e) = found {
            self.mobile_literal(EMOJI_AT, e.to_string(), base, all);
        }
    }

    fn mobile_literal(&mut self, at: usize, word: String, start: usize, covers: usize) {
        if self.pred.iter().all(|p| p.word != word) {
            let p = Pred { word, reading: vec![String::new(); covers], start, key: LITERAL.to_string(), weight: 0.0, from_next: false };
            self.pred.insert(at.min(self.pred.len()), p);
            self.pred.truncate(LIST_MAX);
        }
    }

    /// How many units or syllables item `p` stands for.
    fn mobile_covers(p: &Pred) -> usize {
        p.key.strip_prefix(SLIP).and_then(|k| k.split_once(',')).and_then(|(n, _)| n.parse().ok()).unwrap_or(p.reading.len())
    }

    /// The composition with the highlighted item in its place (§4): the text, and the item's part of it in UTF-16 units. `None`: nothing is highlighted.
    pub(super) fn mobile_preview(&self) -> Option<(String, u32, u32)> {
        if !self.mobile_on() {
            return None;
        }
        let p = self.pred.get(self.pred_sel?)?;
        let n = self.syls.len();
        let head = self.span_text(0, p.start.min(n));
        let end = p.start + Self::mobile_covers(p);
        let rest = if end < n { self.span_text(end, n) + &self.pending() } else { self.mobile_pending_from(end - n) };
        let len = |s: &str| s.encode_utf16().count() as u32;
        Some((format!("{head}{}{rest}", p.word), len(&head), len(&p.word)))
    }

    /// Puts item `i` into the composition; with `send`, the whole composition then goes to the app.
    pub(super) fn mobile_choose(&mut self, i: usize, send: bool) -> Result<Output, EngineError> {
        self.mob_expanded = false;
        self.mob_marked = None;
        self.mob_raw.clear();
        let soft = send && self.pred_sel.is_none() && i == 0 && self.mobile_unfinished();
        let (start, typed) = self.mobile_typed();
        let mut p = self.pred.remove(i);
        if i > 0 {
            let plain = p.start == start && !p.key.starts_with('\u{1}');
            self.recent_add(typed, p.word.clone(), if plain { p.reading.clone() } else { Vec::new() });
        }
        let mut commit = String::new();
        if p.key == LITERAL {
            return self.mobile_put(p, send);
        }
        let covers = Self::mobile_covers(&p);
        if let Some(key) = p.key.strip_prefix(SLIP).and_then(|k| k.split_once(',')).map(|(_, k)| k.to_string()) {
            p.key = key;
        }
        if p.start + covers < self.syls.len() {
            return self.mobile_lock(p);
        }
        // The item reaches the end of the text, wherever the cursor was moved to.
        self.cursor = self.syls.len();
        // A prefix covers the first units only: the rest stays unfinished and is looked up again.
        let units: Vec<[Option<char>; 3]> = self.pend_prev.iter().chain([&self.pend]).filter(|u| u.iter().any(Option::is_some)).copied().collect();
        let rest = if p.start == self.syls.len() && covers < units.len() { units[covers..].to_vec() } else { Vec::new() };
        let tones: Vec<Option<char>> = self.mob_tones.iter().skip(covers).copied().collect();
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
        self.mob_from = self.syls.len();
        if let Some((last, before)) = rest.split_last() {
            self.pend_prev = before.to_vec();
            self.pend = *last;
            self.mob_tones = tones;
            self.mobile_trim_tones();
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

    /// An English word or an emoji in place of everything from its start on.
    fn mobile_put(&mut self, p: Pred, send: bool) -> Result<Output, EngineError> {
        self.clear_pred();
        self.clear_pend();
        for i in (p.start..self.syls.len()).rev() {
            self.remove_syllable(i)?;
        }
        self.cursor = self.syls.len();
        if send {
            let mut commit = if self.syls.is_empty() { String::new() } else { self.take_commit() };
            self.clear_all();
            commit.push_str(&p.word);
            return Ok(self.view(true, commit));
        }
        let o = self.insert_token(format!("{PUNCT_PREFIX}{}", p.word), Some(p.word), None)?;
        self.mob_from = self.syls.len();
        self.pred_dirty = true;
        Ok(o)
    }

    /// §4, a part of the finished syllables: its words stay as chosen, and the list goes on with what is behind them.
    fn mobile_lock(&mut self, p: Pred) -> Result<Output, EngineError> {
        let end = p.start + p.reading.len();
        let chars: Vec<char> = p.word.chars().collect();
        // A part of the sentence as it is shown is a choice of nothing new. Any other word is learned as a pick from the row is.
        let teach = self.learning && !p.key.starts_with('\u{1}') && self.span_text(p.start, end) != p.word;
        let parts: Vec<usize> = match p.key.strip_prefix(SENTENCE) {
            Some(parts) => parts.split(',').filter_map(|x| x.parse().ok()).collect(),
            None => vec![p.reading.len()],
        };
        self.clear_pred();
        self.fixed.retain(|f| !(f.start < end && p.start < f.end));
        let (mut at, mut c) = (p.start, 0);
        for k in parts {
            // One character is one syllable, except in a word that is the whole item.
            let word: String = if k == p.reading.len() { p.word.clone() } else { chars[c..c + k].iter().collect() };
            let pre = teach.then(String::new);
            let key = teach.then(|| p.key.clone());
            self.fixed.push(Fixed { start: at, end: at + k, word, pre, key, pick_keys: Vec::new(), zh: None, frozen: false, split_off: false, displaced_new: Vec::new(), mixed: MixedMark::default(), own: None, whole: None, from_half_punct: false });
            (at, c) = (at + k, c + k);
        }
        self.syls.splice(p.start..end, p.reading);
        self.fixed.sort_by_key(|f| f.start);
        self.mob_from = end;
        self.pred_dirty = true;
        self.refresh()?;
        Ok(self.view(true, String::new()))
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
        let marked = self.mob_marked.take();
        if self.composition_empty() {
            return self.mobile_idle(k);
        }
        self.catch_up_pred();
        if let Some(o) = marked.map(|m| self.mobile_unmark(k, m)).transpose()?.flatten() {
            return Ok(o);
        }
        if let Some(sel) = self.pred_sel {
            if let Some(o) = self.mobile_selecting(k, sel)? {
                return Ok(o);
            }
            // §4: a symbol goes on after what is highlighted, as `Enter` and then the symbol.
            if k.kind == KeyKind::Char && k.modifiers == 0 && self.layout.symbol_of(k.ch).is_some() {
                let mut commit = self.mobile_choose(sel, false)?.commit;
                let mut o = if self.composition_empty() { self.mobile_idle(k)? } else { self.mobile_composing(k)? };
                commit.push_str(&o.commit);
                o.commit = commit;
                return Ok(o);
            }
            self.pred_sel = None; // the key goes on as it would in S1
            self.mob_expanded = false;
        }
        self.mobile_composing(k)
    }

    /// §4, the key right after a Space that marked the first tone: Backspace takes only that tone back, and a tone key puts its own in the place of it.
    /// `None`: any other key, or the syllable is no longer the one at the cursor.
    fn mobile_unmark(&mut self, k: Key, m: Marked) -> Result<Option<Output>, EngineError> {
        let tone = if k.kind == KeyKind::Char { self.layout.tone_of(k.ch) } else { None };
        let at = self.cursor.wrapping_sub(1);
        if k.modifiers != 0
            || (tone.is_none() && k.kind != KeyKind::Backspace)
            || self.pred_sel.is_some()
            || self.mobile_unfinished()
            || self.syls.get(at) != Some(&m.syllable)
        {
            return Ok(None);
        }
        self.cursor = at;
        self.remove_syllable(at)?;
        self.fixed = m.fixed;
        self.refresh()?;
        self.pend = m.pend;
        self.mob_raw.pop();
        self.pred_dirty = true;
        match tone {
            Some(t) => self.mobile_tone(t),
            None => self.handled(),
        }
        .map(Some)
    }

    fn mobile_idle(&mut self, k: Key) -> Result<Output, EngineError> {
        self.clear_pred();
        self.mob_expanded = false;
        if k.kind == KeyKind::Char && k.modifiers == 0 {
            if let Some((col, sym)) = self.layout.symbol_of(k.ch) {
                self.mobile_warm();
                (self.mob_from, self.mob_raw) = (0, k.ch.to_string());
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

    /// Whether a choice by Space, a digit or the mouse goes to the app: not with the Space setting that keeps it in (§4).
    pub(super) fn mobile_sends(&self) -> bool {
        self.space_behavior != 2
    }

    /// S2 and S3. `None`: the key leaves the selection and is handled as in S1.
    fn mobile_selecting(&mut self, k: Key, sel: usize) -> Result<Option<Output>, EngineError> {
        let (len, shift) = (self.pred.len(), k.modifiers & MOD_SHIFT != 0);
        let row = phone_row(len, sel, self.mob_expanded, self.mob_scroll);
        match k.kind {
            KeyKind::Char | KeyKind::Keypad if !shift && ('1'..='9').contains(&k.ch) => {
                let i = row + (k.ch as usize - '1' as usize);
                return if i < len { self.mobile_choose(i, self.mobile_sends()).map(Some) } else { self.mobile_noop().map(Some) };
            }
            KeyKind::Enter => return self.mobile_choose(sel, false).map(Some),
            KeyKind::Space => return self.mobile_composing(k).map(Some),
            _ if self.mobile_punct(k).is_some() && !(k.modifiers == 0 && k.ch == self.mobile_first_tone_key() && self.mobile_unfinished()) => return self.mobile_composing(k).map(Some),
            _ => {}
        }
        let Some((to, expanded)) = phone_step(k, sel, len, self.mob_expanded, self.cand_vertical, self.mobile_tone_open()) else { return Ok(None) };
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
            if self.mobile_space_marks() {
                let (pend, fixed) = (self.pend, self.fixed.clone());
                let o = self.mobile_tone(0)?;
                if !self.mobile_unfinished() {
                    self.mob_marked = self.cursor.checked_sub(1).map(|i| Marked { pend, syllable: self.syls[i].clone(), fixed });
                }
                return Ok(o);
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
                    // A mark ends everything: after a choice over the front, what is behind it goes as its own first item.
                    while mark.is_some() && !self.composition_empty() {
                        self.recompute_pred();
                        let more = match self.mobile_confirm()? {
                            Some(c) => c,
                            None => self.take_commit(),
                        };
                        commit.push_str(&more);
                    }
                    commit.extend(mark);
                    Ok(self.view(true, commit))
                }
                None => self.mobile_noop(),
            };
        }
        match k.kind {
            // Nothing to choose: the item goes, and the Tab is the app's, as after an English word.
            KeyKind::Tab if plain && self.pred.len() == 1 && self.pred[0].start + Self::mobile_covers(&self.pred[0]) == n + self.mobile_units().len() => {
                let commit = self.mobile_choose(0, true)?.commit;
                Ok(self.view(false, commit))
            }
            // With the cursor inside the text the arrow moves it. Where Space marks the tone it does not take item 0, so the selection starts there.
            KeyKind::Tab | KeyKind::Right if plain && self.pred.len() > 1 && (k.kind == KeyKind::Tab || unfinished || self.cursor == n) => {
                self.pred_sel = Some(usize::from(!self.mobile_space_marks()));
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
                self.mobile_trim_tones();
                self.mob_raw.pop();
                self.pred_dirty = true;
                self.handled()
            }
            KeyKind::Backspace if unfinished => {
                self.mob_raw.pop();
                if let Some(c) = self.pend.iter().rposition(Option::is_some) {
                    self.pend[c] = None;
                }
                if self.pend.iter().all(Option::is_none) {
                    self.pend = self.pend_prev.pop().unwrap_or_default();
                    self.mob_tones.truncate(self.pend_prev.len() + 1);
                    self.mobile_trim_tones();
                }
                self.pred_dirty = true;
                self.handled()
            }
            KeyKind::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.mob_from = self.mob_from.min(self.cursor);
                self.remove_syllable(self.cursor)?;
                self.pred_dirty = true;
                self.handled()
            }
            KeyKind::Delete if !unfinished && self.cursor < n => {
                self.mob_from = self.mob_from.min(self.cursor);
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
                // Going back into what was chosen opens it again.
                self.mob_from = self.mob_from.min(self.cursor);
                self.pred_dirty = true;
                self.handled()
            }
            _ => self.mobile_noop(),
        }
    }

    /// docs/spec/prediction.md §6's unit rule: a symbol that does not go forward in its unit opens the next one, and so does one no syllable goes on with.
    fn mobile_symbol(&mut self, ch: char, col: usize, sym: char) -> Result<Output, EngineError> {
        let closed = self.mob_tones.get(self.pend_prev.len()).is_some_and(Option::is_some);
        if closed && !self.abbr_composer() {
            return self.mobile_noop();
        }
        if closed || (self.abbr_composer() && (self.pend[col..].iter().any(Option::is_some) || self.mobile_past_syllable(sym))) {
            let units = self.pend_prev.len() + 1;
            if units >= ABBR_MAX_UNITS || self.syls.len() + units >= self.unit_cap() {
                return self.mobile_noop();
            }
            self.pend_prev.push(std::mem::take(&mut self.pend));
        }
        if !self.mobile_unfinished() {
            self.mob_raw.clear();
        }
        self.mob_raw.push(ch);
        self.start_syllable(ch, col, sym);
        self.handled()
    }

    /// No syllable begins with the unit's symbols and `sym`: `ㄓ` `ㄧ` are two syllables, as in 只有.
    fn mobile_past_syllable(&self, sym: char) -> bool {
        let mut chars: Vec<char> = self.pend.iter().flatten().copied().collect();
        if chars.is_empty() {
            return false;
        }
        chars.push(sym);
        self.lm.as_ref().is_some_and(|st| !st.capped.predict_index(&st.lm).begins_syllable(&chars))
    }

    /// A tone key on unfinished symbols: it ends the only unit when that is a syllable, else the last unit keeps the tone (`ㄇˊ`).
    fn mobile_tone(&mut self, t: usize) -> Result<Output, EngineError> {
        let at = self.pend_prev.len();
        if self.mob_tones.get(at).copied().flatten().is_none() {
            self.mob_raw.push(' '); // no English word has one, and Backspace takes one away with the tone
        }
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
        self.mobile_pending_from(0)
    }

    fn mobile_pending_from(&self, unit: usize) -> String {
        let mut s = String::new();
        for (i, u) in self.pend_prev.iter().chain([&self.pend]).enumerate().skip(unit) {
            s.extend(u.iter().flatten());
            s.extend(self.mob_tones.get(i).copied().flatten());
        }
        s
    }

    /// The part of the row an output carries: (first item, items, columns).
    pub(super) fn mobile_window(&self) -> (usize, usize, u32) {
        phone_window(self.pred.len(), self.pred_sel, self.mob_expanded, self.mob_scroll)
    }

    fn mobile_units(&self) -> Vec<Unit> {
        self.pend_prev
            .iter()
            .chain([&self.pend])
            .enumerate()
            .filter(|(_, u)| u.iter().any(Option::is_some))
            .map(|(i, u)| self.mobile_unit(u.iter().flatten().copied().collect(), self.mob_tones.get(i).copied().flatten()))
            .collect()
    }

    /// A tone ends a syllable: symbols that are one with it are that syllable and not the beginning of a longer one (`ㄉㄧˇ` is not `ㄉㄧㄢˇ`). One symbol
    /// stays a beginning, as `ㄇˊ` is one of `ㄇㄧㄥˊ`.
    fn mobile_unit(&self, chars: Vec<char>, tone: Option<char>) -> Unit {
        if tone.is_some() && chars.len() > 1 {
            let mark = tone.filter(|&t| t != FIRST_TONE); // the first tone has none in a reading
            if self.mobile_syllable(&chars.iter().copied().chain(mark).collect()) {
                return Unit { chars, done: true, tone: mark };
            }
        }
        Unit { chars, done: false, tone }
    }

    /// The context in front of syllable `s`: the learner's key and the model's history word.
    fn mobile_context(&self, s: usize, st: &LmState) -> (String, String) {
        let disp: Vec<char> = self.display.chars().collect();
        let end = (0..s).map(|j| self.token_width(j)).sum::<usize>().min(disp.len());
        let key = context_key(&format!("{}{}", self.left, disp[..end].iter().collect::<String>()));
        let v = history(if key == crate::learn::SENTINEL { "" } else { &key }, &st.lm).to_string();
        (key, v)
    }

    /// The words over the finished syllables `s..to` and `units`, each unit matched on its own: what was chosen before first, then the likeliest.
    fn mobile_query(&self, st: &LmState, s: usize, to: usize, units: &[Unit], mode: Mode, limit: usize) -> Vec<Pred> {
        self.mobile_scored(st, s, to, units, mode, limit).into_iter().map(|x| x.1).collect()
    }

    /// `mobile_query` with the scores.
    fn mobile_scored(&self, st: &LmState, s: usize, to: usize, units: &[Unit], mode: Mode, limit: usize) -> Vec<(f64, Pred)> {
        if (s..to).any(|i| self.is_punct(i)) {
            return Vec::new();
        }
        let mut all: Vec<Unit> = self.syls[s..to].iter().filter_map(|y| unit_of_syllable(y)).collect();
        if all.len() != to - s {
            return Vec::new();
        }
        all.extend_from_slice(units);
        let (key, v) = self.mobile_context(s, st);
        let today = self.today();
        let mut out: Vec<(f64, Pred)> = predict_capped(st.capped.predict_index(&st.lm), &st.lm, st.lm.scoring(self.profile), &v, &all, mode, limit, None)
            .into_iter()
            .map(|(word, score, _, reading)| {
                let weight = self.learned_weight(&key, None, &reading, &word, today);
                (score, Pred { word, reading, start: s, key: key.clone(), weight, from_next: false })
            })
            .collect();
        out.sort_by(|a, b| b.1.weight.total_cmp(&a.1.weight));
        out
    }

    fn mobile_push(&mut self, items: impl IntoIterator<Item = Pred>) {
        self.mobile_push_to(LIST_MAX, items);
    }

    fn mobile_push_to(&mut self, most: usize, items: impl IntoIterator<Item = Pred>) {
        for p in items {
            if self.pred.len() < most && self.pred.iter().all(|o| o.word != p.word) {
                self.pred.push(p);
            }
        }
    }

    /// docs/spec/mobile-scheme.md §3: with one character typed since syllable `s`, the characters it can be come first, and the words that go on
    /// past what is typed follow them, chosen before or not.
    fn mobile_characters_first(&mut self, st: &LmState, s: usize, units: &[Unit]) {
        let typed = self.syls.len() + units.len();
        let more = self.mobile_query(st, s, self.syls.len(), units, Mode::MX, PREDICT_MAX);
        self.mobile_push(more);
        self.pred.sort_by_key(|p| p.start + p.reading.len() > typed);
    }

    /// docs/spec/mobile-scheme.md §3: the words over every unit (the row as computed, or the toned lookup), words that start in the finished
    /// syllables, sentences, then words over the first units only.
    /// Returns the place of the text `mobile_apart` found, if any.
    fn mobile_unfinished_row(&mut self) -> Option<usize> {
        let n = self.syls.len();
        let Some(st) = self.lm.clone().filter(|_| self.predict_on && self.cursor == n) else { return None };
        let units = self.mobile_units();
        let toned = units.iter().any(|u| u.done || u.tone.is_some());
        if toned {
            self.pred = self.mobile_query(&st, n, n, &units, Mode::MX, PREDICT_MAX);
        }
        if toned || units.len() > 1 {
            for s in (n.saturating_sub(MIXED_BACK)..n).rev() {
                let items = self.mobile_query(&st, s, n, &units, Mode::MX, 3);
                self.mobile_push(items);
            }
        }
        if units.len() < 2 {
            self.mobile_characters_first(&st, n, &units);
            return None;
        }
        let (key, v) = self.mobile_context(n, &st);
        let mut spans = std::mem::take(&mut self.mob_spans);
        let (idx, cfg, before) = (st.capped.predict_index(&st.lm), st.lm.scoring(self.profile), st.lm.word_id(&v));
        let found = abbr_lattice::search(idx, &st.lm, cfg, before, &units, &mut spans, if self.mobile_model().is_some() { RANK_MAX } else { SENTENCES });
        self.mob_spans = spans;
        let item = |s: abbr_lattice::Sentence, key: &str| Pred { word: s.word, reading: s.reading, start: n, key: key.to_string(), weight: 0.0, from_next: false };
        let sentence = |s: abbr_lattice::Sentence| {
            let parts: Vec<String> = s.parts.iter().map(usize::to_string).collect();
            item(s, &format!("{SENTENCE}{}", parts.join(",")))
        };
        let whole = self.mobile_whole(idx, &units);
        let mut split = None;
        if let Some((score, _)) = found.top.as_ref().filter(|_| whole) {
            let mut alt = std::mem::take(&mut self.mob_alt);
            let better = self.mobile_apart(idx, &units, *score, |u| abbr_lattice::search(idx, &st.lm, cfg, before, u, &mut alt, 1).top);
            self.mob_alt = alt;
            if let Some(s) = better {
                let at = self.pred.iter().take_while(|p| p.weight > 0.0).count();
                self.pred.retain(|p| p.word != s.word || p.weight > 0.0);
                if self.pred.iter().all(|p| p.word != s.word) {
                    self.pred.insert(at, if s.parts.len() > 1 { sentence(s) } else { item(s, &key) });
                    split = Some(at);
                }
            }
        }
        // A word that goes on past what was typed waits behind the likeliest text when that one does not.
        let full = typed_full(&units);
        let short = |reading: &[String]| short_cost(idx, &units, reading, full, true);
        let at = self.pred.iter().take_while(|p| p.weight > 0.0).count();
        if self.pred.get(at).is_some_and(|p| p.start == n && short(&p.reading) > 0.0) {
            if let Some((_, s)) = found.top.filter(|(_, s)| short(&s.reading) == 0.0) {
                let p = match self.pred.iter().position(|p| p.word == s.word) {
                    Some(i) => self.pred.remove(i),
                    None => if s.parts.len() > 1 { sentence(s) } else { item(s, &key) },
                };
                self.pred.insert(at.min(self.pred.len()), p);
            }
        }
        self.mobile_push(found.sentences.into_iter().map(sentence));
        self.mobile_push(found.prefixes.into_iter().map(|s| item(s, &key)));
        // The first character alone, chosen before or not: the prefixes of a long line may have none.
        let singles = self.mobile_query(&st, n, n, &units[..1], Mode::MX, 4);
        self.mobile_push(singles);
        split
    }

    /// docs/spec/mobile-scheme.md §5: symbols that are one syllable can be two (`ㄧㄢ` is also `ㄧ` `ㄢ`, as in 可以安裝). From the first unit on, each is taken
    /// apart where both halves are syllables, and stays so when the likeliest text becomes likelier than `score`.
    fn mobile_apart(&self, idx: &Index, units: &[Unit], mut score: f64, mut top: impl FnMut(&[Unit]) -> Option<(f64, abbr_lattice::Sentence)>) -> Option<abbr_lattice::Sentence> {
        let (mut cut, mut at, mut best) = (units.to_vec(), 0, None);
        for u in units {
            for k in 1..u.chars.len() {
                let (a, b) = u.chars.split_at(k);
                if !toneless(idx, a) || !toneless(idx, b) {
                    continue;
                }
                let tone = if u.done { u.tone.or(Some(FIRST_TONE)) } else { None };
                let mut other = cut.clone();
                other.splice(at..=at, [Unit { chars: a.to_vec(), done: false, tone: None }, self.mobile_unit(b.to_vec(), tone)]);
                if let Some((s, text)) = top(&other).filter(|(s, _)| *s > score + APART_MARGIN) {
                    (cut, score, best) = (other, s, Some(text));
                    at += 1;
                    break;
                }
            }
            at += 1;
        }
        best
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
        let Some(st) = self.lm.as_ref() else { return };
        let (idx, full) = (st.capped.predict_index(&st.lm), typed_full(&units));
        let ll: Vec<f64> = at.iter().map(|&i| known[&self.pred[i].word] - short_cost(idx, &units, &self.pred[i].reading, full, true)).collect();
        let mut order: Vec<usize> = (0..at.len()).collect();
        order.sort_by(|&a, &b| ll[b].total_cmp(&ll[a]));
        let mut from: Vec<usize> = (0..self.pred.len()).collect();
        at.iter().zip(&order).for_each(|(&i, &j)| from[i] = at[j]);
        let mut items: Vec<Option<Pred>> = std::mem::take(&mut self.pred).into_iter().map(Some).collect();
        self.pred = from.into_iter().filter_map(|i| items[i].take()).collect();
    }

    /// S3 lists up to `EXTEND_MAX` items: more words over the units, or the other words read as the last one is; then every character the first syllable
    /// can be, so that a rare one is found.
    fn mobile_extend(&mut self) {
        let Some(st) = self.lm.clone() else { return };
        let (n, base) = (self.syls.len(), self.mobile_base());
        let units = self.mobile_units();
        if units.is_empty() {
            let s = n.saturating_sub(self.path.last().map_or(1, |p| p.syllables));
            let words = self.mobile_query(&st, s, n, &[], Mode::MX, LIST_MAX);
            let first = self.mobile_query(&st, base, base + 1, &[], Mode::MX, EXTEND_MAX);
            // What the prediction index leaves out.
            let (key, _) = self.mobile_context(base, &st);
            let syl = &self.syls[base..=base];
            let rare: Vec<Pred> = self.lex.entries(syl).into_iter()
                .map(|(w, _)| Pred { word: w.to_string(), reading: syl.to_vec(), start: base, key: key.clone(), weight: 0.0, from_next: false })
                .filter(|p| p.word.chars().all(is_han))
                .collect();
            for items in [words, first, rare] {
                self.mobile_push_to(EXTEND_MAX, items);
            }
        } else {
            let words = self.mobile_query(&st, n, n, &units, Mode::MX, if units.len() == 1 { EXTEND_MAX } else { LIST_MAX });
            let first = self.mobile_query(&st, n, n, &units[..1], Mode::MX, EXTEND_MAX);
            for items in [words, first] {
                self.mobile_push_to(EXTEND_MAX, items);
            }
        }
    }

    /// The wheel and the page buttons (`phone_page`).
    pub(super) fn mobile_page(&mut self, delta: i32) -> Output {
        let Some(to) = phone_page(self.pred_sel, self.pred.len(), self.mob_expanded, self.cand_vertical || self.mobile_tone_open(), delta, self.mob_scroll) else {
            return self.view(false, String::new());
        };
        self.pred_sel = to;
        self.view(true, String::new())
    }

    /// Whether the row rolls under the highlight, one item at a time (§4), and its outputs count the whole list before anything is highlighted. Off, it
    /// turns by pages of nine. For a shell whose window shows it.
    pub fn set_mobile_scroll(&mut self, on: bool) -> Result<Output, EngineError> {
        self.setting_changed();
        self.mob_scroll = on;
        self.handled()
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
