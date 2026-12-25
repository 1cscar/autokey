//! docs/spec/mobile-scheme.md §5: what key scheme 3 offers when no single word covers every unit typed: whole sentences put together from several words,
//! and words over the first few units only. A lattice over the units (an edge is a word of exactly as many syllables as it spans) and a beam search,
//! left to right. The bound is a number of lookups, never a time, so the same keys give the same row on every machine.
use crate::lm::{Lm, Scoring};
use crate::predict::{by_length, segment_words, ByLength, Index, Unit};
use crate::trigram::TriMemo;
use crate::engine::{short_cost, typed_full};
use std::collections::HashMap;
use std::sync::Arc;

/// Words kept per span, paths kept per node, prefixes offered, and the longest word (units).
const SPAN_WORDS: usize = 8;
const BEAM: usize = 16;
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

/// What `search` finds: sentences best first; prefixes longest first, then best first; and the likeliest text over every unit, one word or several.
#[derive(Default)]
pub(crate) struct Found {
    pub(crate) sentences: Vec<Sentence>,
    pub(crate) prefixes: Vec<Sentence>,
    pub(crate) top: Option<(f64, Sentence)>,
}

/// A word and its reading, shared by every path through it.
type Word = Arc<(String, Vec<String>)>;

/// One word of a looked-up span, as the paths use it.
struct Edge {
    word: Word,
    wid: Option<u32>,
    lp: f64,
}

/// The end of a path: its last word, and the path before it (`beams[node][at]`). Nothing is copied when a path grows.
#[derive(Clone)]
struct Step {
    score: f64,
    /// Ids of the last two words, for the next word's condition.
    u: Option<u32>,
    v: Option<u32>,
    node: usize,
    at: usize,
    word: Option<Word>,
}

/// The spans looked up so far, by the units' text. A symbol more only adds the spans that end at the last unit; Backspace finds the old ones here.
/// `beams[j]` are the best paths over the first `j` units of `units`, for the same reason: what comes before the last unit is not computed again.
#[derive(Default)]
pub(crate) struct SpanCache {
    of: usize,
    spans: HashMap<String, Arc<Vec<Edge>>>,
    /// `by_length` of the first units seen.
    lengths: HashMap<Vec<char>, Option<ByLength>>,
    /// What the scores of `beams` depend on besides the units: the last is `typed_full`.
    scored: Option<(Scoring, Option<u32>, bool)>,
    units: Vec<String>,
    beams: Vec<Vec<Step>>,
}

impl SpanCache {
    /// `of` names the index (its address): another lexicon or model starts over.
    fn at(&mut self, of: usize) {
        if self.of != of || self.spans.len() > CACHE_MAX {
            *self = SpanCache { of, ..SpanCache::default() };
        }
    }
}

fn span_key(units: &[Unit]) -> String {
    crate::predict::units_str(units)
}

/// `v` is the word before the units (`lm::history`).
pub(crate) fn search(idx: &Index, lm: &Lm, cfg: Scoring, v: Option<u32>, units: &[Unit], cache: &mut SpanCache, most: usize) -> Found {
    let n = units.len();
    if n < 2 {
        return Found::default();
    }
    cache.at(std::ptr::from_ref(idx) as usize);
    let names: Vec<String> = units.iter().map(|u| span_key(std::slice::from_ref(u))).collect();
    let full = typed_full(units);
    if cache.scored != Some((cfg, v, full)) {
        cache.beams.clear();
    }
    let same = cache.units.iter().zip(&names).take_while(|(a, b)| a == b).count();
    cache.beams.truncate(same.min(n - 1) + 1); // the last node is computed in full: its sentences come from every path, not from the best only
    if cache.beams.is_empty() {
        cache.beams.push(vec![Step { score: 0.0, u: None, v, node: 0, at: 0, word: None }]);
    }
    let known = cache.beams.len() - 1;
    // The spans, in order of their first unit, so that the bound leaves out the latest starts.
    let (mut left, mut skipped) = (LOOKUPS, false);
    let mut spans: HashMap<(usize, usize), Arc<Vec<Edge>>> = HashMap::new();
    for i in 0..n {
        for j in i + 1..=n.min(i + WORD_MAX) {
            if j <= known && i > 0 {
                continue;
            }
            let key = names[i..j].join(" ");
            let words = match cache.spans.get(&key) {
                Some(w) => w.clone(),
                None if left == 0 => {
                    skipped = true;
                    continue;
                }
                None => {
                    left -= 1;
                    // A word of another length than its reading could not be taken apart again (`Engine::mobile_sentence`).
                    let w: Vec<Edge> = (cache.lengths.entry(units[i].chars.clone()).or_insert_with(|| by_length(idx, &units[i].chars, WORD_MAX)).iter())
                        .flat_map(|of| segment_words(idx, of, &units[i..j], SPAN_WORDS))
                        .filter(|w| w.word.chars().count() == w.reading.len())
                        .map(|w| Edge { word: Arc::new((w.word, w.reading)), wid: w.wid, lp: w.lp })
                        .collect();
                    let w = Arc::new(w);
                    cache.spans.insert(key, w.clone());
                    w
                }
            };
            spans.insert((i, j), words);
        }
    }
    let mut memo = TriMemo::default();
    let cost = |i: usize, j: usize| if j == i + 1 && !units[i].done { SINGLE_COST } else { 0.0 };
    let by_score = |a: &Step, b: &Step| b.score.total_cmp(&a.score);
    let mut whole: Vec<Step> = Vec::new();
    for j in known + 1..=n {
        let mut to: Vec<Step> = Vec::new();
        for i in j.saturating_sub(WORD_MAX)..j {
            let Some(edges) = spans.get(&(i, j)) else { continue };
            for e in edges.iter() {
                let short = std::f64::consts::LOG10_E * short_cost(idx, &units[i..j], &e.word.1, full, j == n);
                for (at, p) in cache.beams[i].iter().enumerate() {
                    let score = p.score + lm.word3_in(&mut memo, cfg, p.u, p.v, e.wid, e.lp) - cost(i, j) - short;
                    to.push(Step { score, u: p.v, v: e.wid, node: i, at, word: Some(e.word.clone()) });
                }
            }
        }
        to.sort_by(by_score);
        if j == n {
            whole = to;
        } else {
            to.truncate(BEAM);
            cache.beams.push(to);
        }
    }
    // Words over the first units only, in the context in front.
    let mut prefixes: Vec<(usize, f64, Sentence)> = Vec::new();
    for j in 1..n {
        for e in spans.get(&(0, j)).into_iter().flat_map(|e| e.iter()) {
            let score = lm.word3_in(&mut memo, cfg, None, v, e.wid, e.lp) - cost(0, j);
            prefixes.push((j, score, Sentence { word: e.word.0.clone(), reading: e.word.1.clone(), parts: vec![e.word.1.len()] }));
        }
    }
    let text = |last: &Step| {
        let (mut words, mut p) = (Vec::new(), last);
        while let Some(w) = &p.word {
            words.push(w);
            p = &cache.beams[p.node][p.at];
        }
        words.reverse();
        Sentence {
            word: words.iter().map(|w| w.0.as_str()).collect(),
            reading: words.iter().flat_map(|w| w.1.iter().cloned()).collect(),
            parts: words.iter().map(|w| w.1.len()).collect(),
        }
    };
    let top = whole.first().map(|p| (p.score, text(p)));
    let mut sentences: Vec<Sentence> = Vec::new();
    for last in whole.iter().filter(|p| p.node > 0) {
        let s = text(last);
        if sentences.iter().all(|o| o.word != s.word) {
            sentences.push(s);
            if sentences.len() == most {
                break;
            }
        }
    }
    if skipped {
        cache.beams.clear(); // a later key finds the spans left out now, so these paths are not the ones it would compute
    }
    (cache.scored, cache.units) = (Some((cfg, v, full)), names);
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
    Found { sentences, prefixes: kept, top }
}
