//! docs/spec/mobile-scheme.md §5: what key scheme 3 offers when no single word covers every unit typed: whole sentences put together from several words,
//! and words over the first few units only. A lattice over the units (an edge is a word of exactly as many syllables as it spans) and a beam search,
//! left to right. The bound is a number of lookups, never a time, so the same keys give the same row on every machine.
use crate::lm::{Lm, Scoring};
use crate::predict::{segment_words, Index, SegWord, Unit};
use crate::trigram::TriMemo;
use std::collections::HashMap;
use std::sync::Arc;

/// Words kept per span, paths kept per node, sentences and prefixes offered, and the longest word (units).
const SPAN_WORDS: usize = 8;
const BEAM: usize = 16;
const SENTENCES: usize = 3;
const PREFIXES: usize = 6;
const WORD_MAX: usize = 10;
/// Spans looked up for one key. Past it the row has the whole words and the prefixes found so far.
const LOOKUPS: usize = 48;
/// Spans kept between keys.
const CACHE_MAX: usize = 512;
/// What a one-character word over an unfinished unit costs (log10): such a word matches almost anything.
const SINGLE_COST: f64 = 0.6;

#[derive(Clone)]
pub(crate) struct Sentence {
    pub(crate) word: String,
    /// One syllable per unit covered: every unit for a sentence, fewer for a prefix.
    pub(crate) reading: Vec<String>,
    /// The syllables of each word, in order.
    pub(crate) parts: Vec<usize>,
}

/// The spans looked up so far, by the units' text. A symbol more only adds the spans that end at the last unit; Backspace finds the old ones here.
#[derive(Default)]
pub(crate) struct SpanCache {
    of: usize,
    spans: HashMap<String, Arc<Vec<SegWord>>>,
}

impl SpanCache {
    /// `of` names the index (its address): another lexicon or model starts over.
    fn at(&mut self, of: usize) {
        if self.of != of || self.spans.len() > CACHE_MAX {
            self.spans.clear();
            self.of = of;
        }
    }
}

fn span_key(units: &[Unit]) -> String {
    crate::predict::units_str(units)
}

struct Path {
    score: f64,
    /// Ids of the last two words, for the next word's condition.
    u: Option<u32>,
    v: Option<u32>,
    words: Vec<Arc<(String, Vec<String>)>>,
}

/// `v` is the word before the units (`lm::history`). Sentences come best first; prefixes longest first, then best first.
pub(crate) fn search(idx: &Index, lm: &Lm, cfg: Scoring, v: Option<u32>, units: &[Unit], cache: &mut SpanCache) -> (Vec<Sentence>, Vec<Sentence>) {
    let n = units.len();
    if n < 2 {
        return (Vec::new(), Vec::new());
    }
    cache.at(std::ptr::from_ref(idx) as usize);
    let mut left = LOOKUPS;
    let mut memo = TriMemo::default();
    let mut nodes: Vec<Vec<Path>> = (0..=n).map(|_| Vec::new()).collect();
    nodes[0].push(Path { score: 0.0, u: None, v, words: Vec::new() });
    let mut prefixes: Vec<(usize, f64, Sentence)> = Vec::new();
    for i in 0..n {
        let mut from = std::mem::take(&mut nodes[i]);
        from.sort_by(|a, b| b.score.total_cmp(&a.score));
        from.truncate(BEAM);
        if from.is_empty() {
            continue;
        }
        for j in i + 1..=n.min(i + WORD_MAX) {
            let key = span_key(&units[i..j]);
            let words = match cache.spans.get(&key) {
                Some(w) => w.clone(),
                None if left == 0 => continue,
                None => {
                    left -= 1;
                    let w = Arc::new(segment_words(idx, &units[i..j], SPAN_WORDS));
                    cache.spans.insert(key, w.clone());
                    w
                }
            };
            // A word of another length than its reading could not be taken apart again (`Engine::mobile_sentence`).
            for w in words.iter().filter(|w| w.word.chars().count() == w.reading.len()) {
                let cost = if j == i + 1 && !units[i].done { SINGLE_COST } else { 0.0 };
                let item = Arc::new((w.word.clone(), w.reading.clone()));
                for p in &from {
                    let score = p.score + lm.word3_in(&mut memo, cfg, p.u, p.v, w.wid, w.lp) - cost;
                    if i == 0 && j < n {
                        prefixes.push((j, score, Sentence { word: w.word.clone(), reading: w.reading.clone(), parts: vec![w.reading.len()] }));
                    }
                    let mut path = p.words.clone();
                    path.push(item.clone());
                    nodes[j].push(Path { score, u: p.v, v: w.wid, words: path });
                }
            }
        }
    }
    let mut whole = std::mem::take(&mut nodes[n]);
    whole.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut sentences: Vec<Sentence> = Vec::new();
    for p in whole.iter().filter(|p| p.words.len() > 1) {
        let word: String = p.words.iter().map(|w| w.0.as_str()).collect();
        if sentences.iter().all(|s| s.word != word) {
            sentences.push(Sentence { word, reading: p.words.iter().flat_map(|w| w.1.iter().cloned()).collect(), parts: p.words.iter().map(|w| w.1.len()).collect() });
            if sentences.len() == SENTENCES {
                break;
            }
        }
    }
    prefixes.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
    // One or two of each length, so that a long list of one length does not hide the shorter ones.
    let mut per = HashMap::new();
    let mut kept: Vec<Sentence> = Vec::new();
    for (len, _, s) in prefixes {
        let k = per.entry(len).or_insert(0usize);
        if *k < 2 && kept.len() < PREFIXES && kept.iter().all(|o| o.word != s.word) {
            *k += 1;
            kept.push(s);
        }
    }
    (sentences, kept)
}
