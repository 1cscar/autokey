//! docs/spec/mobile-scheme.md §11: the words of the English candidates (data/english-row.txt, built by tools/build_english_row.py) and the search over
//! them: completions, near misses, and the capitals a word is written with.
use std::collections::HashMap;
use std::sync::OnceLock;

/// The log2 of all counted words: turns a pair's share of its first word into the scale of a single count.
const ALL_LOG2: f64 = 40.0;
/// What a near miss costs, in bits: a swap of two letters or a key beside the right one, any other slip, and a left out apostrophe.
const NEAR: f64 = 6.0;
const SLIP: f64 = 8.0;
const APOSTROPHE: f64 = 1.0;
/// A shorter word has too many neighbours for a near miss to mean anything.
const SLIP_MIN: usize = 3;
const ROWS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];

pub struct EnglishWords {
    /// (word, 4 * log2 of its count), sorted; 0 is a word that is never offered.
    words: Vec<(&'static str, u8)>,
    /// A word to the line of what follows it.
    after: HashMap<&'static str, &'static str>,
    /// Lower case to the form with capitals.
    case: HashMap<String, &'static str>,
}

pub fn english_words() -> &'static EnglishWords {
    static WORDS: OnceLock<EnglishWords> = OnceLock::new();
    WORDS.get_or_init(|| {
        let (mut words, mut after) = (Vec::with_capacity(90_000), HashMap::with_capacity(17_000));
        for line in include_str!("../../data/english-row.txt").lines().filter(|l| !l.starts_with('#')) {
            if let Some((a, rest)) = line.strip_prefix('>').and_then(|l| l.split_once(' ')) {
                after.insert(a, rest);
            } else if let Some((w, q)) = line.split_once(' ') {
                words.push((w, q.parse().unwrap_or(0)));
            }
        }
        let case = include_str!("../../data/english-case.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .flat_map(str::split_whitespace)
            .map(|w| (w.to_ascii_lowercase(), w))
            .collect();
        EnglishWords { words, after, case }
    })
}

impl EnglishWords {
    fn find(&self, w: &str) -> Option<u8> {
        self.words.binary_search_by(|(x, _)| x.cmp(&w)).ok().map(|i| self.words[i].1)
    }

    /// `low` (lower case) as it is written, when it is a word that may be offered.
    pub fn known(&self, low: &str) -> Option<String> {
        self.find(low).filter(|&q| q > 0).map(|_| self.written(low))
    }

    /// Up to `limit` words for the letters typed, best first, in the capitals they are to be written with; never what was typed itself.
    /// `prev` is the word in front, in lower case ("" when there is none).
    pub fn row(&self, typed: &str, prev: &str, limit: usize) -> Vec<String> {
        let low = typed.to_ascii_lowercase();
        let next: HashMap<&str, f64> = match (self.after.get(prev), self.find(prev)) {
            (Some(line), Some(all)) => {
                let mut it = line.split(' ');
                std::iter::from_fn(|| Some((it.next()?, it.next()?)))
                    .filter(|(w, _)| w.starts_with(low.as_str()) || low.len() >= SLIP_MIN)
                    .map(|(w, q)| (w, q.parse::<f64>().unwrap_or(0.0) / 4.0 - f64::from(all) / 4.0 + ALL_LOG2))
                    .collect()
            }
            _ => HashMap::new(),
        };
        let score = |w: &str, q: u8| (f64::from(q) / 4.0).max(next.get(w).copied().unwrap_or(0.0));
        let mut found: Vec<(f64, &str)> = Vec::new();
        let from = self.words.partition_point(|(w, _)| *w < low.as_str());
        for &(w, q) in self.words[from..].iter().take_while(|(w, _)| w.starts_with(low.as_str())) {
            if q > 0 && w != low {
                found.push((score(w, q), w));
            }
        }
        let known = self.find(&low).is_some();
        for (w, cost) in near(&low) {
            if let Ok(i) = self.words.binary_search_by(|(x, _)| (*x).cmp(w.as_str())) {
                let (w, q) = self.words[i];
                if q > 0 && (cost == APOSTROPHE || (!known && low.len() >= SLIP_MIN)) && !w.starts_with(low.as_str()) {
                    found.push((score(w, q) - cost, w));
                }
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        let mut out: Vec<String> = Vec::new();
        // What was typed, as it is written, comes first: `monday` is Monday, `github` is GitHub.
        let own = self.written(&low);
        let first = (own != low).then(|| cased(typed, &low, &own));
        for w in first.into_iter().chain(found.into_iter().map(|(_, w)| cased(typed, w, &self.written(w)))) {
            if out.len() == limit {
                break;
            }
            if w != typed && !out.contains(&w) {
                out.push(w);
            }
        }
        out
    }

    /// The form with capitals of a word in lower case: this file's own list, then the project's table of names when the word is no ordinary one.
    fn written(&self, low: &str) -> String {
        match self.case.get(low) {
            Some(w) => w.to_string(),
            None if self.find(low).is_some() => low.to_string(),
            None => crate::engine::english_writing(low),
        }
    }
}

/// `low` as `written`, or with the capitals of the letters typed: all of them (HEL: HELLO), the first (Hel: Hello), or exactly as typed (iPh).
fn cased(typed: &str, low: &str, written: &str) -> String {
    let caps = typed.bytes().filter(u8::is_ascii_uppercase).count();
    if caps == 0 || written != low {
        return written.to_string();
    }
    if caps > 1 && caps == typed.bytes().filter(u8::is_ascii_alphabetic).count() {
        return low.to_ascii_uppercase();
    }
    if caps == 1 && typed.as_bytes()[0].is_ascii_uppercase() {
        return low[..1].to_ascii_uppercase() + &low[1..];
    }
    match low.strip_prefix(&typed.to_ascii_lowercase()) {
        Some(rest) => format!("{typed}{rest}"),
        None => low.to_string(),
    }
}

/// Every string one slip away from `low`, with its cost. `low` is ASCII letters and apostrophes.
fn near(low: &str) -> Vec<(String, f64)> {
    let b = low.as_bytes();
    let text = |v: Vec<u8>| String::from_utf8(v).unwrap_or_default();
    let mut out = Vec::with_capacity(b.len() * 54);
    for i in 0..=b.len() {
        for c in (b'a'..=b'z').chain([b'\'']) {
            let mut v = b.to_vec();
            v.insert(i, c);
            out.push((text(v), if c == b'\'' { APOSTROPHE } else { SLIP }));
            if i < b.len() && c != b[i] {
                let mut v = b.to_vec();
                v[i] = c;
                out.push((text(v), if beside(b[i], c) { NEAR } else { SLIP }));
            }
        }
        if i < b.len() {
            let mut v = b.to_vec();
            v.remove(i);
            out.push((text(v), SLIP));
        }
        if i + 1 < b.len() && b[i] != b[i + 1] {
            let mut v = b.to_vec();
            v.swap(i, i + 1);
            out.push((text(v), NEAR));
        }
    }
    out
}

fn beside(a: u8, b: u8) -> bool {
    let at = |c: u8| ROWS.iter().enumerate().find_map(|(r, row)| row.bytes().position(|x| x == c).map(|i| (r as i32, i as i32)));
    let (Some((ra, ia)), Some((rb, ib))) = (at(a), at(b)) else { return false };
    (ra - rb).abs() <= 1 && (ia - ib).abs() <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sorted_and_the_row_is_sensible() {
        let t = english_words();
        assert!(t.words.len() > 80_000 && t.words.is_sorted_by(|a, b| a.0 < b.0));
        let top = |typed: &str, prev: &str| t.row(typed, prev, 3);
        assert!(top("tomor", "")[0] == "tomorrow", "{:?}", top("tomor", ""));
        assert!(top("y", "thank")[0] == "you", "{:?}", top("y", "thank"));
        for (typed, want) in [("teh", "the"), ("recieve", "receive"), ("dont", "don't"), ("monday", "Monday"), ("i", "I"), ("github", "GitHub"), ("Tomor", "Tomorrow"), ("TOMOR", "TOMORROW")] {
            assert!(top(typed, "").iter().any(|w| w == want), "{typed}: {:?}", top(typed, ""));
        }
        // Never what was typed, never a hidden word, and a known word is not corrected.
        assert!(!t.row("the", "", 45).contains(&"the".to_string()));
        assert!(!t.row("fuc", "", 45).iter().any(|w| w.starts_with("fuck")));
        assert!(t.row("form", "", 45).iter().all(|w| w.starts_with("form")));
    }
}
