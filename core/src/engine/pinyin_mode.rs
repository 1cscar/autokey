//! Toneless continuous Hanyu Pinyin input (`Layout::Pinyin = 3`, docs/spec/pinyin.md).
//!
//! Adapted from `alstonhsiao/BopoMola-pinyin` by Alston Hsiao (Apache-2.0), integrated into
//! BopoMola's `Layout` system with asynchronous TinyLM reranking (`rerank_take` / `rerank_apply`)
//! and `dispatch_flypy`-parity Mac / Windows MS punctuation rules.
use super::mobile_scheme::{emoji_of, phone_page, phone_row, phone_step, phone_window, EMOJI_AT, ENGLISH_AT, ENGLISH_MIN, EXTEND_MAX};
use super::{
    colloquial, last_chars, ms_ctrl_punct_of, option_char, Engine, EngineError, JobWord, Key, KeyKind, Layout, MobileState, Output, PathWord, PatternWord, PunctPopup,
    RerankJob, ResetMode, Stretch, MOD_CAPSLOCK, MOD_COMMAND, MOD_CONTROL, MOD_OPTION, MOD_SHIFT, PAGE_SIZE, SENTINEL, TOPK,
};
use crate::learn::{context_key, record_key};
use crate::lm::{PatternDecodeCache, SinitLayer};
use crate::pattern::{PatternIndex, UnitKey, MAX_PATTERN_LEN};
use crate::pinyin::decode::{normalize, piece_byte_spans, Frontend, PrefixWordReading};
use std::borrow::Cow;
use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

/// Whole-line sentences listed at most, before the prefix words.
pub const PINYIN_SENTENCES: usize = 4;
/// Lexicon words for the start of the letters listed at most (after the sentences).
pub const PINYIN_WORDS: usize = 45;
/// N-best paths decoded per segmentation (`Frontend::k`).
pub const PINYIN_K: usize = 16;
/// Letters (with `'`) the composition holds at most; a letter past it is eaten.
pub const PINYIN_MAX_LETTERS: usize = 48;

/// Decoding metadata kept on a whole-line sentence candidate so picking sentence 2..=4 (or a
/// reranked sentence promoted from the `<= TOPK` pool) can diff its words against sentence 1
/// using the exact winning toned Bopomofo lexicon readings. Holds input text: no `Debug`.
#[derive(Clone)]
pub(super) struct SentenceData {
    pub(super) words: Vec<PatternWord>,
    pub(super) byte_spans: Vec<(usize, usize)>,
}

impl SentenceData {
    /// Expands `words` into `(b_start, b_end, word, reading, prefix_text)`.
    fn spans(&self) -> Vec<(usize, usize, &str, &[String], String)> {
        let mut out = Vec::with_capacity(self.words.len());
        let mut u = 0usize;
        let mut prefix = String::new();
        for pw in &self.words {
            if pw.syllables == 0 || u + pw.syllables > self.byte_spans.len() {
                break;
            }
            let b_start = self.byte_spans[u].0;
            let b_end = self.byte_spans[u + pw.syllables - 1].1;
            out.push((b_start, b_end, pw.word.as_str(), pw.reading.as_slice(), prefix.clone()));
            prefix.push_str(&pw.word);
            u += pw.syllables;
        }
        out
    }

    /// `(byte_end, word, reading)` of the sentence's first word, if any.
    fn first_word(&self) -> Option<(usize, &str, &[String])> {
        let pw = self.words.first()?;
        if pw.syllables == 0 || pw.syllables > self.byte_spans.len() {
            return None;
        }
        Some((self.byte_spans[pw.syllables - 1].1, pw.word.as_str(), pw.reading.as_slice()))
    }

    fn last_word_bytes(&self) -> Option<(usize, usize)> {
        let last = self.words.last()?.syllables;
        if last == 0 {
            return None;
        }
        let end: usize = self.words.iter().map(|word| word.syllables).sum();
        Some((self.byte_spans.get(end - last)?.0, self.byte_spans.get(end - 1)?.1))
    }
}

/// What picking a candidate does. Holds input text: no `Debug`.
#[derive(Clone)]
enum Cover {
    /// A whole-line sentence: replaces all the letters.
    Sentence(SentenceData),
    /// A word for the start of the letters: covers their first `letters` bytes, with its toned lexicon reading. Without a reading it is nothing to
    /// learn: the front of the first sentence, an English word, an emoji (docs/spec/mobile-scheme.md §10).
    Word { letters: usize, reading: Vec<String> },
}

/// One candidate. Holds input text: no `Debug`.
#[derive(Clone)]
struct Cand {
    text: String,
    cover: Cover,
}

/// Pending learning actions collected from one non-first pick in the current composition. Holds input text: no `Debug`.
struct PendingStep {
    /// Character length of `PinyinState::picked` right after this pick (`usize::MAX` for a final sentence pick).
    picked_end: usize,
    /// `(context_key, toned_reading, word)` to teach at commit.
    teaches: Vec<(String, Vec<String>, String)>,
    /// `(context_key, toned_reading, word)` to halve at commit (displaced words).
    halves: Vec<(String, Vec<String>, String)>,
}

/// Self-invalidating key for `PinyinState::prefix_cache` (captures every `Engine` field that `pattern_words_with_readings` reads).
#[derive(PartialEq, Eq)]
struct PrefixCacheTag {
    capped_ptr: usize,
    left: String,
    today: i64,
    eps_global_bits: u64,
    learning_read: bool,
    learner_empty: bool,
}

/// The pinyin composition (`Layout::Pinyin`). Holds input text: no `Debug`.
#[derive(Default)]
pub(super) struct PinyinState {
    /// Text picked so far (prefix words), not yet committed.
    picked: String,
    /// Byte offsets of picked words, including one shortened by Backspace.
    picked_word_starts: Vec<usize>,
    /// Pinyin not yet converted: only a-z and `'`.
    letters: String,
    /// Up to `TOPK` (8) distinct non-empty whole-line sentences from the latest n-gram decode,
    /// retained so async `apply_rerank` can promote any index `< TOPK` while preserving its `SentenceData`.
    pub(super) rerank_pool: Vec<(String, SentenceData)>,
    /// Raw prefix words from the latest decode, retained so `apply_rerank` can rebuild deduped `cands`.
    prefix_words: Vec<PrefixWordReading>,
    /// Derived candidate list for `letters`: up to `PINYIN_SENTENCES` sentences from `rerank_pool`, then deduped `prefix_words`.
    cands: Vec<Cand>,
    /// Highlighted candidate in `cands` (0 when empty).
    pub(super) sel: usize,
    /// Key scheme 3 at the last decode: the list is in the order of docs/spec/mobile-scheme.md §10.
    phone: bool,
    /// The last choice for these letters, with its reading when it is a word over their start (docs/spec/mobile-scheme.md §6).
    recent: Option<(String, Vec<String>)>,
    /// Key scheme 3 (docs/spec/mobile-scheme.md §10): `sel` is highlighted (S2, S3), and the list is expanded (S3).
    pub(super) entered: bool,
    pub(super) expanded: bool,
    /// Latched candidate orientation when `cands` opened (empty -> non-empty); kept until `cands` closes.
    cand_vertical: bool,
    /// Latched key scheme (`key_scheme == 1`) when `cands` opened; kept through the window-closing key.
    cand_ms: bool,
    /// Full left context for learning keys captured when the composition began (`Engine::left`), so picking a prefix word
    /// can build `base + picked` without TinyLM's `left_len` truncation affecting learning keys.
    base: String,
    /// Extended left context for TinyLM rerank jobs captured when the composition began (`Engine::left_full`, or `Engine::left` if empty).
    base_full: String,
    /// Pending learning steps from non-first picks in this composition; committed on commit, dropped on Esc, reset,
    /// `set_learning(false)`, `learning_clear()`, or Backspace deleting into the picked word.
    pending: Vec<PendingStep>,
    /// The front end and the pattern index it was built for; rebuilt when the engine's index changes.
    front: Option<(Arc<PatternIndex>, Frontend)>,
    /// Composition-scoped span & prefix-DP cache for `decode_segment_pattern_cached`.
    decode_cache: PatternDecodeCache,
    /// Cached `prefix_words` for the first `<= MAX_PATTERN_LEN` units & byte spans of `ranked[0]`, tagged with active context/settings.
    prefix_cache: Option<(PrefixCacheTag, Vec<UnitKey>, Vec<(usize, usize)>, Vec<PrefixWordReading>)>,
}

impl PinyinState {
    pub(super) fn is_empty(&self) -> bool {
        self.picked.is_empty() && self.letters.is_empty()
    }

    pub(super) fn has_cands(&self) -> bool {
        !self.cands.is_empty()
    }

    pub(super) fn clear_pending(&mut self) {
        self.pending.clear();
    }

    pub(super) fn clear_cache(&mut self) {
        self.decode_cache.clear();
        self.prefix_cache = None;
    }

    /// Release decode/prefix caches (freeing backing allocations) and optionally drop the
    /// lazily-built `Frontend` when another layout is active (`SEC-3A-03`).
    pub(super) fn trim_caches(&mut self, drop_front: bool) {
        self.decode_cache = PatternDecodeCache::default();
        self.prefix_cache = None;
        if drop_front {
            self.front = None;
        }
    }

    /// Rebuilds the displayed candidate list (`<= PINYIN_SENTENCES` sentences from `rerank_pool`,
    /// followed by non-duplicate prefix words from `prefix_words`).
    pub(super) fn rebuild_cands(&mut self) {
        if self.phone {
            return self.phone_cands();
        }
        self.cands.clear();
        let mut taken: HashSet<String> = HashSet::new();
        for (text, data) in self.rerank_pool.iter().take(PINYIN_SENTENCES) {
            if !text.is_empty() && taken.insert(text.clone()) {
                self.cands.push(Cand {
                    text: text.clone(),
                    cover: Cover::Sentence(data.clone()),
                });
            }
        }
        for w in &self.prefix_words {
            if taken.insert(w.word.clone()) {
                self.cands.push(Cand {
                    text: w.word.clone(),
                    cover: Cover::Word { letters: w.letters, reading: w.reading.clone() },
                });
            }
        }
        if self.sel >= self.cands.len() {
            self.sel = 0;
        }
    }

    /// `rebuild_cands` under key scheme 3 (docs/spec/mobile-scheme.md §10): the first sentence, then of three syllables or more its own front parts and
    /// one character, so that the first places are not all as long as the line; then the rest.
    fn phone_cands(&mut self) {
        let mut out: Vec<Cand> = Vec::new();
        let mut taken: HashSet<String> = HashSet::new();
        let mut push = |out: &mut Vec<Cand>, c: Cand| {
            if !c.text.is_empty() && taken.insert(c.text.clone()) {
                out.push(c);
            }
        };
        let sentence = |(text, data): &(String, SentenceData)| Cand { text: text.clone(), cover: Cover::Sentence(data.clone()) };
        let word = |w: &PrefixWordReading| Cand { text: w.word.clone(), cover: Cover::Word { letters: w.letters, reading: w.reading.clone() } };
        let best = self.rerank_pool.first();
        out.reserve(PINYIN_SENTENCES + self.prefix_words.len());
        if let Some(b) = best {
            push(&mut out, sentence(b));
        }
        let singles = || self.prefix_words.iter().filter(|w| w.reading.len() == 1);
        match best.map_or(0, |b| b.1.words.iter().map(|w| w.syllables).sum::<usize>()) {
            0 | 1 => {}
            2 => {
                self.rerank_pool.iter().filter(|b| b.1.words.len() == 1).take(PINYIN_SENTENCES).for_each(|b| push(&mut out, sentence(b)));
                self.prefix_words.iter().filter(|w| w.reading.len() == 2).take(3).for_each(|w| push(&mut out, word(w)));
                singles().take(2).for_each(|w| push(&mut out, word(w)));
            }
            _ => {
                if let Some((_, data)) = best {
                    let spans = data.spans();
                    if let [front @ .., _] = &spans[..] {
                        if front.len() > 1 {
                            let text: String = front.iter().map(|x| x.2).collect();
                            push(&mut out, Cand { text, cover: Cover::Word { letters: front[front.len() - 1].1, reading: Vec::new() } });
                        }
                        if let Some(&(_, end, text, reading, _)) = front.first() {
                            push(&mut out, Cand { text: text.to_string(), cover: Cover::Word { letters: end, reading: reading.to_vec() } });
                        }
                    }
                }
                // The character the sentence begins with, when it can stand alone.
                let first = best.and_then(|b| b.0.chars().next()).map(String::from).unwrap_or_default();
                singles().find(|w| w.word == first).or_else(|| singles().next()).into_iter().for_each(|w| push(&mut out, word(w)));
            }
        }
        for b in self.rerank_pool.iter().take(PINYIN_SENTENCES) {
            push(&mut out, sentence(b));
        }
        for w in &self.prefix_words {
            push(&mut out, word(w));
        }
        if let Some((text, reading)) = &self.recent {
            match out.iter().position(|c| c.text == *text) {
                Some(i) if i > 1 => out[1..=i].rotate_right(1),
                Some(_) => {}
                // It came from the expanded list: a word over as many syllables of the best sentence's letters.
                None => {
                    let end = best.and_then(|b| b.1.byte_spans.get(reading.len().wrapping_sub(1))).map(|s| s.1);
                    if let Some(letters) = end {
                        taken.insert(text.clone());
                        out.insert(out.len().min(1), Cand { text: text.clone(), cover: Cover::Word { letters, reading: reading.clone() } });
                    }
                }
            }
        }
        let all = self.letters.len();
        let mut literal = |at: usize, text: String| {
            if taken.insert(text.clone()) {
                out.insert(at.min(out.len()), Cand { text, cover: Cover::Word { letters: all, reading: Vec::new() } });
            }
        };
        if self.letters.len() >= ENGLISH_MIN {
            if let Some(word) = crate::english_words::english_words().known(&self.letters) {
                // One Chinese word over all the letters: they make sense in Chinese too.
                let chinese = best.is_some_and(|b| b.1.words.len() == 1 && b.1.byte_spans.iter().all(|&(a, e)| e > a + 1));
                literal(if chinese { ENGLISH_AT } else { 1 }, word);
            }
        }
        if let Some(e) = self.rerank_pool.iter().take(3).find_map(|b| emoji_of(&b.0)) {
            literal(EMOJI_AT, e.to_string());
        }
        self.cands = out;
        if self.sel >= self.cands.len() {
            self.sel = 0;
        }
    }

    /// The letters behind a word over the first `letters` of them.
    fn letters_after(&self, letters: usize) -> &str {
        self.letters.get(letters..).unwrap_or("").trim_start_matches('\'')
    }

    /// How much of the letters item `i` stands for.
    fn covers(&self, i: usize) -> usize {
        match self.cands.get(i).map(|c| &c.cover) {
            Some(Cover::Word { letters, .. }) => *letters,
            _ => self.letters.len(),
        }
    }

    /// Clears the composition (keeps the front end).
    pub(super) fn clear(&mut self) {
        self.picked.clear();
        self.picked_word_starts.clear();
        self.letters.clear();
        self.rerank_pool.clear();
        self.prefix_words.clear();
        self.cands.clear();
        self.sel = 0;
        (self.entered, self.expanded) = (false, false);
        self.cand_vertical = false;
        self.cand_ms = false;
        self.base.clear();
        self.base_full.clear();
        self.pending.clear();
        self.clear_cache();
    }
}

fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

impl Engine {
    /// What Enter / reset commits: the picked text and the raw letters.
    fn pinyin_raw_text(st: &PinyinState) -> String {
        format!("{}{}", st.picked, st.letters)
    }

    /// What a punctuation key commits before its mark: the picked text and the first sentence,
    /// or the raw letters when there is no sentence candidate.
    pub(super) fn pinyin_best_text(st: &PinyinState) -> String {
        match st.cands.first() {
            Some(Cand { text, cover: Cover::Sentence(_), .. }) => format!("{}{text}", st.picked),
            _ => Self::pinyin_raw_text(st),
        }
    }

    /// The snapshot of the pinyin composition (`view` in `Layout::Pinyin`): `preedit` is the picked text followed
    /// by the raw letters, the cursor at its end; the active span is the letters (the picked text when there are none);
    /// the candidates are the page of the highlighted one.
    pub(super) fn pinyin_view(&self, handled: bool, commit: String) -> Output {
        let st = &self.pinyin;
        let mut preedit = format!("{}{}", st.picked, st.letters);
        let base_utf16 = utf16_len(&preedit);
        let (active_span_utf16_start, active_span_utf16_len) = if let Some(p) = &self.punct_popup {
            let suf = p.preedit_suffix();
            preedit.push_str(suf);
            (base_utf16, utf16_len(suf))
        } else if let Some(c) = st.cands.get(st.sel).filter(|_| st.entered) {
            // docs/spec/mobile-scheme.md §4: the highlighted item stands in the composition.
            preedit = format!("{}{}{}", st.picked, c.text, st.letters_after(st.covers(st.sel)));
            (utf16_len(&st.picked), utf16_len(&c.text))
        } else if !st.letters.is_empty() {
            (utf16_len(&st.picked), utf16_len(&st.letters))
        } else {
            (0, base_utf16)
        };
        let cursor_utf16 = utf16_len(&preedit);
        let (candidates, selected, columns, first, total, vertical) = match &self.punct_popup {
            Some(PunctPopup::Leader { .. }) => (Vec::new(), None, 0, 0, 0, 0),
            Some(PunctPopup::Window { cands, .. }) => Self::cands_view(cands),
            None => {
                if st.cands.is_empty() {
                    (Vec::new(), None, 0, 0, 0, 0)
                } else if self.pinyin_mobile() {
                    let (first, n, columns) = self.pinyin_window();
                    let list = st.cands[first..first + n].iter().map(|c| c.text.clone()).collect();
                    let total = if st.entered || self.mob_scroll { st.cands.len() } else { n };
                    (list, st.entered.then(|| st.sel - first), columns, first as u32, total as u32, if st.cand_vertical { 2 } else { 0 })
                } else {
                    let first = st.sel / PAGE_SIZE * PAGE_SIZE;
                    let end = (first + PAGE_SIZE).min(st.cands.len());
                    let list = st.cands[first..end].iter().map(|c| c.text.clone()).collect();
                    (list, Some(st.sel - first), 0, first as u32, st.cands.len() as u32, st.cand_vertical as u32)
                }
            }
        };
        Output {
            handled,
            commit,
            preedit,
            cursor_utf16,
            candidates,
            selected,
            columns,
            first,
            total,
            vertical,
            english_run_utf16_start: 0,
            english_run_utf16_len: 0,
            active_span_utf16_start,
            active_span_utf16_len,
        }
    }

    /// Runs `f` on `self.pinyin` (taken out of the engine for the call so `f` may decode with `self`)
    /// and returns the snapshot `f` asks for: `(handled, commit)`.
    fn with_pinyin(&mut self, f: impl FnOnce(&mut Engine, &mut PinyinState) -> (bool, String)) -> Output {
        let mut st = std::mem::take(&mut self.pinyin);
        let (handled, commit) = f(self, &mut st);
        self.pinyin = st;
        self.pinyin_view(handled, commit)
    }

    /// Re-decodes the active pinyin composition after a mid-composition setting change (`Engine::refresh`).
    pub(super) fn pinyin_refresh_current(&mut self) {
        let mut st = std::mem::take(&mut self.pinyin);
        st.clear_cache();
        if st.letters.is_empty() {
            self.invalidate();
            self.path.clear();
            st.rerank_pool.clear();
            st.prefix_words.clear();
            st.cands.clear();
            st.sel = 0;
            st.cand_vertical = false;
            st.cand_ms = false;
        } else {
            self.pinyin_refresh(&mut st);
        }
        self.pinyin = st;
    }

    /// `dispatch` in `Layout::Pinyin` (docs/spec/pinyin.md §3).
    pub(super) fn dispatch_pinyin(&mut self, k: Key) -> Result<Output, EngineError> {
        if self.punct_popup.is_some() {
            return self.dispatch_punct_popup(k);
        }
        Ok(self.with_pinyin(|e, st| {
            if st.is_empty() {
                e.pinyin_empty_key(st, k)
            } else {
                e.pinyin_composing_key(st, k)
            }
        }))
    }

    /// A key on an empty pinyin composition:
    /// - `key_scheme == 1` (or `ctrl_punct`) `Ctrl+<sym>` / `Ctrl+Shift+<sym>` (`MS_CTRL_PUNCT` / `MS_CTRL_SHIFT_PUNCT`) commit full-width punctuation;
    /// - `Option` / `Option+Shift` rule 1o commits its full-width character;
    /// - `a-z` without modifiers starts composing;
    /// - `flypy_punct` commits punctuation (`key_scheme == 0`: `, . ; /`, `` ` [ ] \ ' ``, `Shift+sym`, `Ctrl+\`; `key_scheme == 1`: `, . ; /`);
    /// - everything else (and every key in ASCII mode) passes through.
    fn pinyin_empty_key(&mut self, st: &mut PinyinState, k: Key) -> (bool, String) {
        let m = k.modifiers;
        let is_char = k.kind == KeyKind::Char;
        let ms = self.key_scheme == 1;

        if self.ascii {
            return (false, String::new());
        }

        // Key scheme 1 rule 1m: Ctrl+<symbol> and Ctrl+Shift+<symbol> full-width punctuation; under key scheme 0 with `ctrl_punct` too.
        if (ms || self.ctrl_punct || self.pinyin_mobile()) && is_char {
            if let Some(p) = ms_ctrl_punct_of(k.ch, m) {
                self.clear_left();
                return (true, p.to_string());
            }
        }

        // Rule 1o: Option / Option+Shift full-width characters.
        if is_char && m & !MOD_SHIFT == MOD_OPTION {
            if let Some(p) = option_char(k.ch, m & MOD_SHIFT != 0) {
                self.clear_left();
                return (true, p.to_string());
            }
        }

        let ctrl_bs = !ms && is_char && k.ch == '\\' && m == MOD_CONTROL;
        // Rule 1: unsupported modifiers pass through.
        if m & (MOD_OPTION | MOD_COMMAND | MOD_CAPSLOCK) != 0 || (m & MOD_CONTROL != 0 && !ctrl_bs) {
            return (false, String::new());
        }

        if is_char && m == 0 && k.ch.is_ascii_lowercase() {
            st.base = self.left.clone();
            st.base_full = if self.left_full.is_empty() { self.left.clone() } else { self.left_full.clone() };
            st.letters.push(k.ch);
            self.pinyin_refresh(st);
            return (true, String::new());
        }

        if self.is_flypy_backtick_leader_key(k, ms) {
            self.punct_popup = Some(PunctPopup::Leader { ms });
            return (true, String::new());
        }

        if is_char {
            if let Some(p) = self.flypy_punct(k.ch, m, ms, ctrl_bs) {
                self.clear_left();
                return (true, p.into_owned());
            }
        }

        (false, String::new())
    }

    /// A key while composing in `Layout::Pinyin` (parity with `dispatch_flypy` and Windows IMM32 `may_eat`).
    fn pinyin_composing_key(&mut self, st: &mut PinyinState, k: Key) -> (bool, String) {
        let m = k.modifiers;
        let is_char = k.kind == KeyKind::Char;
        let is_keypad = k.kind == KeyKind::Keypad;
        // While a candidate window is open, keep the key scheme it opened with through the window-closing key (shanjie.h).
        let ms = if st.cands.is_empty() { self.key_scheme == 1 } else { st.cand_ms };
        let eaten = (true, String::new());

        if self.pinyin_mobile() {
            if let Some(r) = self.pinyin_mobile_key(st, k) {
                return r;
            }
        }

        // PageUp / PageDown work only when a vertical candidate window is open without modifiers.
        if matches!(k.kind, KeyKind::PageUp | KeyKind::PageDown) {
            if !(m == 0 && st.cand_vertical && !st.cands.is_empty()) {
                return (false, String::new());
            }
            if k.kind == KeyKind::PageUp {
                st.sel = (st.sel / PAGE_SIZE * PAGE_SIZE).saturating_sub(PAGE_SIZE);
            } else {
                pinyin_next_page(st);
            }
            return eaten;
        }

        // Key scheme 1 rule 1m: Ctrl+<symbol> and Ctrl+Shift+<symbol> commit best sentence + full-width mark; under key scheme 0 with `ctrl_punct` too.
        if (ms || self.ctrl_punct || self.pinyin_mobile()) && is_char && !self.ascii {
            if let Some(p) = ms_ctrl_punct_of(k.ch, m) {
                let mut text = Self::pinyin_best_text(st);
                text.push(p);
                self.pinyin_learn_commit(st);
                self.pinyin_done(st);
                return (true, text);
            }
        }

        // Option (with or without Shift) on a key of rule 1o's table is eaten while composing.
        if is_char && m & !MOD_SHIFT == MOD_OPTION && option_char(k.ch, m & MOD_SHIFT != 0).is_some() {
            return eaten;
        }

        if self.key_scheme == 0 && !ms && k.kind == KeyKind::Backspace && m == MOD_OPTION {
            self.pinyin_delete_previous_word(st);
            return eaten;
        }

        let ctrl_bs = !ms && is_char && k.ch == '\\' && m == MOD_CONTROL;
        // Rule 1: Option, Command, Caps Lock or Control (except Mac Ctrl+\) pass through and change nothing.
        if m & (MOD_OPTION | MOD_COMMAND | MOD_CAPSLOCK) != 0 || (m & MOD_CONTROL != 0 && !ctrl_bs) {
            return (false, String::new());
        }

        // ASCII state: a printable character commits the picked text and raw letters, then passes through.
        if self.ascii && is_char && m == 0 && ('!'..='~').contains(&k.ch) {
            let text = Self::pinyin_raw_text(st);
            self.pinyin_learn_commit(st);
            self.pinyin_done(st);
            return (false, text);
        }
        // NUMPAD-1: in ASCII state, unmodified keypad key commits raw letters + char atomically (`handled = true`
        // so Windows IMM32 never drops a claimed key).
        if self.ascii && is_keypad && m == 0 {
            let mut text = Self::pinyin_raw_text(st);
            text.push(k.ch);
            self.pinyin_learn_commit(st);
            self.pinyin_done(st);
            return (true, text);
        }
        // NUMPAD-1: outside ASCII state, unmodified keypad `1`-`9` picks candidate on current page when candidates
        // exist (or commits best Chinese + literal char when candidate list is empty); other keypad chars commit
        // best Chinese + literal char atomically.
        if is_keypad && m == 0 {
            if ('1'..='9').contains(&k.ch) && !st.cands.is_empty() {
                let i = st.sel / PAGE_SIZE * PAGE_SIZE + (k.ch as usize - '1' as usize);
                return self.pinyin_pick(st, i).unwrap_or(eaten);
            }
            let p = if self.fw() { super::full_ascii(k.ch) } else { k.ch };
            let mut text = Self::pinyin_best_text(st);
            text.push(p);
            self.pinyin_learn_commit(st);
            self.pinyin_done(st);
            return (true, text);
        }
        if is_keypad {
            return eaten;
        }

        // Precedence while composing (BOTH key_scheme == 0 and key_scheme == 1):
        // unshifted a-z, `'`, 1-9, `-`, `=` are handled BEFORE punctuation tables.
        if is_char && m == 0 {
            match k.ch {
                'a'..='z' | '\'' => {
                    let sep = k.ch == '\'';
                    if st.letters.len() >= PINYIN_MAX_LETTERS || (sep && (st.letters.is_empty() || st.letters.ends_with('\''))) {
                        return eaten;
                    }
                    st.letters.push(k.ch);
                    self.pinyin_refresh(st);
                    return eaten;
                }
                '1'..='9' => {
                    let i = st.sel / PAGE_SIZE * PAGE_SIZE + (k.ch as usize - '1' as usize);
                    return self.pinyin_pick(st, i).unwrap_or(eaten);
                }
                '-' => {
                    st.sel = (st.sel / PAGE_SIZE * PAGE_SIZE).saturating_sub(PAGE_SIZE);
                    return eaten;
                }
                '=' => {
                    pinyin_next_page(st);
                    return eaten;
                }
                _ => {}
            }
        }

        // Remaining punctuation: `flypy_punct` (both schemes), plus `ms_punct_of` in scheme 1 so Windows IMM32
        // never drops a claimed key (`Shift+sym`, plain `[ ] \`) while composing; plain `` ` `` opens the backtick leader.
        if self.is_flypy_backtick_leader_key(k, ms) {
            self.punct_popup = Some(PunctPopup::Leader { ms });
            return eaten;
        }
        if is_char && !self.ascii {
            let mark = self
                .flypy_punct(k.ch, m, ms, ctrl_bs)
                .or_else(|| if ms { self.ms_punct_of(k.ch, m, true).map(|c| Cow::Owned(c.to_string())) } else { None });
            if let Some(p) = mark {
                let mut text = Self::pinyin_best_text(st);
                text.push_str(&p);
                self.pinyin_learn_commit(st);
                self.pinyin_done(st);
                return (true, text);
            }
        }

        match k.kind {
            // Other character keys (e.g. Shift+letter, unmapped symbols): eaten.
            KeyKind::Char => eaten,
            KeyKind::Space if m == 0 => match self.pinyin_pick(st, st.sel) {
                Some(r) => r,
                None => {
                    // Empty candidate list: commit picked prefix if no raw letters remain; otherwise eat
                    // (`handled == true`, never passing through while composing so Windows IMM32 never loses the key).
                    if st.letters.is_empty() && !st.picked.is_empty() {
                        let text = std::mem::take(&mut st.picked);
                        self.pinyin_learn_commit(st);
                        self.pinyin_done(st);
                        (true, text)
                    } else {
                        eaten
                    }
                }
            },
            KeyKind::Enter if m == 0 => {
                let text = Self::pinyin_raw_text(st);
                self.pinyin_learn_commit(st);
                self.pinyin_done(st);
                (true, text)
            }
            KeyKind::Backspace if m == 0 => {
                if st.letters.pop().is_some() {
                    if st.is_empty() {
                        self.pinyin_done(st);
                    } else {
                        self.pinyin_refresh(st);
                    }
                } else {
                    st.picked.pop();
                    self.pinyin_after_picked_delete(st);
                }
                eaten
            }
            KeyKind::Esc => {
                self.pinyin_done(st);
                eaten
            }
            KeyKind::Left | KeyKind::Up if m == 0 => {
                st.sel = st.sel.saturating_sub(1);
                eaten
            }
            KeyKind::Right | KeyKind::Down if m == 0 => {
                if st.sel + 1 < st.cands.len() {
                    st.sel += 1;
                }
                eaten
            }
            // Shift+Enter, Shift+Space, Delete, Home, End, Tab and the rest: eaten.
            _ => eaten,
        }
    }

    fn pinyin_delete_previous_word(&mut self, st: &mut PinyinState) {
        if st.letters.is_empty() {
            st.picked.truncate(st.picked_word_starts.last().copied().unwrap_or(0));
            self.pinyin_after_picked_delete(st);
            return;
        }

        let letters = st.letters.trim_end_matches('\'');
        let keep = match st.rerank_pool.first().and_then(|(_, data)| data.last_word_bytes()) {
            Some((_, end)) if end < letters.len() => end,
            Some((start, _)) => start,
            None => letters.rfind('\'').unwrap_or(0),
        };
        st.letters.truncate(letters[..keep].trim_end_matches('\'').len());
        if st.is_empty() {
            self.pinyin_done(st);
        } else {
            self.pinyin_refresh(st);
        }
    }

    fn pinyin_after_picked_delete(&mut self, st: &mut PinyinState) {
        st.picked_word_starts.retain(|&start| start < st.picked.len());
        let kept = st.picked.chars().count();
        st.pending.retain(|s| s.picked_end <= kept);
        if st.picked.is_empty() {
            self.pinyin_done(st);
        } else {
            st.clear_cache();
            let ctx = format!("{}{}", st.base, st.picked);
            self.set_left_context(&ctx);
            self.left_fresh = false;
            self.invalidate();
            self.path.clear();
        }
    }

    /// Picks candidate `i` (an index into the whole list); `None` when there is none.
    fn pinyin_pick(&mut self, st: &mut PinyinState, i: usize) -> Option<(bool, String)> {
        let top_sentence = match st.cands.first() {
            Some(Cand { cover: Cover::Sentence(data), .. }) => Some(data.clone()),
            _ => None,
        };
        let c = st.cands.get(i)?.clone();
        match c.cover {
            Cover::Sentence(picked_data) => {
                if i > 0 && self.learning {
                    if let Some(top_data) = top_sentence {
                        let base_before = format!("{}{}", st.base, st.picked);
                        let top_spans = top_data.spans();
                        let picked_spans = picked_data.spans();
                        let mut teaches = Vec::new();
                        let mut halves = Vec::new();
                        for &(bs, be, word, reading, ref pref) in &picked_spans {
                            if top_spans.iter().any(|&(tbs, tbe, tw, _, _)| tbs == bs && tbe == be && tw == word) {
                                continue;
                            }
                            if !reading.is_empty() {
                                let before = format!("{base_before}{pref}");
                                let ctx = record_key(context_key(&before), None);
                                teaches.push((ctx, reading.to_vec(), word.to_string()));
                            }
                        }
                        for &(bs, be, word, reading, ref pref) in &top_spans {
                            if picked_spans.iter().any(|&(pbs, pbe, pw, _, _)| pbs == bs && pbe == be && pw == word) {
                                continue;
                            }
                            if !reading.is_empty() {
                                let before = format!("{base_before}{pref}");
                                let ctx = record_key(context_key(&before), None);
                                halves.push((ctx, reading.to_vec(), word.to_string()));
                            }
                        }
                        if !teaches.is_empty() || !halves.is_empty() {
                            st.pending.push(PendingStep { picked_end: usize::MAX, teaches, halves });
                        }
                    }
                }
                let text = format!("{}{}", st.picked, c.text);
                self.pinyin_learn_commit(st);
                self.pinyin_done(st);
                Some((true, text))
            }
            Cover::Word { letters, reading } => {
                let same_as_top = reading.is_empty() || top_sentence
                    .as_ref()
                    .and_then(SentenceData::first_word)
                    .is_some_and(|(b_end, w, _)| w == c.text && b_end == letters);
                if !same_as_top && self.learning {
                    let before = format!("{}{}", st.base, st.picked);
                    let ctx = record_key(context_key(&before), None);
                    let mut halves = Vec::new();
                    if let Some(ref top_data) = top_sentence {
                        if let Some((_, tw, t_reading)) = top_data.first_word() {
                            if !t_reading.is_empty() {
                                halves.push((ctx.clone(), t_reading.to_vec(), tw.to_string()));
                            }
                        }
                    }
                    let picked_end = st.picked.chars().count() + c.text.chars().count();
                    st.pending.push(PendingStep {
                        picked_end,
                        teaches: vec![(ctx, reading, c.text.clone())],
                        halves,
                    });
                }
                st.picked_word_starts.push(st.picked.len());
                st.picked.push_str(&c.text);
                st.clear_cache();
                let rest = st.letters_after(letters).to_string();
                st.letters = rest;
                if st.letters.is_empty() {
                    let text = std::mem::take(&mut st.picked);
                    self.pinyin_learn_commit(st);
                    self.pinyin_done(st);
                    Some((true, text))
                } else {
                    let ctx = format!("{}{}", st.base, st.picked);
                    self.set_left_context(&ctx);
                    self.left_fresh = false;
                    self.pinyin_refresh(st);
                    Some((true, String::new()))
                }
            }
        }
    }

    /// Commits queued pinyin learning steps into `self.learner` and persists them (inside `catch_unwind`
    /// so a persistence failure or panic never loses committed text).
    pub(super) fn pinyin_learn_commit(&mut self, st: &mut PinyinState) {
        let steps = std::mem::take(&mut st.pending);
        if steps.is_empty() || !self.learning || self.paused {
            return;
        }
        let today = self.today();
        let _ = catch_unwind(AssertUnwindSafe(|| {
            if std::mem::take(&mut self.learn_panic) {
                panic!("injected learning panic");
            }
            let mut touched = Vec::new();
            for step in &steps {
                for (ctx, reading, word) in &step.halves {
                    touched.extend(self.learner.halve(ctx, reading, word, today));
                }
                for (ctx, reading, word) in &step.teaches {
                    touched.extend(self.learner.teach(ctx, reading, word, "", today));
                }
            }
            if !touched.is_empty() || self.must_rewrite {
                self.persist(&touched);
            }
        }));
    }

    /// The composition ends (committed or dropped): clear it, invalidate any pending rerank job,
    /// clear `self.path` and left text.
    pub(super) fn pinyin_done(&mut self, st: &mut PinyinState) {
        st.clear();
        self.punct_popup = None;
        self.invalidate();
        self.path.clear();
        self.clear_left();
        self.paused = false;
    }

    /// Eagerly builds `PatternIndex` and `Frontend` at LM load time so keystroke #1 pays no cold build stall.
    pub(super) fn warm_pinyin(&mut self) {
        let Some(index) = self.pattern_index() else { return };
        let keep = self.pinyin.front.as_ref().is_some_and(|(i, _)| Arc::ptr_eq(i, &index));
        if !keep {
            let front = Frontend::new(&index, PINYIN_K, false);
            self.pinyin.front = Some((index, front));
        }
    }

    /// Decodes the letters with pure n-gram (`Frontend` with `rerank: false`): stores up to `TOPK` (8)
    /// distinct non-empty sentences in `st.rerank_pool` and up to `PINYIN_WORDS` prefix words in
    /// `st.prefix_words`, builds `st.cands`, sets `self.path`, and enqueues an asynchronous `RerankJob`
    /// when `self.jobs_on()`, `rerank_pool.len() >= 2`, and the learning guard does not hold top-1.
    fn pinyin_refresh(&mut self, st: &mut PinyinState) {
        let was_open = !st.cands.is_empty();
        self.invalidate();
        self.path.clear();
        st.rerank_pool.clear();
        st.prefix_words.clear();
        st.cands.clear();
        st.sel = 0;
        (st.entered, st.expanded) = (false, false);
        st.phone = self.pinyin_mobile();
        if st.letters.is_empty() {
            st.cand_vertical = false;
            st.cand_ms = false;
            return;
        }
        let Some(index) = self.pattern_index() else {
            st.cand_vertical = false;
            st.cand_ms = false;
            return;
        };
        let front = match st.front.take() {
            Some((i, f)) if Arc::ptr_eq(&i, &index) => f,
            _ => Frontend::new(&index, PINYIN_K, false),
        };
        let norm = normalize(&st.letters);
        let ranked = front.ranked_norm(&index, &norm);

        let mut pool_scores: Vec<f64> = Vec::new();
        let mut top_boosted = false;
        let mut seen: HashSet<String> = HashSet::new();
        for d in front.decode_paths_from_ranked_cached(self, &norm, &ranked, &mut st.decode_cache) {
            if st.rerank_pool.len() >= TOPK {
                break;
            }
            if d.text.is_empty() || !seen.insert(d.text.clone()) {
                continue;
            }
            if st.rerank_pool.is_empty() {
                top_boosted = d.boosted;
            }
            pool_scores.push(d.score);
            st.rerank_pool.push((
                d.text,
                SentenceData {
                    words: d.words,
                    byte_spans: d.byte_spans,
                },
            ));
        }

        if let Some((pieces, units)) = ranked.first() {
            let k = MAX_PATTERN_LEN.min(units.len());
            let p_keys: Vec<UnitKey> = units[..k].iter().map(UnitKey::of).collect();
            let p_spans = piece_byte_spans(&norm, &pieces[..k]);
            let p_tag = PrefixCacheTag {
                capped_ptr: self.lm.as_ref().map_or(0, |s| Arc::as_ptr(&s.capped) as usize),
                left: self.left.clone(),
                today: self.today(),
                eps_global_bits: self.eps_global.to_bits(),
                learning_read: self.learning_read,
                learner_empty: self.learner.is_empty(),
            };
            let cached = st
                .prefix_cache
                .as_ref()
                .filter(|(ct, ck, cs, _)| *ct == p_tag && *ck == p_keys && *cs == p_spans)
                .map(|(_, _, _, words)| words.clone());
            st.prefix_words = match cached {
                Some(words) => words,
                None => {
                    let mut words = front.prefix_words_from_best(self, &norm, pieces, units, PINYIN_WORDS);
                    // The longer words may leave no room for one character.
                    if st.phone && units.len() > 1 && !words.iter().any(|w| w.reading.len() == 1) {
                        let one = front.prefix_words_from_best(self, &norm, pieces, &units[..1], PAGE_SIZE);
                        words.truncate(PINYIN_WORDS - one.len());
                        words.extend(one);
                    }
                    st.prefix_cache = Some((p_tag, p_keys, p_spans, words.clone()));
                    words
                }
            };
        }
        st.front = Some((index, front));
        st.recent = if st.phone { self.recent(&st.letters) } else { None };
        st.rebuild_cands();
        if st.cands.is_empty() {
            st.cand_vertical = false;
            st.cand_ms = false;
        } else if !was_open {
            st.cand_vertical = self.cand_vertical;
            st.cand_ms = self.key_scheme == 1;
        }

        // Populate `self.path` from `rerank_pool[0]` so `RerankJob` `holds` and `apply_rerank` work identically.
        if let Some((_, first_data)) = st.rerank_pool.first() {
            self.path = first_data
                .words
                .iter()
                .map(|pw| PathWord {
                    word: pw.word.clone(),
                    lp: pw.lp,
                    sinit: false,
                    is_punct: false,
                    delta: pw.delta,
                    syllables: pw.syllables,
                    mixed: false,
                })
                .collect();
        }

        // Enqueue asynchronous TinyLM rerank job when enabled and pool has >= 2 candidates.
        if self.jobs_on() && st.rerank_pool.len() >= 2 {
            if self.learn_guard && top_boosted {
                self.guard_skips += 1;
            } else if let Some(model) = self.tinylm.clone() {
                let n = st.rerank_pool.len();
                let paths: Vec<Vec<JobWord>> = st
                    .rerank_pool
                    .iter()
                    .map(|(_, data)| {
                        data.words
                            .iter()
                            .map(|pw| (pw.word.clone(), pw.lp, pw.delta, pw.syllables, false, false))
                            .collect()
                    })
                    .collect();
                let raw_left = format!("{}{}", st.base_full, st.picked);
                let job_left = match model.left_len() {
                    Some(l) => last_chars(&raw_left, l),
                    None => {
                        let ck = context_key(&raw_left);
                        if ck == SENTINEL { String::new() } else { ck }
                    }
                };
                let params = model.params(self.profile, self.rerank_level);
                let colloquial = self.colloquial.clone().filter(|_| colloquial::applies(self.profile, &model));
                let word_paths: Vec<Vec<&str>> = st
                    .rerank_pool
                    .iter()
                    .map(|(_, data)| data.words.iter().map(|pw| pw.word.as_str()).collect())
                    .collect();
                let broken_curated = self
                    .lm
                    .as_ref()
                    .map(|lm_st| super::stretch_broken_curated(&word_paths, &[], &lm_st.capped))
                    .unwrap_or_else(|| vec![0; n]);
                let stretches = vec![Stretch {
                    at: 0,
                    paths,
                    ng: pool_scores,
                    bonus: vec![0.0; n],
                    order: Vec::new(),
                    masked: vec![false; n],
                    broken_curated,
                    b: vec![0.0; n],
                    layer: SinitLayer::default(),
                    gap: String::new(),
                }];
                // PROP-3AB-RERANK-PRED: no job for a confident no-op stretch (no `RerankPending`, the row may use the model).
                if super::stretch_is_confident_noop(&stretches[0], &model, params, colloquial.as_deref(), self.rerank_level) {
                    return;
                }
                self.rerank_job = Some(RerankJob {
                    generation: self.generation,
                    pending: crate::tinylm::RerankPending::new(&model),
                    model,
                    params,
                    colloquial,
                    level: self.rerank_level,
                    eps_sinit: self.eps_sinit,
                    left: job_left,
                    stretches,
                    pool: self.rerank_pool,
                });
            }
        }
    }

    /// `pick` in `Layout::Pinyin`: `index` is a position in the last output's `candidates` (the page of the highlighted one).
    /// `None` when it is outside that page (state unchanged).
    pub(super) fn pinyin_click(&mut self, index: usize) -> Option<Output> {
        let (first, size) = if self.pinyin_mobile() {
            let w = self.pinyin_window();
            (w.0, w.1)
        } else {
            (self.pinyin.sel / PAGE_SIZE * PAGE_SIZE, PAGE_SIZE)
        };
        if index >= size || first + index >= self.pinyin.cands.len() {
            return None;
        }
        let (mobile, send) = (self.pinyin_mobile(), self.mobile_sends());
        Some(self.with_pinyin(|e, st| {
            if mobile {
                e.pinyin_mobile_pick(st, first + index, send)
            } else {
                e.pinyin_pick(st, first + index).expect("checked above")
            }
        }))
    }

    /// `page` in `Layout::Pinyin`: `delta` -1 or 1 moves to the previous or next page (the highlight to its first candidate);
    /// not handled without candidates. Caller (`Engine::page`) already validated `delta == -1 || delta == 1`.
    pub(super) fn pinyin_page(&mut self, delta: i32) -> Output {
        let mobile = self.pinyin_mobile();
        self.with_pinyin(|e, st| {
            if mobile {
                return (e.pinyin_mobile_page(st, delta), String::new());
            }
            if st.cands.is_empty() {
                return (false, String::new());
            }
            if delta < 0 {
                st.sel = (st.sel / PAGE_SIZE * PAGE_SIZE).saturating_sub(PAGE_SIZE);
            } else {
                pinyin_next_page(st);
            }
            (true, String::new())
        })
    }

    /// What `ResetMode::CommitFinished` (mode 2) commits: drops the trailing unfinished pinyin syllable
    /// (when the last piece of the best segmentation is a partial tail, or when the trailing run cannot
    /// form any complete syllable/abbreviation) and commits the remaining picked text + finished letters.
    fn pinyin_finished_text(&mut self, st: &mut PinyinState) -> String {
        if st.letters.is_empty() {
            return st.picked.clone();
        }
        let finished_letters: &str = if let Some(index) = self.pattern_index() {
            let front = match st.front.take() {
                Some((i, f)) if Arc::ptr_eq(&i, &index) => f,
                _ => Frontend::new(&index, PINYIN_K, false),
            };
            let norm = normalize(&st.letters);
            let ranked = front.ranked_norm(&index, &norm);
            let cut_end = if let Some((pieces, _)) = ranked.first() {
                if let Some(last) = pieces.last() {
                    if !front.is_finished_piece(&index, last) {
                        let spans = piece_byte_spans(&st.letters, pieces);
                        spans.last().map(|&(start, _)| start)
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                // Whole string failed to segment (e.g. an invalid prefix before `'`): segment the trailing run independently.
                let last_sep = st.letters.rfind('\'').map_or(0, |p| p + 1);
                let tail = &st.letters[last_sep..];
                if tail.is_empty() {
                    None
                } else {
                    let is_syl = |p: &str| front.is_finished_piece(&index, p);
                    let is_tail = |p: &str| front.is_tail_piece(&index, p);
                    unfinished_tail_cut(tail, &is_syl, &is_tail).map(|off| last_sep + off)
                }
            };
            st.front = Some((index, front));
            match cut_end {
                Some(end) => st.letters[..end].trim_end_matches('\''),
                None => st.letters.as_str(),
            }
        } else {
            // Lexicon-only (no PatternIndex): segment with the static pinyin syllable inventory so finished syllables stay intact.
            static SYLS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
            let inv = SYLS.get_or_init(crate::pinyin::zhuyin::syllables);
            let is_syl = |p: &str| {
                crate::pinyin::zhuyin::to_zhuyin(p).is_some() || crate::pinyin::abbr::abbr_symbols(p).is_some()
            };
            let is_tail = |p: &str| is_syl(p) || inv.iter().any(|s| s.starts_with(p));
            let cut_end = match crate::pinyin::segment::segmentations_tail(&st.letters, &is_syl, &is_tail, 1).into_iter().next() {
                Some(pieces) => pieces
                    .last()
                    .filter(|last| !is_syl(last))
                    .and_then(|_| piece_byte_spans(&st.letters, &pieces).last().map(|&(start, _)| start)),
                None => {
                    let last_sep = st.letters.rfind('\'').map_or(0, |p| p + 1);
                    let tail = &st.letters[last_sep..];
                    if tail.is_empty() {
                        None
                    } else {
                        unfinished_tail_cut(tail, &is_syl, &is_tail).map(|off| last_sep + off)
                    }
                }
            };
            match cut_end {
                Some(end) => st.letters[..end].trim_end_matches('\''),
                None => st.letters.as_str(),
            }
        };
        format!("{}{}", st.picked, finished_letters)
    }

    /// `reset` in `Layout::Pinyin`: `Commit` (mode 0) commits the picked text and all raw letters (what Enter sends),
    /// `Discard` (mode 1) commits nothing, and `CommitFinished` (mode 2) drops a trailing unfinished pinyin syllable
    /// before committing the remaining picked text and raw letters; the composition is cleared either way.
    pub(super) fn pinyin_reset(&mut self, mode: ResetMode) -> Output {
        self.with_pinyin(|e, st| {
            // docs/spec/mobile-scheme.md §4: the highlighted item is what the composition shows, so it is what goes.
            if st.entered && mode != ResetMode::Discard {
                e.pinyin_mobile_pick(st, st.sel, false);
            }
            let text = match mode {
                ResetMode::Commit => format!(
                    "{}{}",
                    Self::pinyin_raw_text(st),
                    e.punct_popup.as_ref().map_or("", PunctPopup::preedit_suffix)
                ),
                ResetMode::Discard => String::new(),
                ResetMode::CommitFinished => e.pinyin_finished_text(st),
            };
            e.pinyin_done(st);
            (true, text)
        })
    }
}

/// docs/spec/mobile-scheme.md §10: key scheme 3 on the Pinyin layout. The first sentence is preselected and Space sends it.
impl Engine {
    pub(super) fn pinyin_mobile(&self) -> bool {
        self.key_scheme == 3 && self.layout == Layout::Pinyin
    }

    pub(super) fn pinyin_mobile_state(&self) -> MobileState {
        match (&self.punct_popup, self.pinyin.entered) {
            (Some(PunctPopup::Window { .. }), _) => MobileState::Selecting,
            (None, true) if self.pinyin.expanded => MobileState::Expanded,
            (None, true) => MobileState::Selecting,
            _ => MobileState::Composing,
        }
    }

    fn pinyin_window(&self) -> (usize, usize, u32) {
        let st = &self.pinyin;
        phone_window(st.cands.len(), st.entered.then_some(st.sel), st.expanded, self.mob_scroll)
    }

    fn pinyin_mobile_page(&self, st: &mut PinyinState, delta: i32) -> bool {
        let at = st.entered.then_some(st.sel);
        let Some(to) = phone_page(at, st.cands.len(), st.expanded, st.cand_vertical, delta, self.mob_scroll) else { return false };
        (st.sel, st.entered) = (to.unwrap_or(0), to.is_some());
        true
    }

    /// S3 lists more words over the letters, and every character the first syllable can be, behind what is there.
    fn pinyin_extend(&mut self, st: &mut PinyinState) {
        let Some((index, front)) = st.front.take() else { return };
        let norm = normalize(&st.letters);
        if let Some((pieces, units)) = front.ranked_norm(&index, &norm).first() {
            let more = [
                front.prefix_words_from_best(self, &norm, pieces, units, PINYIN_WORDS * 2),
                front.prefix_words_from_best(self, &norm, pieces, &units[..1], EXTEND_MAX),
            ];
            let mut taken: HashSet<String> = st.cands.iter().map(|c| c.text.clone()).collect();
            for w in more.into_iter().flatten() {
                if st.cands.len() < EXTEND_MAX && taken.insert(w.word.clone()) {
                    st.cands.push(Cand { text: w.word, cover: Cover::Word { letters: w.letters, reading: w.reading } });
                }
            }
        }
        st.front = Some((index, front));
    }

    /// Picks item `i`. With `send`, what is complete goes to the app; else it stays as picked text.
    fn pinyin_mobile_pick(&mut self, st: &mut PinyinState, i: usize, send: bool) -> (bool, String) {
        let (base, base_full) = (st.base.clone(), st.base_full.clone());
        if let Some(c) = st.cands.get(i).filter(|_| i > 0) {
            let reading = if let Cover::Word { reading, .. } = &c.cover { reading.clone() } else { Vec::new() };
            self.recent_add(st.letters.clone(), c.text.clone(), reading);
        }
        let Some((_, text)) = self.pinyin_pick(st, i) else { return (true, String::new()) };
        if send || text.is_empty() {
            return (true, text);
        }
        self.set_left_context(&format!("{base}{text}"));
        self.left_fresh = false;
        (st.base, st.base_full, st.picked, st.picked_word_starts) = (base, base_full, text, vec![0]);
        (true, String::new())
    }

    /// The keys whose meaning differs from scheme 0; `None`: go on as there.
    fn pinyin_mobile_key(&mut self, st: &mut PinyinState, k: Key) -> Option<(bool, String)> {
        let eaten = Some((true, String::new()));
        let (len, plain) = (st.cands.len(), k.modifiers == 0);
        let ctrl_mark = if k.kind == KeyKind::Char { ms_ctrl_punct_of(k.ch, k.modifiers) } else { None };
        if (k.modifiers & !MOD_SHIFT != 0 && !(st.entered && ctrl_mark.is_some())) || self.ascii {
            return None;
        }
        let keep = self.space_behavior == 2;
        if st.entered {
            let row = phone_row(len, st.sel, st.expanded, self.mob_scroll);
            match k.kind {
                KeyKind::Char | KeyKind::Keypad if plain && ('1'..='9').contains(&k.ch) => {
                    return Some(self.pinyin_mobile_pick(st, row + (k.ch as usize - '1' as usize), !keep));
                }
                KeyKind::Space => return Some(self.pinyin_mobile_pick(st, st.sel, !keep)),
                KeyKind::Enter => return Some(self.pinyin_mobile_pick(st, st.sel, false)),
                KeyKind::Char if plain && matches!(k.ch, '-' | '=') => {
                    self.pinyin_mobile_page(st, if k.ch == '=' { 1 } else { -1 });
                    return eaten;
                }
                KeyKind::Char if !(plain && (k.ch.is_ascii_lowercase() || k.ch == '\'')) && !self.is_flypy_backtick_leader_key(k, false) => {
                    let mark = ctrl_mark.map(String::from).or_else(|| self.flypy_punct(k.ch, k.modifiers, false, false).map(Cow::into_owned));
                    let Some(mark) = mark else { return eaten };
                    let (_, mut text) = self.pinyin_mobile_pick(st, st.sel, true);
                    if !st.is_empty() {
                        text.push_str(&Self::pinyin_best_text(st));
                        self.pinyin_learn_commit(st);
                        self.pinyin_done(st);
                    }
                    text.push_str(&mark);
                    return Some((true, text));
                }
                _ => {}
            }
            if let Some((to, expanded)) = phone_step(k, st.sel, len, st.expanded, st.cand_vertical, false) {
                if expanded && !st.expanded {
                    self.pinyin_extend(st);
                }
                (st.sel, st.entered, st.expanded) = (to.unwrap_or(0), to.is_some(), expanded);
                return eaten;
            }
            // §4: a letter goes on after what is highlighted, as `Enter` and then the letter.
            if k.kind == KeyKind::Char {
                self.pinyin_mobile_pick(st, st.sel, false);
            }
            (st.sel, st.entered, st.expanded) = (0, false, false);
            return None;
        }
        match k.kind {
            KeyKind::Tab | KeyKind::Right if plain && len > 1 => (st.sel, st.entered) = (1, true),
            // Nothing to choose: the item goes, and the Tab is the app's, as after an English word.
            KeyKind::Tab if plain && len == 1 && st.covers(0) == st.letters.len() => {
                return Some((false, self.pinyin_mobile_pick(st, 0, true).1));
            }
            KeyKind::Down if len > 0 => {
                (st.entered, st.expanded) = (true, !st.cand_vertical);
                if st.expanded {
                    self.pinyin_extend(st);
                }
            }
            KeyKind::Char if plain && k.ch == '=' => {
                self.pinyin_mobile_page(st, 1);
            }
            KeyKind::Char | KeyKind::Keypad if plain && len > 0 && ('1'..='9').contains(&k.ch) => {
                return Some(self.pinyin_mobile_pick(st, k.ch as usize - '1' as usize, !keep));
            }
            KeyKind::Space if len > 0 => return Some(self.pinyin_mobile_pick(st, 0, !keep)),
            KeyKind::Space if st.letters.is_empty() => return None,
            KeyKind::Char if plain && k.ch == '-' => {}
            // Unfinished letters go first, as in Zhuyin; what is picked stays.
            KeyKind::Esc if !st.picked.is_empty() && !st.letters.is_empty() => {
                st.letters.clear();
                st.rerank_pool.clear();
                st.prefix_words.clear();
                st.rebuild_cands();
                self.invalidate();
                self.path.clear();
            }
            KeyKind::Tab | KeyKind::Left | KeyKind::Right | KeyKind::Up | KeyKind::Down | KeyKind::PageUp | KeyKind::PageDown => {}
            _ => return None,
        }
        eaten
    }
}

/// Moves the highlight to the first candidate of the next page, if there is one.
fn pinyin_next_page(st: &mut PinyinState) {
    let next = (st.sel / PAGE_SIZE + 1) * PAGE_SIZE;
    if next < st.cands.len() {
        st.sel = next;
    }
}

/// Byte offset inside a single separator-free `tail` run where an unfinished trailing syllable starts,
/// or `Some(0)` if the run cannot be segmented at all, or `None` if every piece in the run is finished.
fn unfinished_tail_cut(tail: &str, is_syl: &dyn Fn(&str) -> bool, is_tail: &dyn Fn(&str) -> bool) -> Option<usize> {
    match crate::pinyin::segment::segmentations_tail(tail, is_syl, is_tail, 1).into_iter().next() {
        Some(pieces) => pieces
            .last()
            .filter(|last| !is_syl(last))
            .and_then(|_| piece_byte_spans(tail, &pieces).last().map(|&(start, _)| start)),
        None => Some(0),
    }
}
